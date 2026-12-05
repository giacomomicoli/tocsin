//! The addon list: which addons one installation holds and where each comes
//! from, written to a file the user carries to another PC, where
//! [`crate::import`] reads it back and installs every addon again from its
//! own source. Addon files are never copied, and nothing of `WTF` (settings,
//! profiles) is read or written.
//!
//! ```toml
//! # Tocsin addon list: the addons of one game folder and where each comes from.
//! format = 1
//! game = "retail"
//!
//! [[addon]]
//! folder = "Routine"
//! name = "Routine"
//! version = "v12.0.378"
//!
//! [[addon.sources]]
//! type = "github"
//! owner = "LoyalFTW"
//! repo = "Midnight-Routine"
//!
//! [[addon.members]]
//! folder = "RoutineData"
//! version = "v12.0.378"
//!
//! [overrides.ZygorGuidesViewer]
//! name = "Zygor Guides"
//! source = { type = "manual", url = "https://zygorguides.com/" }
//! ```
//!
//! A family is one entry, under its head: its members either come in the
//! head's zip (WeakAuras' five folders) or from the head's source under
//! their own name (RoutineData, a second asset of Routine's release); a
//! member published elsewhere (a third-party HandyNotes plugin) carries its
//! own `sources`. `overrides` are the user's `tocsin.toml` declarations for
//! the listed folders, without the version, which belongs to this PC.
//!
//! An imported list is untrusted input: someone else may have written it.
//! It is read under a size cap, never through a link; every entry is parsed
//! on its own, so one bad entry is reported and the rest still import; and
//! every field that can reach a path or a URL is validated (plain folder
//! names, [`SourceRef::is_valid`]).

use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::addon::{Flavor, InstalledAddon};
use crate::family;
use crate::manifest::{Manifest, SourceOverride};
use crate::sources::SourceRef;

/// The format this build writes, and the newest it reads.
pub const FORMAT: u32 = 1;
/// Largest list file accepted. An entry is about 200 bytes: a library of a
/// thousand addons stays far below this.
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// Most entries read from one file; the rest are reported as rejected.
pub const MAX_ENTRIES: usize = 2000;
/// Most members read for one entry (BigWigs has about a dozen).
const MAX_MEMBERS: usize = 64;
/// Most sources read for one addon (a `.toc` advertises four at most).
const MAX_SOURCES: usize = 8;
/// Longest display name kept, in characters.
const MAX_NAME: usize = 100;
/// Longest version kept, in characters.
const MAX_VERSION: usize = 64;

/// What heads the file, so whoever opens it knows what it is for.
const HEADER: &str = "# Tocsin addon list: the addons of one game folder and where each comes from.\n\
# On the other PC: Settings → Move addons → Import list. Settings and profiles (WTF) are not in it.\n\n";

/// Errors reading or writing a list file. Written for the user.
#[derive(Debug, thiserror::Error)]
pub enum ListError {
    /// Missing, unreadable or unwritable.
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// A folder or a link where the file should be.
    #[error("not a plain file")]
    NotAFile,
    /// Larger than [`MAX_FILE_BYTES`].
    #[error("the file is too large to be an addon list")]
    TooLarge,
    /// Not UTF-8 TOML, or TOML without `format`.
    #[error("this is not a Tocsin addon list")]
    NotAList,
    /// Written by a newer Tocsin, in a format this one cannot read.
    #[error("this list was made by a newer Tocsin; update Tocsin to import it")]
    Newer,
    /// The destination lies in the game folder (`WTF` or `Interface`).
    #[error("save the list outside the game folder")]
    InGameFolder,
    /// Serialisation failed (never expected).
    #[error("could not write the list: {0}")]
    Write(String),
}

/// A whole addon list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddonList {
    /// The game the list was made from, when it says (and this build knows it).
    pub game: Option<Flavor>,
    /// One entry per family, in folder order.
    pub addons: Vec<Entry>,
    /// The user's `tocsin.toml` overrides of the listed folders, version left out.
    pub overrides: BTreeMap<String, SourceOverride>,
}

/// One family: its head and the folders that come with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    /// The head's folder in `AddOns`.
    pub folder: String,
    /// Display name.
    pub name: String,
    /// Installed version, for the user's information: an import installs the
    /// latest release, not this one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Where it comes from, best first; empty when no source is known.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<SourceRef>,
    /// The other folders of the family.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<Member>,
}

