//! CurseForge source (`## X-Curse-Project-ID`, or a project page in `## X-Website`).
//!
//! `GET https://api.curseforge.com/v1/mods/{id}` with header `x-api-key`;
//! a project known only by its slug is looked up with
//! `GET /v1/mods/search?gameId=1&slug={slug}`, which answers the same mod.
//! An addon page adds `GET /v1/mods/{id}/description` (HTML).
//! Keys are free for personal use at <https://console.curseforge.com/>.
//! Set `TOCSIN_CURSEFORGE_KEY`; the key is never written into the repo.

use reqwest::Url;
use serde::Deserialize;

use super::{Release, SourceError};
use crate::addon::{Compat, Flavor};
use crate::http::Http;
use crate::page::{Page, Shot};
use crate::search::{author_names, downloads, interface_codes, repo_of, year_of_iso, Hit, PER_PROVIDER};
use crate::version::Version;

/// World of Warcraft game id on CurseForge.
const WOW_GAME_ID: u64 = 1;

#[derive(Debug, Deserialize)]
struct Envelope {
    data: Mod,
}

/// A slug search answers a list, normally of one.
#[derive(Debug, Deserialize)]
struct ModList {
    #[serde(default)]
    data: Vec<Mod>,
}

#[derive(Debug, Deserialize)]
struct Mod {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    slug: String,
    #[serde(default, rename = "gameId")]
    game_id: u64,
    #[serde(default)]
    links: Links,
    #[serde(default, rename = "latestFiles")]
    latest_files: Vec<File>,
    #[serde(default)]
    name: String,
    /// One line about the project, shown in the library and on its page.
    #[serde(default)]
    summary: String,
    #[serde(default)]
    authors: Vec<serde_json::Value>,
    /// `null` on projects without any.
    #[serde(default)]
    screenshots: Option<Vec<Screenshot>>,
}

/// A project screenshot (`ModAsset`), on `media.forgecdn.net`.
#[derive(Debug, Deserialize)]
struct Screenshot {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default, rename = "thumbnailUrl")]
    thumbnail_url: Option<String>,
}

/// `GET /v1/mods/{id}/description`: the description as HTML.
#[derive(Debug, Deserialize)]
struct Description {
    #[serde(default)]
    data: String,
}

#[derive(Debug, Deserialize, Default)]
struct Links {
    #[serde(default, rename = "websiteUrl")]
    website_url: Option<String>,
    /// Repository link, when the author filled it in. Search uses it to
    /// recognise the same addon on GitHub.
    #[serde(default, rename = "sourceUrl")]
    source_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SearchEnvelope {
    #[serde(default)]
    data: Vec<SearchMod>,
}

#[derive(Debug, Deserialize)]
struct SearchMod {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    summary: String,
    #[serde(default, rename = "downloadCount")]
    download_count: Option<f64>,
    #[serde(default)]
    authors: Vec<serde_json::Value>,
    #[serde(default)]
    links: Links,
    /// One entry per game version with a file: enough to tell the flavors
    /// a project serves without its full file list.
    #[serde(default, rename = "latestFilesIndexes")]
    indexes: Vec<FileIndex>,
    /// Only their folder lists (`modules`) are read here.
    #[serde(default, rename = "latestFiles")]
    latest_files: Vec<SearchFile>,
    #[serde(default, rename = "dateModified")]
    date_modified: Option<String>,
    /// The project logo (`ModAsset`); `null` for projects without one.
    #[serde(default)]
    logo: Option<Logo>,
    /// `false` when the author keeps files off third-party apps: every
    /// `downloadUrl` is then `null`, though the website still serves them.
    /// `null` or absent on older projects, which do allow it.
    #[serde(default, rename = "allowModDistribution")]
    allow_distribution: Option<bool>,
}

impl SearchMod {
    /// Whether only the website hands out its files: *Azta'rec Helper*
    /// (all rights reserved) answers `allowModDistribution: false`, and
    /// Install could only fail with "no download link".
    fn site_only(&self) -> bool {
        self.allow_distribution == Some(false)
    }

