//! Discovery of installed addons in an `Interface/AddOns` directory.

use std::path::{Path, PathBuf};

use crate::discover::{self, DirListing, EntryKind};
use crate::manifest::SourceOverride;
use crate::sources::SourceRef;
use crate::toc::Toc;
use crate::version::Version;

/// Which game client the `.toc` targets. Blizzard uses suffixes on the file
/// name (`Addon_Mainline.toc`, `Addon_Vanilla.toc`, …) for multi-flavor addons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Flavor {
    /// Retail (`_Mainline`).
    #[default]
    Retail,
    /// Classic Era (`_Vanilla`).
    Vanilla,
    /// Other classic progressions (`_Cata`, `_Mists`, `_TBC`, `_Wrath`, …).
    Classic,
    /// WoW Classic Forever (product `wowf`, builds `1.60.x`, game type `camelot`).
    Forever,
}

impl Flavor {
    /// What the client answers to, most specific first: its game type, then
    /// its family. The same names serve as `.toc` file-name suffixes and as
    /// `[AllowLoadGameType …]` values (warcraft.wiki.gg, "TOC format").
    ///
    /// - `_Standard` beats the `_Mainline` family on Retail (12.1.5); WoW
    ///   Forever is a Mainline client too (`camelot`, alias `forever`, 1.60.1),
    ///   so ElvUI's `[ExcludeLoadGameType standard, classic]` keeps its line.
    /// - `_Classic` loads on every Classic client since 4.4.0, after the
    ///   client's own suffix. One `Classic` flavor covers TBC Anniversary,
    ///   Titan (Wrath), Cataclysm and Mists, so the build picks which: a TBC
    ///   client must not take `Addon_Mists.toc` over `Addon_TBC.toc`.
    /// - No legacy names: `_BCC` stopped loading in 2.5.5, `_WOTLKC` in 3.80.0,
    ///   and `_Retail` was never a suffix.
    pub fn game_types(self, interface: Option<u32>) -> &'static [&'static str] {
        match self {
            Flavor::Retail => &["standard", "mainline"],
            Flavor::Forever => &["camelot", "forever", "mainline"],
            Flavor::Vanilla => &["vanilla", "classic"],
            Flavor::Classic => match interface.map(|code| code / 10000) {
                Some(2) => &["tbc", "classic"],
                Some(3) => &["wrath", "classic"],
                Some(4) => &["cata", "classic"],
                Some(5) => &["mists", "classic"],
                // Build unknown: newest progression first, as live today.
                _ => &["mists", "cata", "wrath", "tbc", "classic"],
            },
        }
    }

    /// Flavor a `## Interface` code belongs to: `120105` → Retail, `11509` →
    /// Classic Era, `50504` → Classic (Mists), `16001` → Forever (1.60.x).
    pub fn of_interface(code: u32) -> Flavor {
        let major = code / 10000;
        let minor = (code / 100) % 100;
        match major {
            1 if minor >= 50 => Flavor::Forever,
            1 => Flavor::Vanilla,
            2..=9 => Flavor::Classic,
            _ => Flavor::Retail,
        }
    }

    /// Label for messages.
    pub fn label(self) -> &'static str {
        match self {
            Flavor::Retail => "Retail",
            Flavor::Vanilla => "Classic Era",
            Flavor::Classic => "Classic",
            Flavor::Forever => "Forever",
        }
    }
}

/// How an addon's `## Interface` list relates to the game it sits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compat {
    /// Lists the client's exact build.
    Exact,
    /// Built for this flavor, but an older build (`120007` while the game is
    /// `120105`): the game shows it as "out of date" and still loads it.
    /// Also when newer builds are listed beside an older one.
    Older {
        /// Highest build listed for this flavor below the client's.
        built_for: u32,
    },
    /// Built for this flavor, every listed build *newer* than the installed game.
    Newer {
        /// Lowest build listed for this flavor.
        built_for: u32,
    },
    /// Lists builds, none of them for this flavor.
    OtherFlavor,
    /// No `## Interface` line, or no build known for the client.
    Unknown,
}

impl Compat {
    /// Compare an `## Interface` list against the client build.
    pub fn of(interfaces: &[u32], flavor: Flavor, client_interface: Option<u32>) -> Compat {
        if interfaces.is_empty() {
            return Compat::Unknown;
        }
        let mine: Vec<u32> = interfaces
            .iter()
            .copied()
            .filter(|&c| Flavor::of_interface(c) == flavor)
            .collect();
        if mine.is_empty() {
            return Compat::OtherFlavor;
        }
        let Some(current) = client_interface else {
            return Compat::Unknown;
        };
        if mine.contains(&current) {
            return Compat::Exact;
        }
        // A list that straddles the client (`120005, 120200` on 12.1.5) has a
        // build the game loads as out of date: that one is what the user gets.
        let below = mine.iter().copied().filter(|&c| c < current).max();
        match below {
            Some(built_for) => Compat::Older { built_for },
            None => Compat::Newer {
                built_for: mine.iter().copied().min().unwrap_or(0),
            },
        }
    }

