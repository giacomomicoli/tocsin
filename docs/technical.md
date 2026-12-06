# Tocsin under the hood

The [README](../README.md) is for using Tocsin. This page is for the curious:
how it guesses where an addon comes from, where it keeps its files, what it
sends over the network, and how to build it.

## How it finds the source

Every addon ships a `.toc` file, and most of them already say where they come
from:

```
## Version: v12.0.376
## X-Curse-Project-ID: 1472162
## X-WoWI-ID: 17019
## X-Website: https://github.com/Author/Addon
```

Tocsin turns those lines into update sources, best first, and skips the ones
you have no key for. When the `.toc` undersells its addon, a few small,
well-known files in the addon's root are consulted too — read-only, size-capped:

| Signal | Effect |
|---|---|
| GitHub link in `X-Website` | GitHub, no key needed |
| `X-WoWI-ID` / `X-Tukui-ProjectID` | WoWInterface / Tukui, no key needed |
| `X-Curse-Project-ID`, or failing it a `curseforge.com/wow/addons/<slug>` page in `X-Website` | CurseForge, with your key (the page is looked up by its slug) |
| GitHub link only in `CHANGELOG` or `README`, to a repository named after the addon (folder or title) | GitHub, no key needed, after every source the `.toc` declares |
| Any other `X-Website` | Shown as *Check manually* |

A source that answers 404 (a repository made private, a project deleted) is
not an error while another source or a page to check by hand is left: the
check moves on to it.
| `$Revision: N $` in `Ver.lua` | Appended when `## Version` is just `9.6` |
| `## Interface` vs the game's build | *No .toc for Retail* / *out of date* decided by numbers, not guesses |
| Same GitHub repo, `## X-Part-Of`, `## Dependencies` by the same author (or by a plugin named after its core, `HandyNotes_X`), or `## OptionalDeps` by the same author | Grouped as a family; a library another author's addon requires (QuestieDB) stays on its own |

An addon's companions inherit its repository, so *Routine Data* is checked
against the same place as *Routine*. When one repository releases several
addons under different tags (`v12.0.376` for Routine, `dv12.0.13` for Routine
Data), the right one is picked from the release's file names, or from how
close each is to the installed version.

Which game and build a folder belongs to comes from Blizzard's own
`.flavor.info` and `.build.info` files, so Retail, Classic Era, Classic and
WoW Classic Forever are told apart exactly, and sources that publish one file
per flavor (CurseForge, GitHub release assets) are asked for the right one.
A GitHub release built with the BigWigs packager carries a `release.json`
beside its zips, saying which games and builds each zip was made for; Tocsin
reads it, takes the zip listed for your game (a Classic client only one of
its own progression, Titan apart from Wrath), and shows when that zip is for
an older or newer build than yours, as search does. Without the file, or
when it lists nothing for your game, the zip is picked by its name
(`-classic`, `-cata`, `-forever`…) as before, and the `.toc` inside is
checked on install.
The build number decides first: Blizzard reuses product codes for other
games (`wow_classic_beta` carried the Mists beta, then WoW Forever 1.60;
`wow_classic_era_ptr` tests TBC Anniversary). The product code, then the
folder name, are fallbacks for a `.build.info` that lacks the row; their
table reflects what each product carries as of October 2026.

An addon that ships one `.toc` per game is read the way the client reads it
(warcraft.wiki.gg, "TOC format"): the client's own suffix first, then its
family, then the plain `Addon.toc`. Retail takes `_Standard`, then
`_Mainline`. WoW Forever is a Mainline client: `_Camelot` or `_Forever`,
then `_Mainline`. Every Classic client takes its own suffix (`_Vanilla`,
`_TBC`, `_Wrath`, `_Cata`, `_Mists`, chosen by the build), then `_Classic`.
The same names answer `[AllowLoadGameType …]` conditions. The legacy
`_BCC` and `_WOTLKC` suffixes no longer load in the game, so Tocsin reports
such a file as meant for another game.

What Tocsin installed is remembered by release, so an author who forgets to
bump `## Version` in the package cannot make it look stale again.

Wago is not supported: its API key is a paid Patreon perk. `X-Wago-ID` lines
in a `.toc` are ignored, and an old `type = "wago"` override in `tocsin.toml`
reads as no override.

## Search

