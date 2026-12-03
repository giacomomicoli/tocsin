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

### What's new in 0.4.4

A fix for an install that could take away another addon.

- **Installing an addon no longer removes another one that ships the same
  folder.** When two addons both include a library folder (SkillUp Forever
  and Shortest Path Forever both shipped `ForeverCore`), installing one could
  be taken for an update of the other: the other addon was moved to the
  backup, and a later update deleted that backup. Tocsin now goes by each
  addon's own folder, a shared folder simply goes with the addon installed
  last, and nothing outside the addon being installed is touched. An addon
  lost this way is not brought back: install it again from *Get addons*.
  ([#56](https://github.com/giacomomicoli/tocsin/issues/56))

Also in the 0.4 line: 0.4.3 fixed addons placed in the wrong family or not
seen at all (a GitHub link taken from another project's readme, QuestieDB's
15 MB `.toc`, a shared library pulled into an addon's family). See the
[0.4.3 notes](https://github.com/giacomomicoli/tocsin/releases/tag/v0.4.3).

New in 0.4.0, for those coming from 0.3: Tocsin runs on Linux, with a
`.tar.gz` next to the Windows zip. See the
[0.4.0 notes](https://github.com/giacomomicoli/tocsin/releases/tag/v0.4.0).