/// A folder of a family other than its head.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Member {
    /// Its folder in `AddOns`.
    pub folder: String,
    /// Installed version, when it has its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Its own sources, when they are not the head's; empty means the head's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<SourceRef>,
}

/// An entry (or a member, or an override) left out of an imported list,
/// and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    /// Its folder, when it had a readable one.
    pub folder: Option<String>,
    /// Why, for the user.
    pub reason: String,
}

impl Rejected {
    /// Short label for the plan's rows.
    pub fn label(&self) -> &'static str {
        "Left out"
    }
}

/// An imported list and what of it could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// The usable part.
    pub list: AddonList,
    /// What was left out.
    pub rejected: Vec<Rejected>,
}

/// The name the list goes by in a file: `retail`, `classic-era`, `classic`,
/// `forever`.
pub fn game_key(flavor: Flavor) -> &'static str {
    match flavor {
        Flavor::Retail => "retail",
        Flavor::Vanilla => "classic-era",
        Flavor::Classic => "classic",
        Flavor::Forever => "forever",
    }
}

fn game_of(key: &str) -> Option<Flavor> {
    [Flavor::Retail, Flavor::Vanilla, Flavor::Classic, Flavor::Forever]
        .into_iter()
        .find(|f| game_key(*f) == key)
}

/// A file name to offer in the save dialog: `tocsin-addons-retail.toml`.
pub fn file_name(flavor: Flavor) -> String {
    format!("tocsin-addons-{}.toml", game_key(flavor))
}

/// The list of `addons` (one installation, as scanned, overrides applied),
/// one entry per family under its head. `manifest` gives the overrides to
/// carry over.
pub fn build(addons: &[InstalledAddon], manifest: &Manifest, flavor: Flavor) -> AddonList {
    let mut entries: Vec<Entry> = family::group(addons)
        .into_iter()
        .map(|fam| {
            let head = &addons[fam.head];
            let head_sources = valid_sources(&head.sources);
            let members = fam
                .members
                .iter()
                .map(|&i| {
                    let m = &addons[i];
                    let own = valid_sources(&m.sources);
                    Member {
                        folder: m.folder.clone(),
                        version: m.installed.as_ref().map(|v| v.as_str().to_string()),
                        // The head's, as most members ride along: said once.
                        sources: if own.first() == head_sources.first() {
                            Vec::new()
                        } else {
                            own
                        },
                    }
                })
                .collect();
            Entry {
                folder: head.folder.clone(),
                name: head.display_name.clone(),
                version: head.installed.as_ref().map(|v| v.as_str().to_string()),
                sources: head_sources,
                members,
            }
        })
        .collect();
    entries.sort_by_cached_key(|e| e.folder.to_lowercase());
    let listed: HashSet<&str> = addons.iter().map(|a| a.folder.as_str()).collect();
    let overrides = manifest
        .overrides
        .iter()
        .filter(|(folder, _)| listed.contains(folder.as_str()))
        .map(|(folder, ov)| (folder.clone(), portable(ov)))
        .filter(|(_, ov)| *ov != SourceOverride::default())
        .collect();
    AddonList {
        game: Some(flavor),
        addons: entries,
        overrides,
    }
}

/// An override as it travels: the version is this PC's, the rest is the
/// user's choice and holds on the other PC too.
fn portable(ov: &SourceOverride) -> SourceOverride {
    SourceOverride {
        name: ov.name.clone(),
        source: ov.source.clone().filter(SourceRef::is_valid),
        version: None,
        ignore: ov.ignore,
    }
}

fn valid_sources(sources: &[SourceRef]) -> Vec<SourceRef> {
    sources
        .iter()
        .filter(|s| s.is_valid())
        .take(MAX_SOURCES)
        .cloned()
        .collect()
}

/// The file's shape for writing: fields in an order TOML accepts.
#[derive(Serialize)]
struct Written<'a> {
    format: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    game: Option<&'static str>,
    addon: &'a [Entry],
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    overrides: &'a BTreeMap<String, SourceOverride>,
}

/// The text of `list`, header comment first.
pub fn to_text(list: &AddonList) -> Result<String, ListError> {
    let written = Written {
        format: FORMAT,
        game: list.game.map(game_key),
        addon: &list.addons,
        overrides: &list.overrides,
    };
    let body = toml::to_string_pretty(&written).map_err(|e| ListError::Write(e.to_string()))?;
    Ok(format!("{HEADER}{body}"))
}