    /// What a site's list of game versions says about this client, for
    /// search results: like [`Compat::of`], except that a Classic client
    /// with a known build counts only the builds of its own progression.
    ///
    /// One `Classic` flavor covers TBC Anniversary, Wrath, Titan, Cataclysm
    /// and Mists, but a file for one does not load on another. Tukui lists
    /// ElvUI for `["12.1.5","1.60.1","5.5.4","1.15.9","2.5.6"]`: to
    /// [`Compat::of`] a Wrath 3.4.5 client sees Classic builds both sides of
    /// its own and calls it newer, when no ElvUI is offered for Wrath at all.
    ///
    /// With the game's build unknown, a listed version for the flavor is the
    /// best confirmation there is, and counts as [`Compat::Exact`]: Tukui
    /// lists ElvUI for 1.60.1, so it is offered for a Forever client whose
    /// build could not be read. [`Compat::Unknown`] stays for sites that list
    /// nothing.
    pub fn listed(interfaces: &[u32], flavor: Flavor, client_interface: Option<u32>) -> Compat {
        if client_interface.is_none() {
            return match Compat::of(interfaces, flavor, None) {
                Compat::Unknown if !interfaces.is_empty() => Compat::Exact,
                other => other,
            };
        }
        let Some(current) = client_interface.filter(|_| flavor == Flavor::Classic) else {
            return Compat::of(interfaces, flavor, client_interface);
        };
        let mine: Vec<u32> = interfaces
            .iter()
            .copied()
            .filter(|&c| Flavor::of_interface(c) != Flavor::Classic || progression(c) == progression(current))
            .collect();
        if mine.is_empty() && !interfaces.is_empty() {
            return Compat::OtherFlavor;
        }
        Compat::of(&mine, flavor, client_interface)
    }

    /// One or two words for a search result, about whether the site offers
    /// it for this game: `Forever`, `Out of date`, `Unverified`.
    pub fn label(self, flavor: Flavor) -> &'static str {
        match self {
            Compat::Exact => flavor.label(),
            Compat::Older { .. } => "Out of date",
            Compat::Newer { .. } => "Newer build",
            Compat::Unknown => "Unverified",
            Compat::OtherFlavor => "Other game",
        }
    }

    /// The sentence behind [`Compat::label`], for a help tip.
    pub fn describe(self, flavor: Flavor, client_interface: Option<u32>) -> String {
        let game = client_interface.map(interface_to_string);
        match (self, game) {
            (Compat::Exact, Some(game)) => format!("The site lists a file for {} {game}.", flavor.label()),
            (Compat::Exact, None) => format!(
                "The site lists a file for {}. The game's build is unknown, so it cannot be compared.",
                flavor.label()
            ),
            (Compat::Older { built_for }, Some(game)) => format!(
                "Built for {}, the game is {game}: loads as out of date.",
                interface_to_string(built_for)
            ),
            (Compat::Older { built_for }, None) => {
                format!(
                    "Built for {}: loads as out of date.",
                    interface_to_string(built_for)
                )
            }
            (Compat::Newer { built_for }, Some(game)) => {
                format!(
                    "Built for {}, the game is {game}.",
                    interface_to_string(built_for)
                )
            }
            (Compat::Newer { built_for }, None) => format!("Built for {}.", interface_to_string(built_for)),
            (Compat::Unknown, Some(_)) => format!(
                "The site does not say which game it is for. Tocsin checks the zip's .toc on \
                 Install and refuses one that is not for {}.",
                flavor.label()
            ),
            (Compat::Unknown, None) => format!(
                "The site does not say which game it is for, and the game's build is unknown. \
                 Tocsin checks the zip's .toc on Install and refuses one that is not for {}.",
                flavor.label()
            ),
            (Compat::OtherFlavor, _) => {
                format!("The site lists files for other games, not {}.", flavor.label())
            }
        }
    }
}

/// Which Classic progression a build belongs to: its major version, with
/// Titan (3.80.x) apart from Wrath (3.4.x) although both are 3.x.
fn progression(code: u32) -> (u32, bool) {
    let major = code / 10000;
    let minor = (code / 100) % 100;
    (major, major == 3 && minor >= 50)
}

/// `120105` → `12.1.5`.
pub fn interface_to_string(code: u32) -> String {
    format!("{}.{}.{}", code / 10000, (code / 100) % 100, code % 100)
}

/// Something wrong with how an addon sits on disk. Found at scan time, no
/// network involved; the game would ignore or mis-load such an addon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    /// The folder has `.toc` files, but none for this game flavor. The
    /// metadata shown comes from another flavor's `.toc`.
    NotForFlavor {
        /// Flavor of the game folder being scanned.
        flavor: Flavor,
    },
    /// WoW requires `<Folder>/<Folder>.toc`; this folder is named differently
    /// (typically a GitHub "Source code" zip: `Addon-main/Addon.toc`).
    Misnamed {
        /// Folder name the `.toc` implies.
        expected: String,
    },
    /// The folder is a source checkout (`.pkgmeta`, `.git`), not a packaged
    /// release: libraries may be missing and the version is unknown.
    SourceCheckout,
    /// `## Interface` lists this flavor only at an older build than the game.
    /// Blizzard flags it "out of date"; it usually still works.
    OutOfDate {
        /// Highest build listed.
        built_for: u32,
        /// The game's build.
        game: u32,
    },
}

impl Issue {
    /// Short, user-facing description.
    pub fn describe(&self) -> String {
        match self {
            Issue::NotForFlavor { flavor } => {
                format!("No .toc for {}: the game will not load it", flavor.label())
            }
            Issue::Misnamed { expected } => {
                format!("Folder should be named {expected}: the game will not load it")
            }
            Issue::SourceCheckout => {
                "Source checkout, not a release: version unknown, libraries may be missing".into()
            }
            Issue::OutOfDate { built_for, game } => format!(
                "Built for {}, game is {}: loads as out of date",
                interface_to_string(*built_for),
                interface_to_string(*game)
            ),
        }
    }

    /// Whether this is a hard problem (red) rather than a note (muted).
    pub fn is_blocking(&self) -> bool {
        !matches!(self, Issue::OutOfDate { .. })
    }
}