| Searched | Key | How |
|---|---|---|
| WoWInterface | none | Its whole catalog (about 6 MB, 8 000+ addons) is downloaded when you open the page (at most once every six hours), then searched locally: names first, most downloaded this month first |
| Tukui | none | ElvUI and Tukui |
| GitHub | none | Repositories named like your query, Lua only, most starred first |
| CurseForge | yours | Most popular first |

Results from a catalog (CurseForge, WoWInterface, Tukui) come before those
only GitHub knows. GitHub search is best effort: anything named like the
query shows up, including ports for private servers, and whether a
repository publishes a release zip is only known when you press *Install*.
Search runs when you press Enter, not while you type: GitHub allows ten
searches a minute without a token.

Each catalog lists the game versions a project has files for: CurseForge
per file (`latestFilesIndexes`), Tukui one per client (`patch`), WoWInterface
the versions an author marked it compatible with (half the catalog has none).
Those are compared with the selected client (`Compat::listed`): a project
listed only for other games is dropped, and each hit says whether its site
lists this build, an older or a newer one, or nothing at all (*Unverified*,
always so on GitHub). A Classic client counts only its own progression:
ElvUI lists TBC and Mists builds but no Wrath one, so a Wrath client does
not see it. CurseForge is also asked for the client's version type, so its
twenty answers are the most popular for that game; for Classic the build
picks the progression, and nothing is sent while the build is unknown.

## Overriding the guess

For the rare addon Tocsin gets wrong, `tocsin.toml` accepts overrides keyed
by the addon's folder name. It lives next to Tocsin's settings:
`%APPDATA%\tocsin\config\tocsin.toml` on Windows,
`~/.config/tocsin/tocsin.toml` on Linux. See `tocsin.example.toml`.

```toml
[addons.SomeAddon]
source = { type = "github", owner = "someone", repo = "some-addon" }
version = "1.2.3"    # when the .toc lies
ignore = true        # leave it out of checks
```

Keys can also come from the environment (`TOCSIN_CURSEFORGE_KEY`,
`TOCSIN_GITHUB_TOKEN`); those win over the stored ones and show as read-only
in Settings.

## Where things go

- Settings from earlier builds, which used another folder on Windows and
  macOS, are moved over once at start-up (by rename, never through a link,
  and only when the new folder does not exist yet).
- Downloads: `%LOCALAPPDATA%\tocsin\cache\downloads\` (Windows),
  `~/.cache/tocsin/downloads/` (Linux). A zip is deleted as soon as it is
  installed (Rollback uses the backup folders, not the zip), and anything
  left there for more than a week is removed at start-up. Safe to delete at
  any time. A large zip (a 450 MB voice-over pack) needs as much free space
  there, and as much again in `AddOns` while it unpacks.
- Library icons: `%LOCALAPPDATA%\tocsin\cache\icons\` (Windows),
  `~/.cache/tocsin/icons/` (Linux). A few KB each, fetched again after a
  week and removed at start-up once older than that. Safe to delete.
- Previous versions and the install log: `AddOns\.tocsin-backup\`. Also safe
  to delete; you just lose Rollback and Restore.
- Disabled addons: `AddOns\.tocsin-disabled\`. Move a folder back up a level
  to re-enable it by hand.
- Unpacking happens in `AddOns\.tocsin-staging\`, which is empty between
  operations and cleaned at start-up.
- An exported addon list (*Settings → Move addons*) goes where you save it,
  and nowhere else; Tocsin keeps no copy.

[install-design.md](install-design.md) explains the install mechanics and why.

## Security posture

Tocsin reads your AddOns folder and talks to the public APIs of GitHub,
CurseForge, Tukui and WoWInterface over HTTPS, plus the two image hosts of
addon icons and the picture hosts of addon pages (listed below, `i.imgur.com`
among them). That's the whole surface, and the code is written to keep it
that way:

- `#![forbid(unsafe_code)]` everywhere; TLS through rustls, no OpenSSL.
- HTTPS enforced before any request leaves the process; short timeouts;
  response bodies capped at 1 MiB while they stream (a compressed or chunked
  answer is counted as it arrives, never buffered first); at most six
  requests in flight. The one exception is WoWInterface's catalog, capped at
  16 MiB (it is about 6 MB), decoded off the async workers, kept in memory
  only, and fetched at most once every six hours.