/// Write `list` to `path`, a file the user picked: to a new temporary file
/// beside it, then renamed over it, so a crash never leaves half a list and
/// a link at `path` is replaced, never written through. Refused inside a
/// game folder (`WTF`, `Interface`) of `game_folders` (`AddOns` paths).
pub fn save(list: &AddonList, path: &Path, game_folders: &[PathBuf]) -> Result<(), ListError> {
    if in_game_folder(path, game_folders) {
        return Err(ListError::InGameFolder);
    }
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) {
        return Err(ListError::NotAFile);
    }
    let text = to_text(list)?;
    let name = path.file_name().ok_or(ListError::NotAFile)?.to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.tocsin-tmp"));
    // A leftover from a crash is ours to replace; anything else is not.
    match std::fs::symlink_metadata(&tmp) {
        Ok(m) if m.is_file() => std::fs::remove_file(&tmp)?,
        Ok(_) => return Err(ListError::NotAFile),
        Err(_) => {}
    }
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()));
    if let Err(e) = written.and_then(|()| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

/// Whether `path` lies in the `WTF` or `Interface` folder of one of the
/// games (`AddOns` paths): `WTF` is never written, and `AddOns` holds addon
/// folders only. Compared on the real paths, links resolved.
fn in_game_folder(path: &Path, game_folders: &[PathBuf]) -> bool {
    let Some(dir) = path.parent().and_then(|p| p.canonicalize().ok()) else {
        return false;
    };
    // An `AddOns` folder picked as such (no `Interface` above it) counts too.
    let around = |d: &PathBuf| match d.parent().and_then(Path::parent) {
        Some(root) if d.ends_with("Interface/AddOns") => vec![root.join("WTF"), root.join("Interface")],
        _ => vec![d.clone()],
    };
    game_folders
        .iter()
        .flat_map(around)
        .filter_map(|p| p.canonicalize().ok())
        .any(|forbidden| dir.starts_with(forbidden))
}

/// Read the list at `path`, a file the user picked: a plain file (not a
/// link), at most [`MAX_FILE_BYTES`]. Blocking.
pub fn read(path: &Path) -> Result<Parsed, ListError> {
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.is_file() {
        return Err(ListError::NotAFile);
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(ListError::TooLarge);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(ListError::TooLarge);
    }
    let text = String::from_utf8(bytes).map_err(|_| ListError::NotAList)?;
    parse(&text)
}

/// Read a list from its text: the file as a whole must be TOML with a
/// `format` this build knows; each entry is then taken or rejected on its own.
pub fn parse(text: &str) -> Result<Parsed, ListError> {
    let table: toml::Table = toml::from_str(text).map_err(|_| ListError::NotAList)?;
    match table.get("format").and_then(toml::Value::as_integer) {
        None => return Err(ListError::NotAList),
        Some(n) if n > i64::from(FORMAT) => return Err(ListError::Newer),
        Some(_) => {}
    }
    let game = table.get("game").and_then(toml::Value::as_str).and_then(game_of);
    let mut rejected = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut addons = Vec::new();
    let items = table.get("addon").and_then(toml::Value::as_array);
    for (i, item) in items.into_iter().flatten().enumerate() {
        if i >= MAX_ENTRIES {
            rejected.push(Rejected {
                folder: folder_of(item),
                reason: format!("more than {MAX_ENTRIES} addons in the list"),
            });
            continue;
        }
        match entry(item, &mut seen, &mut rejected) {
            Ok(e) => addons.push(e),
            Err(reason) => rejected.push(Rejected {
                folder: folder_of(item),
                reason,
            }),
        }
    }
    let overrides = table
        .get("overrides")
        .and_then(toml::Value::as_table)
        .map(|t| overrides(t, &seen, &mut rejected))
        .unwrap_or_default();
    Ok(Parsed {
        list: AddonList {
            game,
            addons,
            overrides,
        },
        rejected,
    })
}

/// The folder an item names, cleaned for display, when it names one.
fn folder_of(item: &toml::Value) -> Option<String> {
    item.get("folder")
        .and_then(toml::Value::as_str)
        .map(|f| clean_text(f, MAX_NAME))
        .filter(|f| !f.is_empty())
}

/// One `[[addon]]` table. `seen` holds the folders taken so far, lowercase:
/// a folder listed twice is taken once.
fn entry(
    item: &toml::Value,
    seen: &mut HashSet<String>,
    rejected: &mut Vec<Rejected>,
) -> Result<Entry, String> {
    let folder = item
        .get("folder")
        .and_then(toml::Value::as_str)
        .ok_or("no folder name")?;
    take_folder(folder, seen)?;
    let name = item
        .get("name")
        .and_then(toml::Value::as_str)
        .map(|n| clean_text(n, MAX_NAME))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| folder.to_string());
    let members = item.get("members").and_then(toml::Value::as_array);
    let members = members
        .into_iter()
        .flatten()
        .take(MAX_MEMBERS)
        .filter_map(|m| match member(m, seen) {
            Ok(m) => Some(m),
            Err(reason) => {
                rejected.push(Rejected {
                    folder: folder_of(m),
                    reason,
                });
                None
            }
        })
        .collect();
    Ok(Entry {
        folder: folder.to_string(),
        name,
        version: version_of(item),
        sources: sources_of(item),
        members,
    })
}

