Tocsin tells you when your World of Warcraft addons have a newer version out,
and updates them for you when it can, by asking the site each one came from:
CurseForge, WoWInterface, GitHub or Tukui. One small program for Windows and
Linux, no account, no telemetry, nothing running in the background.

**Download** the file for your system below. To check that it is the one
published here, see
[Checking the download](https://github.com/giacomomicoli/tocsin#checking-the-download-optional).

- **Windows**: the `.zip`. Unzip it anywhere and run `tocsin.exe`.
- **Linux** (x86-64, glibc 2.35 or newer: Ubuntu 22.04, Debian 12, Fedora 36
  and later): the `.tar.gz`. Unpack it anywhere and run `./tocsin`. See
  [Getting started on Linux](https://github.com/giacomomicoli/tocsin#on-linux)
  for the game folder inside a Wine prefix and the menu entry.

This release is not signed. On Windows, a "Windows protected your PC" window
may show the first time (click *More info*, then *Run anyway*), and PCs with
Smart App Control turned on won't run it. On Linux nothing warns you, and
nothing vouches for the file either: the checksum and the build attestation
are how you check it. See
[Why the releases aren't signed](https://github.com/giacomomicoli/tocsin#why-the-releases-arent-signed).

Prefer not to run a downloaded program? The same build takes three commands
from the source, on either system: see
[Building it yourself](https://github.com/giacomomicoli/tocsin#building-it-yourself).

### What's new in 0.4.3

Fixes for addons that Tocsin placed in the wrong family or didn't see at all.

- **An addon is no longer taken for one its readme mentions.** When an
  addon's `.toc` doesn't say where it is published, Tocsin looks for a
  GitHub link in its changelog or readme. It used to take the first one,
  even a link to another project the readme only cites: the addon was then
  checked against that project's releases, offered as an update to the
  other project's version, and listed in its family. Now the link counts
  only when the repository is named after the addon.
  ([#53](https://github.com/giacomomicoli/tocsin/pull/53))
- **QuestieDB is seen again.** Its "baked" build ships a `.toc` of 15 MB,
  far past the size Tocsin reads, so it looked uninstalled, the addons
  that need it showed it as missing, and *Install* fetched it from the
  wrong place and stopped. Tocsin now reads the beginning of such a file,
  where the addon describes itself, still within the same limit.
  ([#53](https://github.com/giacomomicoli/tocsin/pull/53))
- **A shared library stays its own addon.** An addon that requires a
  library by another author (QuestieDB, used by Questie and by others) no
  longer takes it into its family, where removing or disabling the addon
  would have removed or disabled the library too. Plugins named after the
  addon they extend (`HandyNotes_…`) are still grouped with it.
  ([#53](https://github.com/giacomomicoli/tocsin/pull/53))

New in 0.4.0, for those coming from 0.3: Tocsin runs on Linux, with a
`.tar.gz` next to the Windows zip. See the
[0.4.0 notes](https://github.com/giacomomicoli/tocsin/releases/tag/v0.4.0).