- Files it reads: `.toc`, `CHANGELOG`/`README`, `Ver.lua` in each addon, and
  Blizzard's `.flavor.info` / `.build.info` — top level only, size-capped
  (a `.toc` over 1 MiB, like QuestieDB's 15 MB "baked" build, is read up to
  its first 1 MiB, where the header is; the other files are skipped whole),
  never through a symlink or junction (a linked `.toc` or doc file is
  ignored, a linked addon folder is skipped). When a game folder is added,
  the picked folder is listed one level deep (no further) to find flavor
  folders, and each is accepted only if it has a `.flavor.info` file, a
  WoW executable (`Wow.exe`, `WowClassic.exe`, …) or a `WTF` folder; they
  are only checked for existence, and a link does not count.
- A folder in `AddOns` that is not an addon (no `.toc` of its own) is
  listed one level deep, and so are the folders inside it (at most 64),
  to tell whether it wraps addon folders one level too deep (a zip unpacked
  with Windows' "Extract all"). Only directory listings are read, never a
  file, never through a link; nothing deeper is looked at.
- The game executable of each added folder is opened once per launch (and
  when the folder is added) for its icon, shown in the sidebar; it is never
  run. It is about 80 MB and is not read whole: only its PE headers, its
  resource directory and one icon picture, each piece at most 64 KiB (the
  picture 256 KiB), at offsets checked against the file and its sections,
  never through a link, off the interface thread. The picture is decoded by
  the same code and under the same limits as a downloaded icon: a PNG, or a
  32-bit icon bitmap (header and size checked, at most 512 pixels a side).
  Nothing of it is written to disk, and Tocsin ships no Blizzard art: an
  executable without a usable icon leaves the two letters. Outside the game
  folder: its
  own `tocsin.toml`, and its cached icons (256 KiB each at most, decoded
  under the same limits as a download). Fonts and logos are built into the
  program; no asset file is read at runtime.
- Writes only inside `AddOns` (the addon folders it installs, plus its three
  dot-folders), its own config and cache directories, and the one file the
  user names in the save window when exporting an addon list (below). Never
  `WTF`, never anything else.
  The Microsoft Store package (see [microsoft-store.md](microsoft-store.md))
  runs the same exe with only the `runFullTrust` capability; Windows moves
  its settings and cache into the package's own folder, nothing else changes.
  If one of the dot-folders, or an addon folder about to be moved, is a link,
  Tocsin refuses to touch it rather than write wherever it points.
- *Move up* on a folder that wraps addon folders renames each of them from
  `AddOns\<Wrapper>\<Folder>` to `AddOns\<Folder>`, like an install from that
  folder: the wrapper is looked at again first and must still hold only
  addon folders (no link among them), folders of the same name already in
  `AddOns` go to the backup after the user confirms, and every rename is
  undone if one fails. The wrapper itself is removed only when empty; what
  else is in it (a README) stays. Nothing is copied or deleted.
- Settings and cache from earlier builds are moved over once at start-up:
  one rename per folder, only when the new folder does not exist yet, refused
  when the old folder or its parent is a link; nothing is copied or overwritten.
- The install log (`AddOns\.tocsin-backup\installs.toml`) decides what gets
  moved and deleted, so it is not trusted blindly: it is size-capped, and a
  record naming anything but plain folder names and its own backup folder is
  dropped on load. An install updates only the record of the zip's own folder (the
  addon's name, or `install::main_folder`), never one found through another
  folder: two addons can ship the same library folder, which then moves to
  the release installed last, and no other release's folders are evicted.
- Delete is the one permanent deletion of addon files the user asks for. It
  accepts only a family the log records as removed, so it never reaches a
  folder in the game's sight: a disabled addon is first removed (moved to the
  backup), then its kept copy is renamed into `.tocsin-staging` and deleted
  after the log forgets it. The copy must be a real folder, not a link, and
  `remove_dir_all` deletes a link found inside it, never what it points to.
  Nothing is written outside the dot-folders it already used, and `WTF` is
  not touched.
- *Check for Tocsin updates* (Settings) is the one request that is not
  about addons: a GET of `api.github.com/repos/giacomomicoli/tocsin/releases`
  (a host already used for GitHub addons, so no new host), through
  `http::Http`, uncached, with the GitHub token if there is one. It runs
  only when the button is pressed: no start-up check, no timer. It tells
  GitHub that this address runs Tocsin, and nothing about the addons. Only
  the newest stable release's version is used, shown only if it is a plain
  `1.2.3` (`app_release::plain_version`); the release page the user is
  sent to is built by the app from that number
  (`https://github.com/giacomomicoli/tocsin/releases/tag/v<version>`),
  never taken from the answer, and goes through the same `https://` check
  as every link. Nothing is downloaded and the program never replaces
  itself: its releases are not signed, and the checksum sits beside the zip
  on the same release, so an updater would trust whoever controls the
  release. The Store's copy has no button and sends no request: the Store
  updates it. It is told apart at start-up by the exe's path (under
  `WindowsApps`) and an `AppxManifest.xml` beside it, checked for presence
  only, nothing read (`desktop::installed_from_store`).