    /// How the game versions with a file fit this client. The version
    /// strings are read, not `gameVersionTypeId`: they say the build too,
    /// and old files carry no type id.
    fn compat(&self, flavor: Flavor, client_interface: Option<u32>) -> Compat {
        let codes = interface_codes(self.indexes.iter().map(|i| i.game_version.as_str()));
        Compat::listed(&codes, flavor, client_interface)
    }
}

#[derive(Debug, Deserialize)]
struct Logo {
    /// A small square rendition of the logo, enough for a list icon.
    #[serde(default, rename = "thumbnailUrl")]
    thumbnail_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SearchFile {
    #[serde(default)]
    modules: Vec<Module>,
}

#[derive(Debug, Deserialize)]
struct Module {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct FileIndex {
    #[serde(default, rename = "gameVersion")]
    game_version: String,
}

#[derive(Debug, Clone, Deserialize)]
struct File {
    #[serde(rename = "displayName")]
    display_name: String,
    #[serde(default, rename = "fileDate")]
    file_date: Option<String>,
    /// 1 = release, 2 = beta, 3 = alpha
    #[serde(default = "default_release_type", rename = "releaseType")]
    release_type: u8,
    #[serde(default, rename = "downloadUrl")]
    download_url: Option<String>,
    /// Game versions the file was built for, e.g. `["12.1.5"]`; CurseForge
    /// also mixes in labels like `"Retail"`, which are ignored.
    #[serde(default, rename = "gameVersions")]
    game_versions: Vec<String>,
    /// `[{ "value": "…", "algo": 1 }]`, algo 1 = sha1, 2 = md5.
    #[serde(default)]
    hashes: Vec<Hash>,
    /// Size of the zip in bytes: what lets a voice-over pack past the usual
    /// download cap (see [`crate::download::limit`]).
    #[serde(default, rename = "fileLength")]
    file_length: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
struct Hash {
    value: String,
    #[serde(default)]
    algo: u8,
}

/// Whether a file targets `flavor`. Files with no parsable version are
/// accepted: better a possibly wrong answer than none.
fn targets(file: &File, flavor: Flavor) -> bool {
    let codes = interface_codes(file.game_versions.iter().map(String::as_str));
    codes.is_empty() || codes.iter().any(|&c| Flavor::of_interface(c) == flavor)
}

/// CurseForge's game version type for this client, sent with a search so
/// that the twenty projects it answers are the most popular *for this
/// game*: asked unfiltered, a Classic Era search got the twenty most
/// popular projects overall, most of them Retail only, and came back
/// nearly empty once filtered here.
///
/// Ids from `GET /v1/games/1/version-types` (read 2026-11-06). Only one
/// type can be sent, and Classic has five progressions: the build picks
/// which, and none is sent when the build is unknown (the client-side
/// filter still applies).
fn version_type(flavor: Flavor, client_interface: Option<u32>) -> Option<u32> {
    match flavor {
        Flavor::Retail => Some(517),    // WoW Retail
        Flavor::Vanilla => Some(67408), // WoW Classic (Classic Era)
        Flavor::Forever => Some(88568), // WoW Forever
        Flavor::Classic => {
            let code = client_interface?;
            match (code / 10000, (code / 100) % 100) {
                (2, _) => Some(73246),                   // Burning Crusade Classic (Anniversary)
                (3, minor) if minor < 50 => Some(73713), // Wrath of the Lich King Classic
                (3, _) => Some(81212),                   // Wrath Titan Reforged (3.80.x)
                (4, _) => Some(77522),                   // Cataclysm Classic
                (5, _) => Some(79434),                   // Mists of Pandaria Classic
                _ => None,
            }
        }
    }
}

/// Search WoW projects by name, most popular first, for this client.
///
/// `GET /v1/mods/search?gameId=1&searchFilter=…&sortField=2&sortOrder=desc`
/// (sort field 2 is popularity), plus `gameVersionTypeId` when
/// [`version_type`] knows it; documented at
/// <https://docs.curseforge.com/rest-api/#search-mods>.
pub async fn search(
    http: &Http,
    key: &str,
    query: &str,
    flavor: Flavor,
    client_interface: Option<u32>,
) -> Result<Vec<Hit>, SourceError> {
    let mut url = Url::parse("https://api.curseforge.com/v1/mods/search").expect("static url");
    url.query_pairs_mut()
        .append_pair("gameId", &WOW_GAME_ID.to_string())
        .append_pair("searchFilter", query)
        .append_pair("sortField", "2")
        .append_pair("sortOrder", "desc")
        .append_pair("pageSize", &PER_PROVIDER.to_string());
    if let Some(id) = version_type(flavor, client_interface) {
        url.query_pairs_mut()
            .append_pair("gameVersionTypeId", &id.to_string());
    }
    // Uncached: one URL per query, the per-run cache would only grow.
    let env: SearchEnvelope = http
        .get_json_uncached(url.as_str(), &[("x-api-key", key)])
        .await?;
    Ok(hits(env, flavor, client_interface))
}

/// The projects of a search answer as hits, those for other games dropped.
fn hits(env: SearchEnvelope, flavor: Flavor, client_interface: Option<u32>) -> Vec<Hit> {
    env.data
        .into_iter()
        .map(|m| (m.compat(flavor, client_interface), m))
        .filter(|(compat, _)| *compat != Compat::OtherFlavor)
        .map(|(compat, m)| Hit {
            compat,
            site_only: m.site_only(),
            source: super::SourceRef::CurseForge { id: m.id },
            url: m
                .links
                .website_url
                .unwrap_or_else(|| format!("https://www.curseforge.com/projects/{}", m.id)),
            repo: repo_of(m.links.source_url.as_deref()),
            folders: m
                .latest_files
                .iter()
                .map(|f| &f.modules)
                .find(|mods| !mods.is_empty())
                .map(|mods| {
                    mods.iter()
                        .map(|m| m.name.clone())
                        .filter(|n| !n.is_empty())
                        .collect()
                })
                .unwrap_or_default(),
            updated: year_of_iso(m.date_modified.as_deref()),
            icon: m.logo.and_then(|l| l.thumbnail_url).filter(|u| !u.is_empty()),
            name: m.name,
            summary: m.summary,
            authors: author_names(&m.authors),
            popularity: downloads(m.download_count),
        })
        .collect()
}

/// Projects asked per logo request: the 20 mods of a search page fit the
/// 1 MiB answer cap, and `POST /v1/mods` answers the same full objects.
pub const LOGOS_PER_REQUEST: usize = 20;

#[derive(Debug, serde::Serialize)]
struct GetModsBody<'a> {
    #[serde(rename = "modIds")]
    mod_ids: &'a [u64],
    #[serde(rename = "filterPcOnly")]
    filter_pc_only: bool,
}

#[derive(Debug, Deserialize)]
struct LogosEnvelope {
    #[serde(default)]
    data: Vec<LogoMod>,
}

/// Only what a logo lookup needs of a mod.
#[derive(Debug, Deserialize)]
struct LogoMod {
    id: u64,
    #[serde(default, rename = "gameId")]
    game_id: u64,
    #[serde(default)]
    logo: Option<Logo>,
}

/// The logo thumbnail of each project in `ids` that has one, as
/// `(id, url)`, asked [`LOGOS_PER_REQUEST`] at a time:
/// `POST /v1/mods` with `{"modIds": [...]}`, documented at
/// <https://docs.curseforge.com/rest-api/#get-mods>. A request that fails
/// is skipped (its projects keep their monogram); the others still answer.
pub async fn logos(http: &Http, key: &str, ids: &[u64]) -> Vec<(u64, String)> {
    let mut out = Vec::new();
    for chunk in ids.chunks(LOGOS_PER_REQUEST) {
        let body = GetModsBody {
            mod_ids: chunk,
            filter_pc_only: true,
        };
        match http
            .post_json_uncached::<_, LogosEnvelope>(
                "https://api.curseforge.com/v1/mods",
                &[("x-api-key", key)],
                &body,
            )
            .await
        {
            Ok(env) => out.extend(logos_of(env)),
            Err(e) => tracing::warn!(error = %e, "CurseForge logo lookup failed"),
        }
    }
    out
}

/// `(id, thumbnail)` of each WoW project in the answer that has a logo.
fn logos_of(env: LogosEnvelope) -> impl Iterator<Item = (u64, String)> {
    env.data
        .into_iter()
        .filter(|m| m.game_id == 0 || m.game_id == WOW_GAME_ID)
        .filter_map(|m| {
            let url = m.logo?.thumbnail_url.filter(|u| !u.is_empty())?;
            Some((m.id, url))
        })
}

fn default_release_type() -> u8 {
    1
}

/// Fetch the newest *release*-type file of mod `id`.
pub async fn latest(http: &Http, key: &str, id: u64, flavor: Flavor) -> Result<Release, SourceError> {
    let url = format!("https://api.curseforge.com/v1/mods/{id}");
    let env: Envelope = http.get_json(&url, &[("x-api-key", key)]).await?;
    release_of(env.data, id, flavor)
}

/// Fetch the newest *release*-type file of the WoW addon whose page is
/// `curseforge.com/wow/addons/{slug}` (see [`slug_from_url`]).
///
/// `GET /v1/mods/search?gameId=1&slug={slug}`, documented at
/// <https://docs.curseforge.com/rest-api/#search-mods>: the slug filter
/// answers the project with that slug, in the same shape as `GET /v1/mods/{id}`.
pub async fn latest_by_slug(
    http: &Http,
    key: &str,
    slug: &str,
    flavor: Flavor,
) -> Result<Release, SourceError> {
    if !valid_slug(slug) {
        return Err(SourceError::NoRelease);
    }
    let mut url = Url::parse("https://api.curseforge.com/v1/mods/search").expect("static url");
    url.query_pairs_mut()
        .append_pair("gameId", &WOW_GAME_ID.to_string())
        .append_pair("slug", slug);
    let list: ModList = http.get_json(url.as_str(), &[("x-api-key", key)]).await?;
    let m = addon_with_slug(list, slug).ok_or(SourceError::NotFound)?;
    let id = m.id;
    release_of(m, id, flavor)
}

/// The page of mod `id`: the same `GET /v1/mods/{id}` as an update check
/// (so usually answered from the run's cache), then its description,
/// `GET /v1/mods/{id}/description`, documented at
/// <https://docs.curseforge.com/rest-api/#get-mod-description>.
pub async fn page(http: &Http, key: &str, id: u64) -> Result<Page, SourceError> {
    let url = format!("https://api.curseforge.com/v1/mods/{id}");
    let env: Envelope = http.get_json(&url, &[("x-api-key", key)]).await?;
    page_of(http, key, env.data, id).await
}

/// The page of the WoW addon called `slug`, as [`latest_by_slug`] finds it.
pub async fn page_by_slug(http: &Http, key: &str, slug: &str) -> Result<Page, SourceError> {
    if !valid_slug(slug) {
        return Err(SourceError::NotFound);
    }
    let mut url = Url::parse("https://api.curseforge.com/v1/mods/search").expect("static url");
    url.query_pairs_mut()
        .append_pair("gameId", &WOW_GAME_ID.to_string())
        .append_pair("slug", slug);
    let list: ModList = http.get_json(url.as_str(), &[("x-api-key", key)]).await?;
    let m = addon_with_slug(list, slug).ok_or(SourceError::NotFound)?;
    let id = m.id;
    page_of(http, key, m, id).await
}

async fn page_of(http: &Http, key: &str, m: Mod, id: u64) -> Result<Page, SourceError> {
    if m.game_id != 0 && m.game_id != WOW_GAME_ID {
        return Err(SourceError::NotFound);
    }
    let url = format!("https://api.curseforge.com/v1/mods/{id}/description");
    let d: Description = http.get_json(&url, &[("x-api-key", key)]).await?;
    Ok(page_from(m, id, &d.data))
}

/// The page of `m`, its description being `html`.
fn page_from(m: Mod, id: u64, html: &str) -> Page {
    let url = m
        .links
        .website_url
        .clone()
        .unwrap_or_else(|| format!("https://www.curseforge.com/projects/{id}"));
    let gallery = m
        .screenshots
        .iter()
        .flatten()
        .filter_map(|s| Shot::new(s.url.as_deref()?, s.thumbnail_url.as_deref(), &s.title))
        .collect();
    let base = "https://www.curseforge.com/";
    Page {
        name: m.name.trim().to_string(),
        summary: m.summary.trim().to_string(),
        authors: author_names(&m.authors),
        body: crate::page::from_html(html, base, base),
        url,
        gallery,
    }
}

/// The WoW addon called `slug` in a slug search answer. The filter is
/// checked again here: the slug is unique per kind of project, not per
/// game, so only an addon page (`/wow/addons/`) is taken.
fn addon_with_slug(list: ModList, slug: &str) -> Option<Mod> {
    list.data.into_iter().find(|m| {
        m.slug.eq_ignore_ascii_case(slug)
            && (m.game_id == 0 || m.game_id == WOW_GAME_ID)
            && m.links
                .website_url
                .as_deref()
                .map_or(true, |u| u.contains("/wow/addons/"))
    })
}

/// The slug of a CurseForge addon page, as authors put it in
/// `## X-Website` when the `.toc` has no `X-Curse-Project-ID`:
/// Auctionator 341 says only
/// `https://www.curseforge.com/wow/addons/auctionator`.
pub fn slug_from_url(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = [
        "https://www.curseforge.com/wow/addons/",
        "https://curseforge.com/wow/addons/",
        "http://www.curseforge.com/wow/addons/",
        "http://curseforge.com/wow/addons/",
    ]
    .iter()
    .find_map(|p| url.strip_prefix(p))?;
    let slug = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    valid_slug(&slug).then_some(slug)
}

/// What a CurseForge slug is made of (lowercase letters, digits, `-`, `_`);
/// anything else never reaches a URL.
pub(crate) fn valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// The newest release-type file of `m` for `flavor`; `id` names the
/// project page when the answer carries no website.
fn release_of(m: Mod, id: u64, flavor: Flavor) -> Result<Release, SourceError> {
    if m.game_id != 0 && m.game_id != WOW_GAME_ID {
        return Err(SourceError::NoRelease);
    }
    let page = m
        .links
        .website_url
        .unwrap_or_else(|| format!("https://www.curseforge.com/projects/{id}"));
    // Newest release-type file by date (ISO-8601 strings sort lexicographically).
    let file = m
        .latest_files
        .into_iter()
        .filter(|f| f.release_type == 1 && targets(f, flavor))
        .max_by(|a, b| a.file_date.cmp(&b.file_date))
        .ok_or(SourceError::NoRelease)?;
    let digest = file.hashes.iter().find_map(|h| match h.algo {
        1 => Some(super::Digest::Sha1(h.value.clone())),
        2 => Some(super::Digest::Md5(h.value.clone())),
        _ => None,
    });
    Ok(Release {
        version: Version::parse(&file.display_name),
        url: page,
        published_at: file.file_date,
        download: file.download_url,
        digest,
        provider: String::new(),
        interfaces: None,
        size: file.file_length.filter(|&n| n > 0),
        summary: Some(m.summary.trim().to_string()).filter(|s| !s.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_takes_screenshots_summary_and_description() {
        // Shaped like `GET /v1/mods/61284` and its `/description`.
        let json = r#"{"data":{"id":61284,"gameId":1,"name":" Details! Damage Meter ","summary":"Computes damage and healing.",
          "authors":[{"id":1,"name":"Terciob","url":"x"}],
          "links":{"websiteUrl":"https://www.curseforge.com/wow/addons/details"},
          "screenshots":[{"id":1,"modId":61284,"title":"Raid view","description":"",
             "thumbnailUrl":"https://media.forgecdn.net/attachments/thumbnails/1/2/310/172/raid.png",
             "url":"https://media.forgecdn.net/attachments/1/2/raid.png"},
             {"id":2,"title":"no url"}],
          "latestFiles":[]}}"#;
        let env: Envelope = serde_json::from_str(json).unwrap();
        let page = page_from(env.data, 61284, "<p>Shows <strong>who</strong> did what.</p>");
        assert_eq!(page.name, "Details! Damage Meter");
        assert_eq!(page.summary, "Computes damage and healing.");
        assert_eq!(page.authors, ["Terciob"]);
        assert_eq!(page.url, "https://www.curseforge.com/wow/addons/details");
        assert_eq!(page.gallery.len(), 1);
        assert_eq!(
            page.gallery[0].thumb,
            "https://media.forgecdn.net/attachments/thumbnails/1/2/310/172/raid.png"
        );
        assert_eq!(crate::page::doc::plain(&page.body), ["Shows who did what."]);

        // A project without screenshots answers `null`.
        let bare: Envelope = serde_json::from_str(r#"{"data":{"id":7,"screenshots":null}}"#).unwrap();
        let page = page_from(bare.data, 7, "");
        assert_eq!(page.url, "https://www.curseforge.com/projects/7");
        assert!(page.gallery.is_empty() && page.body.is_empty());
    }

    #[test]
    fn decodes_envelope() {
        let json = r#"{"data":{"id":1472162,"gameId":1,"links":{"websiteUrl":"https://www.curseforge.com/wow/addons/routine"},
          "latestFiles":[{"displayName":"v12.0.376","fileDate":"2026-10-19T00:00:00Z","releaseType":1},
                         {"displayName":"v12.0.380-beta","fileDate":"2026-10-20T00:00:00Z","releaseType":2}]}}"#;
        let e: Envelope = serde_json::from_str(json).unwrap();
        let stable = e.data.latest_files.iter().filter(|f| f.release_type == 1).count();
        assert_eq!(stable, 1);
    }

    #[test]
    fn declared_size_comes_with_the_release() {
        // Spoken Audio: Readables, a 453 MB voice-over pack: its size is what
        // lets the download past the usual cap.
        let json = r#"{"data":{"id":1385412,"gameId":1,
          "links":{"websiteUrl":"https://www.curseforge.com/wow/addons/spoken-audio-readables"},
          "latestFiles":[{"displayName":"SpokenReadablesAudio-2.3.1","fileDate":"2026-11-02T23:40:00Z",
            "releaseType":1,"fileLength":475482457,"gameVersions":["1.15.8"],
            "downloadUrl":"https://edge.forgecdn.net/files/1/2/SpokenReadablesAudio-2.3.1.zip",
            "hashes":[{"value":"0123456789abcdef0123456789abcdef01234567","algo":1}]}]}}"#;
        let e: Envelope = serde_json::from_str(json).unwrap();
        let r = release_of(e.data, 1385412, Flavor::Vanilla).unwrap();
        assert_eq!(r.size, Some(475_482_457));
        assert!(matches!(r.digest, Some(crate::sources::Digest::Sha1(_))));
        // Absent or zero: no declared size, the usual cap applies.
        let json = r#"{"data":{"id":1,"latestFiles":[{"displayName":"v1","releaseType":1,"fileLength":0}]}}"#;
        let e: Envelope = serde_json::from_str(json).unwrap();
        assert_eq!(release_of(e.data, 1, Flavor::Retail).unwrap().size, None);
    }

