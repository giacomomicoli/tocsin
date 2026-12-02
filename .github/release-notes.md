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

### What's new in 0.4.2

A maintenance release: nothing changes in what you see or do.

- **A security update in a library Tocsin uses.** The URL library had a
  flaw: a crafted, deeply nested `blob:` address could overflow the stack
  when its origin was asked for. Tocsin never handles such addresses, but
  the fixed version (url 2.5.9) is in now.
  ([#50](https://github.com/giacomomicoli/tocsin/pull/50))
- **Getting ready for the Microsoft Store.** Each release now also builds a
  package for the Store, where Microsoft signs it: once it is published
  there, Windows will install Tocsin without the warning above, Smart App
  Control included. Until then, the zip below is the way to get it.
  ([#50](https://github.com/giacomomicoli/tocsin/pull/50))

New in 0.4.0, for those coming from 0.3: Tocsin runs on Linux, with a
`.tar.gz` next to the Windows zip. See the
[0.4.0 notes](https://github.com/giacomomicoli/tocsin/releases/tag/v0.4.0).