- Redirects are checked before they are followed: an API request stays on
  the host it was sent to, and a download may only hop between the
  providers' own hosts (GitHub → its asset CDN, say), over HTTPS, three hops
  at most.
- Checking a GitHub addon whose release carries the packager's
  `release.json` costs one more request: that small JSON file, fetched from
  where the zips are (`github.com`, redirected to its asset CDN) under the
  download hosts' redirect rules, the 1 MiB body cap, a short timeout, and
  without the token. It is asked once per run, however many folders share
  the release. A file that is missing, too large or not what the packager
  writes only means the zip is picked by its name.
- Downloads come only from the providers' own hosts; a zip is inspected
  before extraction (no `..`, absolute paths, symlinks, Windows device names
  such as `CON` or `aux.lua`, names ending in a dot or space, dot-folders at
  the root; folders only at the root, or one wrapper folder holding only
  addon folders, which is left out on extraction; a GitHub "Source code"
  zip is refused) and verified against the provider's
  digest when there is one. Zip-bomb limits count the bytes actually
  unpacked, not the sizes the zip claims (20 000 entries, 256 MiB per file,
  2 GiB in all). Folders are swapped with renames, undone if any step fails.
- A zip may be 256 MiB at most, counted as it streams to disk. Past that,
  only when the provider declared the file's size before the download
  (CurseForge's `fileLength`, a GitHub asset's `size`) — the voice-over packs
  are 300–500 MB of audio. Such a zip is capped at exactly its declared size,
  must reach it, and is refused outright above 2 GiB; an install from search
  asks first ("Download 453 MB?"). Updates of an addon already installed do
  not ask again.
- Downloads have no fixed overall timeout: one stops after 30 seconds
  without a byte, and within a deadline sized to the file (five minutes at
  least, else enough for a 1 Mbit/s line: an hour for 450 MB). A connection
  that drops is picked up where it stopped with a `Range` request, three
  times at most, from the provider host that answered, and only for the same
  file (`If-Range`, plus the size and the digest checks). The body is asked
  for uncompressed, so offsets are the file's. A resume only appends to the
  `.part` file the same download still holds open; a `.part` left by an
  earlier run is deleted, never resumed (in the fallback cache under the
  shared temp dir, someone else could have written it).
- Before a download, and before unpacking, the free space of the disk it
  goes to is checked (the file's size plus 64 MB, or as much again for a
  small one); a disk that fills up anyway is reported as such, and the
  partial file or staging folder is removed.
- Installing something new from search never replaces an existing folder
  silently: when the zip ships folders you already have (a bundled `Ace3`
  or `LibStub`, say) Tocsin names them and asks first.
- A search sends what you typed (trimmed, 64 characters at most) to the
  GitHub and CurseForge search endpoints, and nothing else about your
  addons. CurseForge also gets which game client you play, as its version
  type id (`gameVersionTypeId`: Retail, Classic Era, Forever, or the Classic
  progression your build belongs to), so that its twenty answers are the
  most popular for that game; GitHub gets nothing about the client.
  WoWInterface and Tukui are searched locally in their catalogs.
  Installing a result goes through the same download checks as an update.
- Addon icons come only from `media.forgecdn.net` (CurseForge logos) and
  `cdn-wow.mmoui.com` (WoWInterface thumbnails), over HTTPS, checked on
  every redirect hop; nothing is sent but the request for the picture. A
  file is read up to 256 KiB, four at a time, only for the addons and
  results on screen. Its format is taken from its first bytes, PNG or JPEG
  only; the decoder refuses pictures over 512 pixels a side or 4 MiB of
  memory, and runs off the interface thread. Decoded icons are kept in
  memory (300 at most, about 5 MiB); one that fails shows the two letters
  instead.
- Library icons are also cached on disk (see *Where things go*) as Tocsin's
  own 64-pixel PNGs, named after a hash of the address; a cached file is
  read back under the same size cap and decoder limits, never through a
  link. Search icons are never written to disk.