    #[test]
    fn decodes_search_and_filters_by_flavor() {
        let json = r#"{"data":[
          {"id":61284,"name":"Details! Damage Meter","summary":"Computes damage","downloadCount":3.1E8,
           "authors":[{"id":1,"name":"Terciob","url":"x"}],
           "links":{"websiteUrl":"https://www.curseforge.com/wow/addons/details","sourceUrl":"https://github.com/Tercioo/Details-Damage-Meter"},
           "latestFilesIndexes":[{"gameVersion":"12.0.1","fileId":1},{"gameVersion":"1.15.8","fileId":2}],
           "latestFiles":[{"displayName":"x","modules":[{"name":"Details","fingerprint":1},{"name":"Details_DataStorage"}]}],
           "dateModified":"2026-10-19T08:00:00.000Z",
           "logo":{"id":9,"modId":61284,"title":"logo.png","description":"",
             "thumbnailUrl":"https://media.forgecdn.net/avatars/thumbnails/9/9/256/256/1.png",
             "url":"https://media.forgecdn.net/avatars/9/9/1.png"}},
          {"id":7,"name":"Era only","latestFilesIndexes":[{"gameVersion":"1.15.8"}],"logo":null},
          {"id":8}],
          "pagination":{"index":0,"pageSize":20,"resultCount":3,"totalCount":3}}"#;
        let env: SearchEnvelope = serde_json::from_str(json).unwrap();
        let retail: Vec<u64> = env
            .data
            .iter()
            .filter(|m| m.compat(Flavor::Retail, Some(120001)) != Compat::OtherFlavor)
            .map(|m| m.id)
            .collect();
        // The era-only project is dropped; one with no index at all is kept.
        assert_eq!(retail, [61284, 8]);
        let d = &env.data[0];
        assert_eq!(
            repo_of(d.links.source_url.as_deref()).as_deref(),
            Some("tercioo/details-damage-meter")
        );
        assert_eq!(author_names(&d.authors), ["Terciob"]);
        assert_eq!(d.latest_files[0].modules[1].name, "Details_DataStorage");
        assert_eq!(year_of_iso(d.date_modified.as_deref()), Some(2026));
        // The thumbnail, not the full-size logo; `null` and absent are none.
        let thumb = |m: &SearchMod| m.logo.as_ref().and_then(|l| l.thumbnail_url.clone());
        assert_eq!(
            thumb(d).as_deref(),
            Some("https://media.forgecdn.net/avatars/thumbnails/9/9/256/256/1.png")
        );
        assert_eq!(thumb(&env.data[1]), None);
        assert_eq!(thumb(&env.data[2]), None);
    }

    #[test]
    fn version_types_follow_the_client() {
        assert_eq!(version_type(Flavor::Retail, None), Some(517));
        assert_eq!(version_type(Flavor::Retail, Some(120105)), Some(517));
        assert_eq!(version_type(Flavor::Vanilla, Some(11509)), Some(67408));
        assert_eq!(version_type(Flavor::Forever, None), Some(88568));
        // Classic: the build names the progression.
        let classic = |code| version_type(Flavor::Classic, Some(code));
        assert_eq!(classic(20506), Some(73246));
        assert_eq!(classic(30405), Some(73713));
        assert_eq!(classic(38002), Some(81212));
        assert_eq!(classic(40402), Some(77522));
        assert_eq!(classic(50504), Some(79434));
        assert_eq!(classic(60000), None);
        assert_eq!(version_type(Flavor::Classic, None), None);
    }

    /// Details! as `GET /v1/mods/search` answered it on 2026-11-06: one
    /// file indexed for every client, trimmed to four of its eight entries;
    /// then a Retail-only plugin, a TBC-only project and one with no index.
    const SEARCH: &str = r#"{"data":[
      {"id":61284,"name":"Details! Damage Meter","latestFilesIndexes":[
        {"fileId":9447255,"filename":"Details-Details.20261104.15400.172.zip","gameVersion":"3.4.5","gameVersionTypeId":73713,"releaseType":1},
        {"fileId":9447255,"filename":"Details-Details.20261104.15400.172.zip","gameVersion":"5.5.4","gameVersionTypeId":79434,"releaseType":1},
        {"fileId":9447255,"filename":"Details-Details.20261104.15400.172.zip","gameVersion":"1.60.1","gameVersionTypeId":88568,"releaseType":1},
        {"fileId":9447255,"filename":"Details-Details.20261104.15400.172.zip","gameVersion":"12.1.5","gameVersionTypeId":517,"releaseType":1}]},
      {"id":75162,"name":"Details!: Death Graphs","latestFilesIndexes":[
        {"fileId":7315891,"filename":"Details_DeathGraphs-v11.2.7.134.zip","gameVersion":"11.2.7","gameVersionTypeId":517,"releaseType":1},
        {"fileId":6856338,"filename":"Details_DeathGraphs-v11.2.0.133.zip","gameVersion":"11.2.0","gameVersionTypeId":517,"releaseType":1}]},
      {"id":465000,"name":"TBC only","latestFilesIndexes":[
        {"fileId":8401886,"gameVersion":"2.5.6","gameVersionTypeId":73246,"releaseType":1},
        {"fileId":8401886,"gameVersion":"2.5.5","gameVersionTypeId":null}]},
      {"id":8,"name":"No index"}]}"#;

    fn fits(flavor: Flavor, client_interface: Option<u32>) -> Vec<(u64, Compat)> {
        let env: SearchEnvelope = serde_json::from_str(SEARCH).unwrap();
        hits(env, flavor, client_interface)
            .into_iter()
            .map(|h| match h.source {
                super::super::SourceRef::CurseForge { id } => (id, h.compat),
                _ => unreachable!(),
            })
            .collect()
    }

    #[test]
    fn search_hits_say_how_they_fit_the_client() {
        assert_eq!(
            fits(Flavor::Retail, Some(120105)),
            [
                (61284, Compat::Exact),
                (75162, Compat::Older { built_for: 110207 }),
                (8, Compat::Unknown)
            ]
        );
        assert_eq!(
            fits(Flavor::Forever, Some(16001)),
            [(61284, Compat::Exact), (8, Compat::Unknown)]
        );
        // A TBC client: Details! lists Wrath and Mists, not TBC.
        assert_eq!(
            fits(Flavor::Classic, Some(20506)),
            [(465000, Compat::Exact), (8, Compat::Unknown)]
        );
        // Build unknown: the flavor still filters, and a listed Classic
        // version is the confirmation; the unindexed project stays unverified.
        assert_eq!(
            fits(Flavor::Classic, None),
            [
                (61284, Compat::Exact),
                (465000, Compat::Exact),
                (8, Compat::Unknown)
            ]
        );
    }

    #[test]
    fn projects_kept_off_apps_are_site_only() {
        // Azta'rec Helper's shape: all rights reserved, no file for apps.
        let json = r#"{"data":[
          {"id":1613242,"name":"Azta'rec Helper - Semi-Auto Boss Mod","allowModDistribution":false,
           "latestFiles":[{"displayName":"1.4.2","downloadUrl":null}]},
          {"id":61284,"name":"Details! Damage Meter","allowModDistribution":true},
          {"id":3358,"name":"DBM","allowModDistribution":null},
          {"id":8}]}"#;
        let env: SearchEnvelope = serde_json::from_str(json).unwrap();
        let site_only: Vec<bool> = env.data.iter().map(SearchMod::site_only).collect();
        assert_eq!(site_only, [true, false, false, false]);
    }

    #[test]
    fn logo_lookup_keeps_wow_projects_with_a_thumbnail() {
        // Shaped like `POST /v1/mods`: full mod objects, only id and logo read.
        let json = r#"{"data":[
          {"id":1472162,"gameId":1,"name":"Routine","links":{},"latestFiles":[{"displayName":"v1"}],
           "logo":{"id":1,"modId":1472162,"thumbnailUrl":"https://media.forgecdn.net/avatars/thumbnails/1/2/256/256/3.png",
                   "url":"https://media.forgecdn.net/avatars/1/2/3.png"}},
          {"id":1733527,"gameId":1,"logo":null},
          {"id":5,"gameId":1,"logo":{"id":2,"thumbnailUrl":""}},
          {"id":6,"gameId":432,"logo":{"thumbnailUrl":"https://media.forgecdn.net/minecraft.png"}}]}"#;
        let env: LogosEnvelope = serde_json::from_str(json).unwrap();
        let got: Vec<(u64, String)> = logos_of(env).collect();
        assert_eq!(
            got,
            [(
                1472162,
                "https://media.forgecdn.net/avatars/thumbnails/1/2/256/256/3.png".to_string()
            )]
        );
        let body = serde_json::to_string(&GetModsBody {
            mod_ids: &[1, 2],
            filter_pc_only: true,
        })
        .unwrap();
        assert_eq!(body, r#"{"modIds":[1,2],"filterPcOnly":true}"#);
    }

    #[test]
    fn reads_the_slug_of_an_addon_page() {
        // Auctionator 341: its only source line.
        let slug = |u| slug_from_url(u);
        assert_eq!(
            slug("https://www.curseforge.com/wow/addons/auctionator").as_deref(),
            Some("auctionator")
        );
        assert_eq!(
            slug(" http://curseforge.com/wow/addons/Deadly-Boss-Mods/files?x=1 ").as_deref(),
            Some("deadly-boss-mods")
        );
        assert_eq!(slug("https://www.curseforge.com/wow/addons/"), None);
        assert_eq!(slug("https://www.curseforge.com/minecraft/mc-mods/jei"), None);
        assert_eq!(slug("https://www.curseforge.com/wow/addons/a%2F..%2F"), None);
        assert_eq!(slug("https://github.com/TheMouseNest/Auctionator"), None);
    }

    #[test]
    fn a_slug_search_answers_the_wow_addon_with_that_slug() {
        // Shaped like `GET /v1/mods/search?gameId=1&slug=auctionator`.
        let json = r#"{"data":[
          {"id":1,"slug":"auctionator","gameId":1,"links":{"websiteUrl":"https://www.curseforge.com/wow/addons/auctionator/x"}},
          {"id":2,"slug":"auctionator","gameId":1,"links":{"websiteUrl":"https://www.curseforge.com/wow/addons/auctionator"},
           "latestFiles":[{"displayName":"341","fileDate":"2026-10-13T00:00:00Z","releaseType":1,"gameVersions":["1.60.1"],
                           "downloadUrl":"https://edge.forgecdn.net/files/1/2/Auctionator-341.zip"}]}],
          "pagination":{"index":0,"pageSize":50,"resultCount":2,"totalCount":2}}"#;
        let list: ModList = serde_json::from_str(json).unwrap();
        let m = addon_with_slug(list, "auctionator").unwrap();
        assert_eq!(m.id, 1, "the first match wins");

        let list: ModList = serde_json::from_str(json).unwrap();
        let m = list.data.into_iter().nth(1).unwrap();
        let r = release_of(m, 2, Flavor::Forever).unwrap();
        assert_eq!(r.version.as_str(), "341");
        assert_eq!(r.url, "https://www.curseforge.com/wow/addons/auctionator");
        assert!(r.download.is_some());

        // Another game's project, or another kind of WoW project, is not it.
        let other: ModList = serde_json::from_str(
            r#"{"data":[{"id":3,"slug":"auctionator","gameId":432},
                        {"id":4,"slug":"auctionator","gameId":1,"links":{"websiteUrl":"https://www.curseforge.com/wow/customization/auctionator"}}]}"#,
        )
        .unwrap();
        assert!(addon_with_slug(other, "auctionator").is_none());
        let empty: ModList = serde_json::from_str(r#"{"data":[]}"#).unwrap();
        assert!(addon_with_slug(empty, "auctionator").is_none());
    }

    #[test]
    fn picks_the_file_for_the_flavor() {
        let retail = File {
            display_name: "v1".into(),
            file_date: None,
            release_type: 1,
            download_url: None,
            game_versions: vec!["12.1.5".into(), "Retail".into()],
            hashes: vec![],
            file_length: None,
        };
        let era = File {
            game_versions: vec!["1.15.9".into()],
            ..retail.clone()
        };
        let unknown = File {
            game_versions: vec![],
            ..retail.clone()
        };
        assert!(targets(&retail, Flavor::Retail));
        assert!(!targets(&retail, Flavor::Vanilla));
        assert!(targets(&era, Flavor::Vanilla));
        assert!(targets(&unknown, Flavor::Classic));
    }
}
