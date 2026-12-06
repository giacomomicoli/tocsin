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

### What's new in 0.5.1

A fix for the copy installed from the Microsoft Store.

- **The Store's copy no longer offers to check for a new Tocsin.** The Store
  keeps that copy up to date, so the *Check for Tocsin updates* button added
  in 0.5.0 pointed at the wrong download there. *Settings → Tocsin* now shows
  the version and says the Store updates it. The zip and the Linux build
  keep the button. ([#65](https://github.com/giacomomicoli/tocsin/pull/65))

### New in 0.5.0

Four things you asked for: moving your addons to another PC, sorting and
filtering search results, folding addon families, and checking for a new
Tocsin from the app.

- **Move your addons to another PC.** *Settings → Move addons* exports the
  list of a game's addons: where each comes from, the version you had and
  what you told Tocsin about it. On the other PC, *Import list…* shows what
  it would do before anything downloads, then installs each addon fresh from
  its own site. Addons with no download for apps (Zygor and the like) are
  listed for you to install by hand. Settings and profiles (`WTF`) are not
  moved: copy that folder yourself, with the game closed.
  ([#36](https://github.com/giacomomicoli/tocsin/issues/36))
- **Sort and filter search results.** In *Get addons*, sort what the search
  found by downloads or by GitHub stars, and keep only the sites you want.
  It works with *Confirmed for* / *Everything found*, and it orders the
  results that came back, not a site's whole catalog.
  ([#46](https://github.com/giacomomicoli/tocsin/issues/46))
- **Fold an addon family.** In the Library, ▾ next to an addon with modules
  (DBM, BigWigs, Routine) hides them. A folded family still says when one of
  its modules has an update or a missing dependency.
  ([#48](https://github.com/giacomomicoli/tocsin/issues/48))
- **Check for a new Tocsin.** *Settings → Tocsin* has a *Check for Tocsin
  updates* button: it asks GitHub for the newest release, only when you
  press it, and opens its page if it is newer. Tocsin still never updates
  itself. ([#10](https://github.com/giacomomicoli/tocsin/issues/10))

Also in the 0.4 line: 0.4.4 stopped an install from taking away another
addon that ships the same folder, and 0.4.3 fixed addons placed in the wrong
family or not seen at all. See the
[0.4.4](https://github.com/giacomomicoli/tocsin/releases/tag/v0.4.4) and
[0.4.3](https://github.com/giacomomicoli/tocsin/releases/tag/v0.4.3) notes.

New in 0.4.0, for those coming from 0.3: Tocsin runs on Linux, with a
`.tar.gz` next to the Windows zip. See the
[0.4.0 notes](https://github.com/giacomomicoli/tocsin/releases/tag/v0.4.0).