- To find the logos of your installed addons, Tocsin sends CurseForge (with
  your key) the CurseForge ids of every installed addon that has one, 20 to
  a request, once per session; the update check alone only asks about the
  addons CurseForge actually serves. No key, no request. An addon whose
  `.toc` names its CurseForge page but no id is checked by sending
  CurseForge the slug from that page (`/v1/mods/search?gameId=1&slug=…`),
  which tells it the same as the id would: that you have this addon. WoWInterface
  thumbnails come from its catalog only when you already opened *Get
  addons*: the 6 MB catalog is never downloaded for icons.
- An addon page (opened by clicking an addon's name) costs one or two
  requests to the site it comes from, through the documented APIs only:
  CurseForge `GET /v1/mods/{id}` (the same as its update check, usually
  answered from the run's cache) and `GET /v1/mods/{id}/description`, with
  your key; GitHub `GET /repos/{owner}/{repo}` and its README rendered as
  HTML, with your token if any; WoWInterface's `filedetails` and Tukui's
  `addon` answers, the same as their update checks. Each tells that site
  which addon you looked at, nothing more. The answers are API JSON under
  the same 1 MiB cap and same-host redirect rule as any other.
- The description (HTML, BBCode or Markdown, all untrusted) is converted to
  plain blocks of text by Tocsin's own code in a single pass, without
  recursion and within fixed limits (800 blocks, 40 pictures, 256 KiB of
  text). Nothing in it is run, styled or fetched as it is: only the tags
  for structure are read, `<script>`, `<style>` and `<svg>` are skipped
  whole, an embedded video becomes a link. Every link becomes an
  `https://` address the browser rule below accepts (old `http://` links
  are upgraded), or no link at all.
- Pictures on an addon page (screenshots, images in the description) come
  only from `media.forgecdn.net`, `cdn-wow.mmoui.com`, `storage.tukui.org`,
  GitHub's `camo.githubusercontent.com` (its proxy for every outside picture
  of a README), `github.com` / `raw.githubusercontent.com` and the two
  `*-images.githubusercontent.com` hosts of pictures pasted into a README,
  and `i.imgur.com`, the one host that is not a provider's: CurseForge
  descriptions keep their pictures there more than anywhere else, and
  fetching one tells Imgur your address and which picture you looked at.
  Every redirect hop is checked against the same list. Any other picture is
  shown as a link, never fetched. A file is read up to 8 MiB, two at a
  time, only while its page is open; its format is taken from its first
  bytes (PNG, JPEG, or GIF of which only the first frame); the decoder
  refuses pictures over 4096 pixels a side or 48 MiB of memory and runs off
  the interface thread; the picture is then scaled down to fit at most
  1280×1600. One page holds at most 96 MiB of pictures; past that, a
  picture is shown as a link. Nothing of a page is written to disk, and
  closing it drops its pictures and stops their downloads.
- Only `https://` links are ever handed to your browser.
- Keys live in the OS credential store (Credential Manager on Windows, the
  Secret Service on Linux). They are read once per session, are
  never shown back in Settings (only whether one is set), and debug output
  prints "set" in their place. There is no key in this repository and no key
  baked into the binary. When the store cannot be reached (a Linux desktop
  with no keyring running), saving a key fails with a message naming the
  environment variable to use instead; the key is never written anywhere
  else as a fallback.
- *Move addons* (Settings) exports and imports an addon list: a TOML file
  (`tocsin_core::export`) of folder names, display names, versions,
  sources and the user's `tocsin.toml` overrides for those folders (the
  version override left out). No path, no key, nothing of `WTF`.
  - Export writes only the file the user names in the system's save
    window, through a new temporary file beside it (created exclusively,
    never through a link) renamed over it. A destination inside the `WTF`
    or `Interface` folder of a game folder added to Tocsin, or a folder,
    is refused.
  - Import reads only the file the user picks in the open window: a plain
    file, not a link, at most 1 MiB, UTF-8. It is untrusted (anyone can
    write one): it must be TOML with a `format` this build knows; each
    entry is then read on its own and a bad one is left out and listed,
    the rest still import; at most 2000 entries, 64 members each, names
    and versions cut and stripped of control characters. Folder names
    must be plain names `AddOns` can hold (no separator, no `..`, no
    dot-folder, nothing Windows would store differently), and a source is
    kept only if every field is one Tocsin would derive itself (GitHub
    owner and repository, slugs and tag prefixes in their own character
    sets, ids above zero, a manual page that passes the `https://` browser
    rule); anything else is dropped before it can reach a path or a URL.
  - Nothing is downloaded until the user has seen the plan and pressed
    *Install*. The installs are the same as from search: the latest release
    from the addon's own source, downloads only from the providers' hosts,
    each zip inspected before extraction, six downloads at a time and one
    unpack at a time. A zip that would replace a folder that was in
    `AddOns` before the import is not installed (the import cannot ask);
    one shipping a folder another addon of the same import installed
    replaces it like any install, into the backup. The list's overrides are
    added to `tocsin.toml` for folders it has none for.
  - The requests are those of installing the same addons from search: each
    provider learns which of its addons you install. The list itself is
    never sent anywhere.