fn member(item: &toml::Value, seen: &mut HashSet<String>) -> Result<Member, String> {
    let folder = item
        .get("folder")
        .and_then(toml::Value::as_str)
        .ok_or("no folder name")?;
    take_folder(folder, seen)?;
    Ok(Member {
        folder: folder.to_string(),
        version: version_of(item),
        sources: sources_of(item),
    })
}

/// Accept `folder` once: a plain name `AddOns` can hold, not seen before.
fn take_folder(folder: &str, seen: &mut HashSet<String>) -> Result<(), String> {
    if !is_folder_name(folder) {
        return Err("not a valid addon folder name".into());
    }
    if !seen.insert(folder.to_lowercase()) {
        return Err("listed twice".into());
    }
    Ok(())
}

/// A name that can only ever be one folder directly in `AddOns`: no path
/// separator, no `..`, no dot-folder (Tocsin's own), nothing Windows would
/// store differently (see [`crate::archive`]).
pub(crate) fn is_folder_name(f: &str) -> bool {
    !f.is_empty() && f.len() <= 255 && !f.starts_with('.') && crate::archive::is_portable_component(f)
}

fn version_of(item: &toml::Value) -> Option<String> {
    item.get("version")
        .and_then(toml::Value::as_str)
        .map(|v| clean_text(v, MAX_VERSION))
        .filter(|v| !v.is_empty())
}

/// The valid sources of an item; an unknown provider (Wago, dropped) or a
/// source that fails [`SourceRef::is_valid`] is left out, the rest kept.
fn sources_of(item: &toml::Value) -> Vec<SourceRef> {
    let list = item.get("sources").and_then(toml::Value::as_array);
    list.into_iter()
        .flatten()
        .take(MAX_SOURCES)
        .filter_map(|v| v.clone().try_into::<SourceRef>().ok())
        .filter(SourceRef::is_valid)
        .collect()
}

/// The `[overrides]` table: only for folders the list has, each field
/// checked like the rest. A version is ignored: it belongs to the other PC.
fn overrides(
    table: &toml::Table,
    listed: &HashSet<String>,
    rejected: &mut Vec<Rejected>,
) -> BTreeMap<String, SourceOverride> {
    let mut out = BTreeMap::new();
    for (folder, value) in table {
        if !is_folder_name(folder) || !listed.contains(&folder.to_lowercase()) {
            rejected.push(Rejected {
                folder: Some(clean_text(folder, MAX_NAME)),
                reason: "a setting for an addon the list does not have".into(),
            });
            continue;
        }
        let source = value.get("source").cloned().map(|v| v.try_into::<SourceRef>());
        let source = match source {
            None => None,
            Some(Ok(s)) if s.is_valid() => Some(s),
            Some(_) => {
                rejected.push(Rejected {
                    folder: Some(folder.clone()),
                    reason: "its declared source is not valid".into(),
                });
                continue;
            }
        };
        let ov = SourceOverride {
            name: value
                .get("name")
                .and_then(toml::Value::as_str)
                .map(|n| clean_text(n, MAX_NAME))
                .filter(|n| !n.is_empty()),
            source,
            version: None,
            ignore: value
                .get("ignore")
                .and_then(toml::Value::as_bool)
                .unwrap_or(false),
        };
        if ov != SourceOverride::default() {
            out.insert(folder.clone(), ov);
        }
    }
    out
}