/// An addon folder found on disk.
#[derive(Debug, Clone)]
pub struct InstalledAddon {
    /// Folder name inside `AddOns` (the stable identity of an addon).
    pub folder: String,
    /// Full path of the addon folder.
    pub path: PathBuf,
    /// The `.toc` used for metadata.
    pub toc_path: PathBuf,
    /// Parsed metadata.
    pub toc: Toc,
    /// Installed version, if the author declared one.
    pub installed: Option<Version>,
    /// Where to look for updates, best first. Resolved from the `.toc`,
    /// replaced entirely by the user's manifest when it declares a source.
    pub sources: Vec<SourceRef>,
    /// Optional user-facing name override.
    pub display_name: String,
    /// Problems with the installation itself (see [`Issue`]).
    pub issues: Vec<Issue>,
    /// Lives in `.tocsin-disabled`: the game does not see it.
    pub disabled: bool,
}

impl InstalledAddon {
    /// Build from a folder, picking the best `.toc` for `flavor`.
    pub fn from_dir(dir: &Path, flavor: Flavor) -> Option<Self> {
        Self::from_dir_for(dir, &crate::client::GameClient::flavor_only(flavor))
    }

    /// Build from a folder for a specific game client (flavor and, when
    /// known, build), so `## Interface` can be checked exactly.
    pub fn from_dir_for(dir: &Path, client: &crate::client::GameClient) -> Option<Self> {
        let flavor = client.flavor;
        let folder = dir.file_name()?.to_str()?.to_string();
        // One listing serves the .toc pick and every discover heuristic.
        let listing = DirListing::read(dir).ok()?;
        let game_types = flavor.game_types(client.interface());
        let picked = pick_toc(&listing, &folder, game_types)?;
        let toc_path = picked.path;
        let toc = Toc::from_path_for(&toc_path, game_types).ok()?;

        let mut issues = Vec::new();
        // `## Interface` is the deterministic answer; the file-name suffix is
        // the fallback for .toc files that do not declare one.
        match Compat::of(&toc.interface_versions(), flavor, client.interface()) {
            Compat::OtherFlavor => issues.push(Issue::NotForFlavor { flavor }),
            Compat::Older { built_for } => {
                if let Some(game) = client.interface() {
                    issues.push(Issue::OutOfDate { built_for, game });
                }
            }
            Compat::Unknown if !picked.for_flavor => issues.push(Issue::NotForFlavor { flavor }),
            _ => {}
        }
        if let Some(expected) = picked.misnamed {
            issues.push(Issue::Misnamed { expected });
        }
        if is_source_checkout(&listing) {
            issues.push(Issue::SourceCheckout);
        }
        // `.toc` says `9.6`, Ver.lua says `$Revision: 37349 $` → `9.6.37349`.
        let installed = toc.version().map(|v| match discover::svn_revision_in(&listing) {
            Some(rev) if Version::parse(v).numbers().len() <= 2 => Version::parse(&format!("{v}.{rev}")),
            _ => Version::parse(v),
        });

        let display_name = toc.title().unwrap_or_else(|| folder.clone());
        let names = [folder.as_str(), display_name.as_str()];
        let sources = with_discovered_github(SourceRef::candidates_from_toc(&toc), &listing, &names);
        Some(Self {
            folder,
            path: dir.to_path_buf(),
            toc_path,
            toc,
            installed,
            sources,
            display_name,
            issues,
            disabled: false,
        })
    }

    /// The preferred source, if any.
    pub fn source(&self) -> Option<&SourceRef> {
        self.sources.first()
    }

    /// Put `source` first, dropping any other entry for the same project.
    pub fn prefer_source(&mut self, source: &SourceRef) {
        let key = source.project_key();
        self.sources
            .retain(|s| s != source && (key.is_none() || s.project_key() != key));
        self.sources.insert(0, source.clone());
    }

    /// Apply a user override from `tocsin.toml`.
    pub fn apply_override(&mut self, ov: &SourceOverride) {
        if let Some(src) = &ov.source {
            self.sources = vec![src.clone()];
        }
        if let Some(name) = &ov.name {
            self.display_name = name.clone();
        }
        if let Some(v) = &ov.version {
            self.installed = Some(Version::parse(v));
        }
    }
}

/// Add the GitHub repository the addon's docs link to, when the `.toc`
/// names none: after every source the `.toc` declares, before the pages to
/// check by hand. Without a CurseForge key the declared CurseForge entry is
/// skipped, so Routine (an id, a repository only in its changelog) is still
/// checked on GitHub; with one, the `.toc` wins. Ranking the docs link first
/// sent Auctionator 341, installed from CurseForge, to the repository in its
/// changelog header, which answers 404 since it went private. `names` (the
/// folder, the title) keep a link to another project from counting.
fn with_discovered_github(
    mut sources: Vec<SourceRef>,
    listing: &DirListing,
    names: &[&str],
) -> Vec<SourceRef> {
    if sources.iter().any(|s| matches!(s, SourceRef::Github { .. })) {
        return sources;
    }
    if let Some(gh) = discover::github_from_listing(listing, names) {
        let at = sources
            .iter()
            .position(|s| matches!(s, SourceRef::Manual { .. }))
            .unwrap_or(sources.len());
        sources.insert(at, gh);
    }
    sources
}

/// A `.pkgmeta` (BigWigs packager recipe) or a `.git` next to the `.toc` means
/// someone extracted a repository, not a packaged release (Details "Source
/// code" zips). Only presence matters, so a link counts without being followed.
fn is_source_checkout(listing: &DirListing) -> bool {
    listing
        .find_ci(".pkgmeta")
        .is_some_and(|e| e.kind != EntryKind::Dir)
        || listing.find_ci(".git").is_some()
}