- On Linux, the folder dialog (and the save and open windows of *Move
  addons*) is the desktop's own (`xdg-desktop-portal`, or
  `zenity`), reached over the session bus. When it gives nothing back,
  Tocsin asks the bus whether a file chooser exists at all and looks for
  `zenity` in the `PATH` folders (presence only, nothing is read or run), to
  say why no window opened. Nothing leaves the machine for this.
- `cargo deny` (advisories, licenses, bans) runs in CI on every push;
  dependencies are pinned by `Cargo.lock` and bumped by Dependabot.
- Releases are built only by the GitHub release workflow, never on a
  developer's machine. Each release archive (the Windows zip, the Linux
  tarball) and the program inside it carry a GitHub
  build provenance attestation that ties them to the commit and workflow run
  that produced them; `gh attestation verify <file> --repo giacomomicoli/tocsin`
  checks it.

Found something? See [SECURITY.md](../SECURITY.md).

## Building from source

Tocsin can be had three ways: the Windows zip and the Linux tarball on the
release page, both built by the release workflow, or built from this source
on your own machine. The build is the same on both systems.

What it needs:

- a stable Rust toolchain (https://rustup.rs), 1.80 or newer;
- a C compiler, for the TLS library: on Windows the C++ build tools that
  `rustup` asks for (Visual Studio Build Tools), on Linux `gcc` or `clang`.

On Linux nothing else is needed to build: no `-dev` package is linked, the
binary depends on glibc alone.

```sh
cargo build --release -p tocsin                                # the app, optimized
cargo run --release -p tocsin                                  # build and start it
cargo run -p tocsin-core --example check -- <path to AddOns>   # headless check
cargo test --workspace
```

The program is `target\release\tocsin.exe` on Windows and
`target/release/tocsin` on Linux: one file, which can be copied anywhere.

To run, the Linux build looks up at start-up what a desktop already has:
Vulkan (or OpenGL) drivers, Wayland or X11 with `libxkbcommon`, `libdbus`
and `xdg-desktop-portal` (folder dialog; `zenity` is the fallback) and a
Secret Service provider such as GNOME Keyring or KWallet (API keys).

The released Linux binary is built on Ubuntu 22.04 so that it starts on
glibc 2.35 and newer; one you build yourself needs the glibc of your own
machine or newer. Its window uses the application id `tocsin`, which
`crates/tocsin/assets/linux/tocsin.desktop` matches: installed under
`~/.local/share/applications`, it gives the window its name and icon on
Wayland (see *On Linux* in the README).

Release builds use LTO and strip symbols; on Windows the console is hidden.
[fixtures/README.md](../fixtures/README.md) explains how to try Tocsin on a
fake AddOns folder.

Before opening a pull request, run `cargo fmt --all`,
`cargo clippy --workspace --all-targets -- -D warnings` and
`cargo test --workspace`; CI runs the same checks plus `cargo deny`.

### What the release workflow adds

`.github/workflows/release.yml` runs on a version tag (`v*`) and does the
same `cargo build --release -p tocsin` on a Windows and on a Linux runner.
Around it:

- `cargo about` writes `THIRD-PARTY-LICENSES.html`, the licences of every
  library in the program;
- the Windows job packs `tocsin.exe` and the licence texts into
  `tocsin-<tag>-windows-x64.zip`; the Linux job packs `tocsin`, the licence
  texts, `tocsin.desktop` and the icon into `tocsin-<tag>-linux-x64.tar.gz`,
  after checking that the binary links nothing beyond glibc and asks for no
  glibc newer than 2.35;
- each job attests its archive and the program inside it;
- a last job writes one `SHA256SUMS.txt` for both archives and publishes the
  release. If either build fails, nothing is published.