/// `s` without control characters, trimmed, at most `max` characters.
fn clean_text(s: &str, max: usize) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An installation as the Routine and Zygor scenarios of
    /// `fixtures/README.md` leave it: Routine and RoutineData from one
    /// repository, Zygor with no source but the user's manual override.
    pub(crate) fn library(root: &Path) -> Vec<InstalledAddon> {
        let write = |folder: &str, toc: &str| {
            let dir = root.join(folder);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(format!("{folder}.toc")), toc).unwrap();
        };
        write(
            "Routine",
            "## Title: Routine\n## Author: LoyalFTW\n## Version: v12.0.378\n\
             ## X-Website: https://github.com/LoyalFTW/Midnight-Routine\n\
             ## OptionalDeps: RoutineData\n",
        );
        write(
            "RoutineData",
            "## Title: Routine Data\n## Author: LoyalFTW\n## Version: v12.0.378\n\
             ## X-Website: https://github.com/LoyalFTW/Midnight-Routine\n",
        );
        write(
            "ZygorGuidesViewer",
            "## Title: Zygor Guides Viewer\n## Version: 9.6\n",
        );
        crate::Library::load(root, &manifest()).unwrap().addons
    }

    pub(crate) fn manifest() -> Manifest {
        toml::from_str(
            r#"
[addons.ZygorGuidesViewer]
name = "Zygor Guides"
source = { type = "manual", url = "https://zygorguides.com/" }
version = "9.6.37349"
"#,
        )
        .unwrap()
    }

    #[test]
    fn a_family_is_one_entry_under_its_head() {
        let tmp = tempfile::tempdir().unwrap();
        let list = build(&library(tmp.path()), &manifest(), Flavor::Retail);
        let folders: Vec<&str> = list.addons.iter().map(|e| e.folder.as_str()).collect();
        assert_eq!(folders, ["Routine", "ZygorGuidesViewer"]);
        let routine = &list.addons[0];
        assert_eq!(routine.version.as_deref(), Some("v12.0.378"));
        assert_eq!(
            routine.sources.first(),
            Some(&SourceRef::Github {
                owner: "LoyalFTW".into(),
                repo: "Midnight-Routine".into(),
                tag_prefix: None,
            })
        );
        // Same repository as its head: said once, under the head.
        assert_eq!(
            routine.members,
            vec![Member {
                folder: "RoutineData".into(),
                version: Some("v12.0.378".into()),
                sources: Vec::new(),
            }]
        );
    }

    #[test]
    fn overrides_travel_without_their_version() {
        let tmp = tempfile::tempdir().unwrap();
        let list = build(&library(tmp.path()), &manifest(), Flavor::Retail);
        let zygor = &list.addons[1];
        assert_eq!(zygor.name, "Zygor Guides");
        assert!(matches!(zygor.sources.as_slice(), [SourceRef::Manual { .. }]));
        let ov = &list.overrides["ZygorGuidesViewer"];
        assert_eq!(ov.name.as_deref(), Some("Zygor Guides"));
        assert_eq!(ov.version, None);
        assert!(ov.source.is_some());
    }

    #[test]
    fn a_written_list_reads_back_the_same() {
        let tmp = tempfile::tempdir().unwrap();
        let list = build(&library(tmp.path()), &manifest(), Flavor::Vanilla);
        let text = to_text(&list).unwrap();
        assert!(text.starts_with("# Tocsin addon list"));
        assert!(text.contains("game = \"classic-era\""));
        let back = parse(&text).unwrap();
        assert_eq!(back.rejected, Vec::new());
        assert_eq!(back.list, list);
    }

    #[test]
    fn save_writes_the_file_and_read_takes_it_back() {
        let tmp = tempfile::tempdir().unwrap();
        let addons = tmp.path().join("AddOns");
        let list = build(&library(&addons), &manifest(), Flavor::Retail);
        let path = tmp.path().join(file_name(Flavor::Retail));
        save(&list, &path, &[]).unwrap();
        // Over an earlier export, too.
        save(&list, &path, &[]).unwrap();
        assert_eq!(read(&path).unwrap().list, list);
        let left: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left.len(), 2, "no temporary file left: {left:?}");
    }

    #[test]
    fn save_refuses_the_game_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("_retail_");
        let addons = game.join("Interface").join("AddOns");
        std::fs::create_dir_all(&addons).unwrap();
        std::fs::create_dir_all(game.join("WTF").join("Account")).unwrap();
        let list = build(&library(&addons), &manifest(), Flavor::Retail);
        let folders = [addons.clone()];
        for dir in [game.join("WTF").join("Account"), addons.clone()] {
            let r = save(&list, &dir.join("list.toml"), &folders);
            assert!(matches!(r, Err(ListError::InGameFolder)), "{}", dir.display());
        }
        // Beside the game folder is fine.
        save(&list, &game.join("list.toml"), &folders).unwrap();
        // A bare AddOns folder added as it is.
        let bare = tmp.path().join("AddOns");
        std::fs::create_dir_all(&bare).unwrap();
        let r = save(&list, &bare.join("list.toml"), std::slice::from_ref(&bare));
        assert!(matches!(r, Err(ListError::InGameFolder)));
    }

    #[test]
    fn read_refuses_large_files_and_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let big = tmp.path().join("big.toml");
        std::fs::write(&big, vec![b'#'; MAX_FILE_BYTES as usize + 1]).unwrap();
        assert!(matches!(read(&big), Err(ListError::TooLarge)));
        assert!(matches!(read(tmp.path()), Err(ListError::NotAFile)));
    }

    #[cfg(unix)]
    #[test]
    fn read_never_follows_a_link() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real.toml");
        std::fs::write(&real, "format = 1\n").unwrap();
        let link = tmp.path().join("link.toml");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(matches!(read(&link), Err(ListError::NotAFile)));
    }

    #[test]
    fn other_files_are_not_lists() {
        assert!(matches!(parse("not = [toml"), Err(ListError::NotAList)));
        // Tocsin's own config is TOML but not a list.
        assert!(matches!(
            parse("[settings]\ngame_folders = []\n"),
            Err(ListError::NotAList)
        ));
        assert!(matches!(parse("format = 2\n"), Err(ListError::Newer)));
        let empty = parse("format = 1\n").unwrap();
        assert!(empty.list.addons.is_empty() && empty.list.game.is_none());
    }

    #[test]
    fn a_bad_entry_is_rejected_alone() {
        let text = r#"
format = 1
game = "a game from the future"

[[addon]]
folder = "../../WTF"

[[addon]]
name = "no folder"

[[addon]]
folder = "Routine"
name = "Routine\u0007"
sources = [
  { type = "github", owner = "..", repo = "x" },
  { type = "wago", id = "abc" },
  { type = "github", owner = "LoyalFTW", repo = "Midnight-Routine" },
]
members = [{ folder = "RoutineData" }, { folder = ".tocsin-backup" }, { folder = "routine" }]

[[addon]]
folder = "routine"

[[addon]]
folder = "Zygor"
sources = [{ type = "manual", url = "javascript:alert(1)" }]

[overrides.Zygor]
source = { type = "manual", url = "file:///etc/passwd" }

[overrides.Elsewhere]
ignore = true
"#;
        let parsed = parse(text).unwrap();
        assert_eq!(parsed.list.game, None);
        let folders: Vec<&str> = parsed.list.addons.iter().map(|e| e.folder.as_str()).collect();
        assert_eq!(folders, ["Routine", "Zygor"]);
        let routine = &parsed.list.addons[0];
        assert_eq!(routine.name, "Routine");
        // The bad source and the unknown provider are dropped, the good one kept.
        assert_eq!(routine.sources.len(), 1);
        assert!(routine.sources[0].is_valid());
        let members: Vec<&str> = routine.members.iter().map(|m| m.folder.as_str()).collect();
        assert_eq!(members, ["RoutineData"]);
        // A manual link the browser rule refuses is no source at all.
        assert!(parsed.list.addons[1].sources.is_empty());
        assert!(parsed.list.overrides.is_empty());
        let reasons: Vec<(Option<&str>, &str)> = parsed
            .rejected
            .iter()
            .map(|r| (r.folder.as_deref(), r.reason.as_str()))
            .collect();
        assert_eq!(
            reasons,
            [
                (Some("../../WTF"), "not a valid addon folder name"),
                (None, "no folder name"),
                (Some(".tocsin-backup"), "not a valid addon folder name"),
                (Some("routine"), "listed twice"),
                (Some("routine"), "listed twice"),
                (Some("Elsewhere"), "a setting for an addon the list does not have"),
                (Some("Zygor"), "its declared source is not valid"),
            ]
        );
    }

    #[test]
    fn long_and_odd_text_is_cut_and_cleaned() {
        let text = format!(
            "format = 1\n[[addon]]\nfolder = \"A\"\nname = \"{}\"\nversion = \"1\\n2\"\n",
            "x".repeat(500)
        );
        let parsed = parse(&text).unwrap();
        let a = &parsed.list.addons[0];
        assert_eq!(a.name.chars().count(), MAX_NAME);
        assert_eq!(a.version.as_deref(), Some("12"));
    }
}