/// Outcome of choosing a `.toc` in an addon folder.
struct PickedToc {
    path: PathBuf,
    /// Whether the file is meant for the requested flavor (or is flavor-less).
    for_flavor: bool,
    /// Folder name the `.toc` file name implies, when it differs from the real one.
    misnamed: Option<String>,
}

/// Every suffix a `.toc` file name may carry, the legacy ones included, so
/// `Addon_BCC.toc` is still recognised as the addon's file for another game.
const KNOWN_SUFFIXES: &[&str] = &[
    "standard", "mainline", "camelot", "forever", "vanilla", "classic", "tbc", "wrath", "cata", "mists",
    "bcc", "wotlkc", "wotlk", "mop", "retail",
];

/// Choose the `.toc` the client would load, given its game types (most
/// specific first, see [`Flavor::game_types`]), falling back sensibly.
///
/// Only regular files count: a `.toc` that is a symlink (or a folder named
/// `x.toc`) is never read, so it is not a candidate either and the next best
/// `.toc` wins.
fn pick_toc(listing: &DirListing, folder: &str, suffixes: &[&str]) -> Option<PickedToc> {
    let mut candidates: Vec<PathBuf> = listing
        .entries()
        .iter()
        .filter(|e| e.kind == EntryKind::File)
        .filter(|e| {
            Path::new(&e.name)
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("toc"))
        })
        .map(|e| listing.dir().join(&e.name))
        .collect();
    if candidates.is_empty() {
        return None;
    }
    candidates.sort();

    let names: Vec<&str> = candidates
        .iter()
        .filter_map(|p| p.file_name().and_then(|n| n.to_str()))
        .collect();
    if let Some((name, for_flavor)) = pick_toc_name(&names, folder, suffixes) {
        return Some(PickedToc {
            path: listing.dir().join(name),
            for_flavor,
            misnamed: None,
        });
    }

    let stem = |p: &PathBuf| {
        p.file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default()
    };
    let split = |s: &str| -> (String, Option<String>) {
        let (base, suffix) = split_suffix(s);
        (base.to_string(), suffix.map(str::to_string))
    };
    // 4) Any .toc: the folder is misnamed (source zip "Details-Damage-Meter-x/Details.toc").
    //    Prefer the flavor-less or flavor-matching one to name the expected folder.
    let best = candidates
        .iter()
        .find(|p| split(&stem(p)).1.is_none())
        .or_else(|| {
            candidates.iter().find(|p| {
                split(&stem(p))
                    .1
                    .as_deref()
                    .is_some_and(|x| suffixes.contains(&x))
            })
        })
        .or_else(|| candidates.first())?;
    let original_stem = best.file_stem().and_then(|s| s.to_str()).unwrap_or(folder);
    let (base_lower, suffix) = split(&stem(best));
    // Keep the author's casing from the file name.
    let expected = original_stem[..base_lower.len()].to_string();
    let for_flavor = suffix.is_none() || suffix.as_deref().is_some_and(|x| suffixes.contains(&x));
    Some(PickedToc {
        path: best.clone(),
        for_flavor,
        misnamed: Some(expected),
    })
}

/// Which of a folder's `.toc` file names the client loads, given its game
/// types (most specific first): `Folder_<type>.toc` (or `Folder-<type>.toc`),
/// then the flavor-less `Folder.toc`, then the folder's `.toc` for another
/// game. Returns the name and whether it is meant for this client. Shared by
/// the scan (files on disk) and the install check (files in a zip): Questie
/// ships `Questie.toc` (`## Interface: 00000`) beside `Questie_Forever.toc`,
/// and only the latter says what a Forever client gets.
pub(crate) fn pick_toc_name<'a>(
    names: &[&'a str],
    folder: &str,
    suffixes: &[&str],
) -> Option<(&'a str, bool)> {
    let folder = folder.to_ascii_lowercase();
    let stems: Vec<(&'a str, String)> = names
        .iter()
        .filter_map(|n| {
            let lower = n.to_ascii_lowercase();
            lower.strip_suffix(".toc").map(|s| (*n, s.to_string()))
        })
        .collect();
    let find = |want: &dyn Fn(&str) -> bool| stems.iter().find(|(_, s)| want(s)).map(|(n, _)| *n);
    for suffix in suffixes {
        let found = find(&|s: &str| s == format!("{folder}_{suffix}") || s == format!("{folder}-{suffix}"));
        if let Some(name) = found {
            return Some((name, true));
        }
    }
    if let Some(name) = find(&|s: &str| s == folder) {
        return Some((name, true));
    }
    // WeakAuras shipped without a Retail .toc: right addon, wrong game.
    find(&|s: &str| split_suffix(s).0 == folder).map(|name| (name, false))
}

/// `"weakauras_cata"` → `("weakauras", Some("cata"))`; `"details"` → `("details", None)`.
fn split_suffix(stem: &str) -> (&str, Option<&'static str>) {
    for suf in KNOWN_SUFFIXES {
        for sep in ['_', '-'] {
            if let Some(base) = stem.strip_suffix(suf).and_then(|b| b.strip_suffix(sep)) {
                return (base, Some(suf));
            }
        }
    }
    (stem, None)
}

/// Scan an `AddOns` directory for the given flavor.
pub fn scan_addons_dir(addons_dir: &Path) -> anyhow::Result<Vec<InstalledAddon>> {
    scan_addons_dir_for(addons_dir, Flavor::Retail)
}

/// Scan an `AddOns` directory, choosing `.toc` files for `flavor`.
pub fn scan_addons_dir_for(addons_dir: &Path, flavor: Flavor) -> anyhow::Result<Vec<InstalledAddon>> {
    scan_addons_dir_for_client(addons_dir, &crate::client::GameClient::flavor_only(flavor))
}

/// Scan an `AddOns` directory for a specific game client.
pub fn scan_addons_dir_for_client(
    addons_dir: &Path,
    client: &crate::client::GameClient,
) -> anyhow::Result<Vec<InstalledAddon>> {
    scan_counting_skipped(addons_dir, client).map(|(addons, _)| addons)
}

/// [`scan_addons_dir_for_client`], plus the folders that were not addons (no
/// usable `.toc`). Folders and no addons means the wrong folder was picked.
pub(crate) fn scan_counting_skipped(
    addons_dir: &Path,
    client: &crate::client::GameClient,
) -> anyhow::Result<(Vec<InstalledAddon>, Vec<PathBuf>)> {
    let mut dirs = Vec::new();
    for entry in std::fs::read_dir(addons_dir)? {
        let entry = entry?;
        // Skip files and symlinks: a symlinked "addon" could point anywhere.
        // `DirEntry::file_type` does not follow links.
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let path = entry.path();
        // Blizzard's own addons live in Interface/AddOns too on some setups;
        // dot-folders are ours (staging, backups) or someone's junk.
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("Blizzard_") || n.starts_with('.'))
        {
            continue;
        }
        dirs.push(path);
    }
    let mut out = build_all(&dirs, client);
    // Folder names differing only by case can coexist on Linux; the second key
    // keeps the order independent of which thread finished first.
    out.sort_by_cached_key(|a| (a.folder.to_lowercase(), a.folder.clone()));
    let skipped = dirs
        .into_iter()
        .filter(|d| !out.iter().any(|a| &a.path == d))
        .collect();
    Ok((out, skipped))
}

/// Upper bound on scan threads. Reading ~300 small folders is latency-bound
/// (one listing and two or three tiny reads each); past a handful of threads
/// the disk, not the CPU, is the limit.
const MAX_SCAN_THREADS: usize = 8;

/// Build every addon in `dirs`, on up to [`MAX_SCAN_THREADS`] threads.
///
/// Workers pull the next folder from a shared counter, so one huge folder
/// (DBM, hundreds of files) does not hold back a whole pre-assigned chunk.
/// The calling thread works too: if no thread can be spawned the scan still
/// completes, just sequentially.
fn build_all(dirs: &[PathBuf], client: &crate::client::GameClient) -> Vec<InstalledAddon> {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let threads = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .min(MAX_SCAN_THREADS)
        .min(dirs.len());
    let next = AtomicUsize::new(0);
    let work = || {
        let mut found = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(dir) = dirs.get(i) else { break found };
            if let Some(addon) = InstalledAddon::from_dir_for(dir, client) {
                found.push(addon);
            }
        }
    };
    std::thread::scope(|s| {
        let helpers: Vec<_> = (1..threads)
            .filter_map(|_| std::thread::Builder::new().spawn_scoped(s, work).ok())
            .collect();
        let mut out = work();
        for helper in helpers {
            match helper.join() {
                Ok(found) => out.extend(found),
                // Same outcome as the sequential scan had: the panic surfaces.
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_flavor_toc_then_plain() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Foo");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("Foo.toc"), "## Version: 1\n").unwrap();
        std::fs::write(dir.join("Foo_Mainline.toc"), "## Version: 2\n").unwrap();
        std::fs::write(dir.join("Foo_Vanilla.toc"), "## Version: 3\n").unwrap();

        let a = InstalledAddon::from_dir(&dir, Flavor::Retail).unwrap();
        assert_eq!(a.installed.unwrap().as_str(), "2");
        let a = InstalledAddon::from_dir(&dir, Flavor::Vanilla).unwrap();
        assert_eq!(a.installed.unwrap().as_str(), "3");
        let a = InstalledAddon::from_dir(&dir, Flavor::Classic).unwrap();
        assert_eq!(a.installed.unwrap().as_str(), "1");
        assert!(a.issues.is_empty());
    }

    fn client(flavor: Flavor, version: (u32, u32, u32)) -> crate::client::GameClient {
        crate::client::GameClient {
            flavor,
            product: None,
            version: Some(version),
        }
    }

    /// An addon folder `Foo` holding one `.toc` per name, each with its own
    /// `## Version` so the test can tell which one was picked.
    fn foo_with(tocs: &[&str]) -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Foo");
        std::fs::create_dir(&dir).unwrap();
        for name in tocs {
            std::fs::write(dir.join(format!("{name}.toc")), format!("## Version: {name}\n")).unwrap();
        }
        (tmp, dir)
    }

    fn picked(dir: &Path, client: &crate::client::GameClient) -> String {
        let a = InstalledAddon::from_dir_for(dir, client).unwrap();
        a.installed.unwrap().as_str().to_string()
    }

    #[test]
    fn classic_build_picks_its_own_suffix_before_the_family() {
        // Questie ships one .toc per Classic game plus the family fallback.
        let (_tmp, dir) = foo_with(&["Foo_Mists", "Foo_TBC", "Foo_Cata", "Foo_Classic"]);
        assert_eq!(picked(&dir, &client(Flavor::Classic, (2, 5, 6))), "Foo_TBC");
        assert_eq!(picked(&dir, &client(Flavor::Classic, (5, 5, 4))), "Foo_Mists");
        assert_eq!(picked(&dir, &client(Flavor::Classic, (4, 4, 2))), "Foo_Cata");
        // Titan Reforged (3.80) has no Wrath file here: the family wins.
        assert_eq!(picked(&dir, &client(Flavor::Classic, (3, 80, 2))), "Foo_Classic");
        assert_eq!(picked(&dir, &client(Flavor::Vanilla, (1, 15, 9))), "Foo_Classic");
    }

    #[test]
    fn classic_family_beats_the_plain_toc() {
        let (_tmp, dir) = foo_with(&["Foo", "Foo_Classic"]);
        let a = InstalledAddon::from_dir_for(&dir, &client(Flavor::Classic, (2, 5, 6))).unwrap();
        assert_eq!(a.installed.unwrap().as_str(), "Foo_Classic");
        assert!(a.issues.is_empty());
        assert_eq!(picked(&dir, &client(Flavor::Retail, (12, 1, 5))), "Foo");
    }

    #[test]
    fn standard_beats_mainline_and_forever_is_mainline() {
        let (_tmp, dir) = foo_with(&["Foo_Standard", "Foo_Mainline", "Foo_Vanilla"]);
        assert_eq!(picked(&dir, &client(Flavor::Retail, (12, 1, 5))), "Foo_Standard");
        // WoW Forever runs 1.60 but belongs to the Mainline family, not Classic.
        assert_eq!(picked(&dir, &client(Flavor::Forever, (1, 60, 1))), "Foo_Mainline");
        let (_tmp, dir) = foo_with(&["Foo_Mainline", "Foo_Camelot"]);
        assert_eq!(picked(&dir, &client(Flavor::Forever, (1, 60, 1))), "Foo_Camelot");
    }

    #[test]
    fn legacy_bcc_toc_no_longer_loads() {
        // `_BCC` stopped loading in 2.5.5: the file is the addon's, for no current game.
        let (_tmp, dir) = foo_with(&["Foo_BCC"]);
        let a = InstalledAddon::from_dir_for(&dir, &client(Flavor::Classic, (2, 5, 6))).unwrap();
        assert!(a.issues.contains(&Issue::NotForFlavor {
            flavor: Flavor::Classic
        }));
        assert!(a.issues.iter().all(|i| !matches!(i, Issue::Misnamed { .. })));
    }

    #[test]
    fn interface_decides_compatibility() {
        let f = Flavor::Retail;
        // BigWigs: every flavor, including the exact Retail build.
        let bw = [
            11508, 11509, 16001, 20505, 30405, 40402, 50504, 120100, 120105, 120107,
        ];
        assert_eq!(Compat::of(&bw, f, Some(120105)), Compat::Exact);
        assert_eq!(Compat::of(&bw, Flavor::Vanilla, Some(11509)), Compat::Exact);
        assert_eq!(Compat::of(&bw, Flavor::Forever, Some(16001)), Compat::Exact);
        assert_eq!(Compat::of(&bw, Flavor::Classic, Some(50504)), Compat::Exact);
        // WeakAuras package shipped without Retail.
        assert_eq!(
            Compat::of(&[40402, 50504, 11509], f, Some(120105)),
            Compat::OtherFlavor
        );
        // Routine built before 12.1.5.
        assert_eq!(
            Compat::of(&[120007, 120100], f, Some(120105)),
            Compat::Older { built_for: 120100 }
        );
        assert_eq!(
            Compat::of(&[120200], f, Some(120105)),
            Compat::Newer { built_for: 120200 }
        );
        // Builds both sides of the client: the older one is what loads.
        assert_eq!(
            Compat::of(&[120200, 120005], f, Some(120105)),
            Compat::Older { built_for: 120005 }
        );
        // No build known: only the flavor can be judged.
        assert_eq!(Compat::of(&[120100], f, None), Compat::Unknown);
        assert_eq!(Compat::of(&[40402], f, None), Compat::OtherFlavor);
        assert_eq!(Compat::of(&[], f, Some(120105)), Compat::Unknown);
        assert_eq!(interface_to_string(120105), "12.1.5");
        assert_eq!(interface_to_string(16001), "1.60.1");
    }

    #[test]
    fn a_classic_listing_counts_only_the_clients_progression() {
        // ElvUI on Tukui: Retail, Forever, Mists, Classic Era, TBC.
        let elvui = [120105, 16001, 50504, 11509, 20506];
        let c = Flavor::Classic;
        // No Wrath build listed: not offered for a Wrath client.
        assert_eq!(Compat::listed(&elvui, c, Some(30405)), Compat::OtherFlavor);
        assert_eq!(Compat::listed(&elvui, c, Some(20506)), Compat::Exact);
        assert_eq!(
            Compat::listed(&elvui, c, Some(50505)),
            Compat::Older { built_for: 50504 }
        );
        // Titan (3.80.x) is not Wrath (3.4.x).
        assert_eq!(Compat::listed(&[30405], c, Some(38002)), Compat::OtherFlavor);
        assert_eq!(Compat::listed(&[38002], c, Some(38002)), Compat::Exact);
        // Build unknown: a listed version for the flavor is the confirmation.
        assert_eq!(Compat::listed(&elvui, c, None), Compat::Exact);
        assert_eq!(Compat::listed(&elvui, Flavor::Forever, None), Compat::Exact);
        assert_eq!(Compat::listed(&[120105], c, None), Compat::OtherFlavor);
        assert_eq!(Compat::listed(&[], c, None), Compat::Unknown);
        // Another flavor: the plain comparison.
        assert_eq!(
            Compat::listed(&elvui, Flavor::Forever, Some(16001)),
            Compat::Exact
        );
        assert_eq!(Compat::listed(&[], c, Some(30405)), Compat::Unknown);
    }

    #[test]
    fn fit_labels_and_tips_for_search_results() {
        let f = Flavor::Forever;
        assert_eq!(Compat::Exact.label(f), "Forever");
        assert_eq!(Compat::Exact.label(Flavor::Vanilla), "Classic Era");
        assert_eq!(Compat::Older { built_for: 1 }.label(f), "Out of date");
        assert_eq!(Compat::Newer { built_for: 1 }.label(f), "Newer build");
        assert_eq!(Compat::Unknown.label(f), "Unverified");
        assert_eq!(Compat::OtherFlavor.label(f), "Other game");

        assert_eq!(
            Compat::Exact.describe(f, Some(16001)),
            "The site lists a file for Forever 1.60.1."
        );
        assert_eq!(
            Compat::Exact.describe(f, None),
            "The site lists a file for Forever. The game's build is unknown, so it cannot be compared."
        );
        assert_eq!(
            Compat::Older { built_for: 120100 }.describe(Flavor::Retail, Some(120105)),
            "Built for 12.1.0, the game is 12.1.5: loads as out of date."
        );
        assert_eq!(
            Compat::Older { built_for: 120100 }.describe(Flavor::Retail, None),
            "Built for 12.1.0: loads as out of date."
        );
        assert_eq!(
            Compat::Newer { built_for: 16002 }.describe(f, Some(16001)),
            "Built for 1.60.2, the game is 1.60.1."
        );
        assert_eq!(
            Compat::Newer { built_for: 16002 }.describe(f, None),
            "Built for 1.60.2."
        );
        assert_eq!(
            Compat::OtherFlavor.describe(f, Some(16001)),
            "The site lists files for other games, not Forever."
        );
        for c in [Compat::Unknown, Compat::Exact, Compat::OtherFlavor] {
            assert!(c.describe(f, None).ends_with('.'));
        }
        assert_eq!(
            Compat::Unknown.describe(f, Some(16001)),
            "The site does not say which game it is for. Tocsin checks the zip's .toc on \
             Install and refuses one that is not for Forever."
        );
        assert_eq!(
            Compat::Unknown.describe(f, None),
            "The site does not say which game it is for, and the game's build is unknown. Tocsin \
             checks the zip's .toc on Install and refuses one that is not for Forever."
        );
    }

    #[test]
    fn flags_missing_flavor_misnamed_and_source_checkouts() {
        let tmp = tempfile::tempdir().unwrap();
        // WeakAuras package without a Retail .toc.
        let wa = tmp.path().join("WeakAuras");
        std::fs::create_dir(&wa).unwrap();
        std::fs::write(wa.join("WeakAuras_Cata.toc"), "## Version: 5.22.1\n").unwrap();
        std::fs::write(wa.join("WeakAuras_Vanilla.toc"), "## Version: 5.22.1\n").unwrap();
        let a = InstalledAddon::from_dir(&wa, Flavor::Retail).unwrap();
        assert_eq!(
            a.issues,
            vec![Issue::NotForFlavor {
                flavor: Flavor::Retail
            }]
        );
        assert!(InstalledAddon::from_dir(&wa, Flavor::Classic)
            .unwrap()
            .issues
            .is_empty());

        // GitHub "Source code" zip of Details, extracted as-is.
        let d = tmp.path().join("Details-Damage-Meter-DetailsRetail.v9.1.0");
        std::fs::create_dir(&d).unwrap();
        std::fs::write(d.join("Details.toc"), "## Title: Details\n").unwrap();
        std::fs::write(d.join("Details-BCC.toc"), "## Title: Details\n").unwrap();
        std::fs::write(d.join(".pkgmeta"), "move-folders:\n").unwrap();
        let a = InstalledAddon::from_dir(&d, Flavor::Retail).unwrap();
        assert_eq!(
            a.issues,
            vec![
                Issue::Misnamed {
                    expected: "Details".into()
                },
                Issue::SourceCheckout
            ]
        );
        assert!(a.toc_path.ends_with("Details.toc"));
    }

    #[test]
    fn symlinked_toc_is_skipped_not_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let elsewhere = tmp.path().join("elsewhere.toc");
        std::fs::write(&elsewhere, "## Version: 666\n").unwrap();
        let dir = tmp.path().join("Foo");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("Foo.toc"), "## Version: 1\n").unwrap();
        if !discover::try_symlink_file(&elsewhere, &dir.join("Foo_Mainline.toc")) {
            eprintln!("symlinks not permitted here, skipping");
            return;
        }
        // The flavor .toc is a link: ignored, the plain Foo.toc wins.
        let a = InstalledAddon::from_dir(&dir, Flavor::Retail).unwrap();
        assert_eq!(a.installed.unwrap().as_str(), "1");
        assert!(a.toc_path.ends_with("Foo.toc"));

        // Only a linked .toc: no addon, and no crash.
        let only = tmp.path().join("Bar");
        std::fs::create_dir(&only).unwrap();
        assert!(discover::try_symlink_file(&elsewhere, &only.join("Bar.toc")));
        assert!(InstalledAddon::from_dir(&only, Flavor::Retail).is_none());
    }

    /// Junctions need no privilege on Windows, so this runs where symlinks
    /// cannot be made: a junctioned addon folder and a junction posing as a
    /// `.toc` are both ignored.
    #[cfg(windows)]
    #[test]
    fn junctions_are_links_on_windows() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("target");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("Evil.toc"), "## Version: 666\n").unwrap();
        let addons = tmp.path().join("AddOns");
        let foo = addons.join("Foo");
        std::fs::create_dir_all(&foo).unwrap();
        std::fs::write(foo.join("Foo.toc"), "## Version: 1\n").unwrap();
        let junction = |link: &Path| {
            std::process::Command::new("cmd")
                .arg("/C")
                .arg("mklink")
                .arg("/J")
                .arg(link)
                .arg(&target)
                .output()
                .is_ok_and(|o| o.status.success())
        };
        if !junction(&addons.join("Evil")) || !junction(&foo.join("Foo_Mainline.toc")) {
            eprintln!("junctions not available here, skipping");
            return;
        }
        let listing = DirListing::read(&foo).unwrap();
        assert_eq!(
            listing.find_ci("foo_mainline.toc").map(|e| e.kind),
            Some(EntryKind::Link)
        );
        let list = scan_addons_dir(&addons).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].installed.as_ref().unwrap().as_str(), "1");
    }

    #[test]
    fn zygor_revision_and_routine_changelog_come_from_one_listing() {
        let tmp = tempfile::tempdir().unwrap();
        let z = tmp.path().join("ZygorGuidesViewer");
        std::fs::create_dir(&z).unwrap();
        std::fs::write(z.join("ZygorGuidesViewer.toc"), "## Version: 9.6\n").unwrap();
        std::fs::write(z.join("Ver.lua"), r#"ZGV.revision = "$Revision: 37349 $""#).unwrap();
        let a = InstalledAddon::from_dir(&z, Flavor::Retail).unwrap();
        assert_eq!(a.installed.unwrap().as_str(), "9.6.37349");

        let r = tmp.path().join("Routine");
        std::fs::create_dir(&r).unwrap();
        std::fs::write(
            r.join("Routine.toc"),
            "## Version: v12.0.376\n## X-Wago-ID: QN53j5KB\n",
        )
        .unwrap();
        std::fs::write(
            r.join("CHANGELOG.md"),
            "## [v12.0.351](https://github.com/LoyalFTW/Midnight-Routine/tree/v12.0.351)",
        )
        .unwrap();
        let a = InstalledAddon::from_dir(&r, Flavor::Retail).unwrap();
        assert!(matches!(a.source(), Some(SourceRef::Github { repo, .. }) if repo == "Midnight-Routine"));
        assert!(a.issues.is_empty());
    }

    #[test]
    fn a_changelog_link_ranks_after_what_the_toc_declares() {
        // Auctionator 341 as extracted by hand from its CurseForge zip.
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path().join("Auctionator");
        std::fs::create_dir(&d).unwrap();
        std::fs::write(
            d.join("Auctionator.toc"),
            "## Interface: 120100, 120105, 16001, 50504, 38000, 20506, 11508, 11509\n\
             ## Title: Auctionator\n## Version: 341\n\
             ## X-Website: https://www.curseforge.com/wow/addons/auctionator\n",
        )
        .unwrap();
        std::fs::write(
            d.join("CHANGELOG.md"),
            "# Auctionator\n\n## [341](https://github.com/TheMouseNest/Auctionator/tree/341) (2026-10-13)\n\
             [Full Changelog](https://github.com/TheMouseNest/Auctionator/compare/340...341) \n",
        )
        .unwrap();
        let a = InstalledAddon::from_dir(&d, Flavor::Forever).unwrap();
        let providers: Vec<&str> = a.sources.iter().map(SourceRef::provider).collect();
        assert_eq!(providers, ["CurseForge", "GitHub", "Manual"]);
        assert_eq!(
            a.sources[0],
            SourceRef::CurseForgeSlug {
                slug: "auctionator".into()
            }
        );

        // Routine's shape with its id: the changelog still beats the manual
        // page, and comes after the CurseForge id.
        let r = tmp.path().join("Routine");
        std::fs::create_dir(&r).unwrap();
        std::fs::write(r.join("Routine.toc"), "## X-Curse-Project-ID: 1472162\n").unwrap();
        std::fs::write(
            r.join("CHANGELOG.md"),
            "## [v12.0.351](https://github.com/LoyalFTW/Midnight-Routine/tree/v12.0.351)",
        )
        .unwrap();
        let a = InstalledAddon::from_dir(&r, Flavor::Retail).unwrap();
        let providers: Vec<&str> = a.sources.iter().map(SourceRef::provider).collect();
        assert_eq!(providers, ["CurseForge", "GitHub"]);
    }

    #[test]
    fn parallel_scan_is_complete_and_sorted() {
        let tmp = tempfile::tempdir().unwrap();
        // More folders than threads, mixed case, plus folders the scan must skip.
        let names: Vec<String> = (0..40)
            .map(|i| {
                if i % 2 == 0 {
                    format!("addon{i:02}")
                } else {
                    format!("Addon{i:02}")
                }
            })
            .collect();
        for n in &names {
            let d = tmp.path().join(n);
            std::fs::create_dir(&d).unwrap();
            std::fs::write(d.join(format!("{n}.toc")), "## Version: 1\n").unwrap();
        }
        std::fs::create_dir(tmp.path().join("NoToc")).unwrap();
        std::fs::create_dir(tmp.path().join(".tocsin-backup")).unwrap();

        let list = scan_addons_dir(tmp.path()).unwrap();
        let got: Vec<&str> = list.iter().map(|a| a.folder.as_str()).collect();
        assert_eq!(got, names.iter().map(String::as_str).collect::<Vec<_>>());
        assert!(scan_addons_dir(&tmp.path().join("NoToc")).unwrap().is_empty());
    }

    #[test]
    fn scan_skips_files_and_blizzard() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join("Blizzard_X")).unwrap();
        std::fs::write(tmp.path().join("Blizzard_X/Blizzard_X.toc"), "## Version: 1").unwrap();
        std::fs::write(tmp.path().join("stray.txt"), "").unwrap();
        let dir = tmp.path().join("Bar");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("Bar.toc"), "## Title: Bar\n## X-WoWI-ID: 12\n").unwrap();

        let list = scan_addons_dir(tmp.path()).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].folder, "Bar");
        assert!(matches!(list[0].source(), Some(SourceRef::WowInterface { .. })));
    }
}
