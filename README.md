# Tocsin

Tocsin tells you when your World of Warcraft addons have a newer version out,
and updates them for you when it can. It reads the addons you already have
and asks the site each one came from: CurseForge, WoWInterface, GitHub or
Tukui.

It's one small program, for Windows and for Linux. No account, no login,
nothing left running in the background. You open it, it looks at your AddOns folder, and it tells you
what's out of date.

> *tocsin*: an alarm bell. Also, it reads `.toc` files. Sorry.

![Tocsin's library: installed addons with their versions, update badges and actions](docs/screenshot.png)

## Why I made it

Two reasons, both selfish.

I wanted to learn Rust on something I'd actually use, and an addon checker is
about the right size: it reads some text files and talks to a few websites.

And I was tired of the big addon clients. They want to be *the* way you
install addons: a store, a login, a built-in browser, ads, an icon in the
tray that outlives the game. All I wanted was a window that looks at my
AddOns folder and says what's out of date.

So that's what Tocsin does. It reads what's already on disk and, when an
addon says where it's published, asks that site for the latest version. When
it can't tell, it says so and gives you the link, rather than pretending.

## How it works

Every addon comes with a small text file the game reads at login (the `.toc`).
Most of them also say where the addon is published: a CurseForge project, a
WoWInterface page, a GitHub link. Tocsin reads that, asks the site for the
latest version, and compares it with the one you have.

Most GitHub releases are built with the BigWigs packager, which publishes a
small file saying which games each zip is for. Tocsin reads it before
downloading anything: you get the zip made for your game, and the list says
when it is for an older or newer build than yours.

If the addon doesn't say, Tocsin looks for a link in its changelog or readme
to a repository named after the addon (a readme that cites other projects
doesn't make the addon theirs); what the `.toc` declares always comes first. A link that leads nowhere any
more (a repository made private) is skipped for the next place the addon
names. If there's simply no one to ask (addons sold on the author's own site, like
Zygor), it tells you to check by hand and gives you the link.

A zip a guildmate sent you is tracked only if the addon inside names a site
Tocsin knows. If it doesn't, you can point Tocsin at one yourself (see
*Overriding the guess* in [docs/technical.md](docs/technical.md)).

Addons that come in several folders, like *Deadly Boss Mods* and its modules,
are shown together as one entry so the list stays short. A module that
doesn't say its own version (the plugins of *Details!*) shows the version
and the status of the addon it ships with. The arrow before such an entry
folds its modules away; a folded entry still says, under its name, if one
of them has an update, needs attention or is missing a dependency. A search
or the *Updates* / *Needs attention* filters show the matching modules
anyway.

Tocsin only ever touches your addon folders. Your settings, keybinds and
profiles (the `WTF` folder) are never modified.

## Getting started

There are three ways to get Tocsin. The first two give you the same program,
already built by GitHub from the code in this repository; pick the one for
your system.

| Your system | What to get | How |
|---|---|---|
| Windows 10 or 11, 64-bit | `tocsin-<version>-windows-x64.zip` from the [latest release](../../releases/latest) | [On Windows](#on-windows) |
| Linux, 64-bit Intel/AMD, glibc 2.35 or newer | `tocsin-<version>-linux-x64.tar.gz` from the [latest release](../../releases/latest) | [On Linux](#on-linux) |
| Either of them, if you'd rather not run a downloaded program | The source code | [Building it yourself](#building-it-yourself) |

Whichever you choose, there's nothing to install: the program is a single
file, and deleting its folder removes it.

### On Windows

1. Download the `.zip` from the [latest release](../../releases/latest) and
   unzip it wherever you like. `tocsin.exe` *is* the app. The only things
   left behind when you delete it are a small settings file under
   `%APPDATA%\tocsin`, a cache under `%LOCALAPPDATA%\tocsin`, your API keys
   in Credential Manager, and the `.tocsin-*` folders inside `AddOns`.
2. Run `tocsin.exe`. If Windows shows a blue "Windows protected your PC" window, click
   *More info*, then *Run anyway*. That's Windows being careful with a
   program from a small project that isn't signed (see
   [Why the releases aren't signed](#why-the-releases-arent-signed)).
   If your PC has **Smart App Control** turned on, Windows refuses to start
   it and offers no *Run anyway*. There's no way around that for an unsigned
   program, and switching Smart App Control off is a system-wide choice I
   wouldn't make just for Tocsin.
3. Pick your game folder: see [The first time](#the-first-time).

### On Linux

World of Warcraft runs on Linux through Wine (Battle.net in Lutris, Bottles
or Steam), and Tocsin manages its addons the same way it does on Windows.

1. Download the `.tar.gz` from the [latest release](../../releases/latest)
   and unpack it wherever you like:

   ```sh
   tar -xzf tocsin-*-linux-x64.tar.gz
   ```

   `tocsin` *is* the app. What's left behind when you delete it is a small
   settings file under `~/.config/tocsin`, a cache under `~/.cache/tocsin`,
   your API keys in the desktop's keyring, and the `.tocsin-*` folders
   inside `AddOns`.
2. Run `./tocsin` from that folder. Nothing warns you about an unsigned
   program here; to make sure the file is the published one, see
   [Checking the download](#checking-the-download-optional).
3. Pick your game folder: see [The first time](#the-first-time).

**To have Tocsin in the application menu**, with its name and icon in the
taskbar (on Wayland the desktop takes both from this file, so without it the
window shows a generic icon), copy the program, the menu entry and the icon
to their places in your home folder. Tocsin doesn't do it for you: it never
writes outside its own folders and `AddOns`.

```sh
install -Dm755 tocsin ~/.local/bin/tocsin
install -Dm644 tocsin.desktop ~/.local/share/applications/tocsin.desktop
install -Dm644 tocsin.png ~/.local/share/icons/hicolor/256x256/apps/tocsin.png
```

The menu entry starts `tocsin` by name, so `~/.local/bin` must be on your
`PATH` (it is on most distributions). If you keep the program elsewhere, put
its full path on the `Exec=` line of `tocsin.desktop`.

**What your system needs.** The program is built for 64-bit Intel/AMD
(x86-64) and needs glibc 2.35 or newer: Ubuntu 22.04, Debian 12, Fedora 36
and anything more recent. Everything else is looked up when it starts, and a
normal desktop (GNOME, KDE Plasma and the like, on Wayland or X11) already
has all of it:

- graphics drivers with Vulkan (or OpenGL);
- `xdg-desktop-portal` with the backend of your desktop, for the window that
  picks the game folder (`zenity` works too). On a bare window manager you
  may have to install it; Tocsin says so if no such window can open;
- a keyring that speaks the Secret Service protocol (GNOME Keyring, KWallet,
  KeePassXC) to keep your API keys. Without one, Settings tells you the key
  can't be kept, and you can give it through the environment instead (see
  [Where keys are kept](#where-keys-are-kept)).

On an older distribution, or another kind of processor, build it yourself:
that works wherever Rust does.

### Building it yourself

The downloads above are this, done for you by GitHub. Doing it on your own
machine takes [Rust](https://rustup.rs) (on Windows, `rustup` also asks for
Microsoft's C++ build tools; on Linux, a C compiler such as `gcc`), a few
minutes, and three commands, the same on Windows and Linux:

```sh
git clone https://github.com/giacomomicoli/tocsin
cd tocsin
cargo build --release -p tocsin
```

The program is then `target/release/tocsin.exe` on Windows and
`target/release/tocsin` on Linux. Copy it wherever you like and carry on as
above; on Linux, the menu entry and the icon are in the source too
(`crates/tocsin/assets/linux/tocsin.desktop`,
`crates/tocsin/assets/logo/tocsin-emblem-256.png`). More on building, and on
what the build needs, is in [docs/technical.md](docs/technical.md).

### The first time

Tocsin asks for your game folder. Pick your World of Warcraft folder, or
`_retail_` (or `_classic_era_`, `_classic_`, `_anniversary_`, `_ptr_`, …)
inside it. The `Interface` or `AddOns` folder works too, as long as it sits
inside the game: an `AddOns` folder anywhere else (another game's, a backup
copy) is refused. If the game has never had addons, start it once (it
creates `Interface\AddOns`), or create that folder yourself.

On Linux the game is inside the Wine prefix it was installed in, for
instance `~/Games/battlenet/drive_c/Program Files (x86)/World of Warcraft`
with Lutris, or `~/.wine/drive_c/…` with plain Wine. Folders whose name
starts with a dot, like `~/.wine`, are hidden in the file window: **Ctrl+H**
shows them.

From then on you'll see every addon you have, the version you're on, and,
for the ones Tocsin can ask about, the newest one available.

### Checking the download (optional)

Every release is built by GitHub straight from the code in this repository,
never on someone's PC. If you want to be sure the file you have is the one
that was published, on Windows open PowerShell in the folder where you saved
it and run:

```powershell
Get-FileHash tocsin-*-windows-x64.zip
```

The long code it prints must match the one in `SHA256SUMS.txt` on the same
release page (PowerShell prints it in capitals, the file in lower case; only
the letters and digits matter). If it doesn't match, don't run it, and open
an issue.

If you use the [GitHub CLI](https://cli.github.com/), you can go one step
further and check that the file was built from this repository:

```powershell
gh attestation verify tocsin-v0.5.0-windows-x64.zip --repo giacomomicoli/tocsin
```

On Linux, download `SHA256SUMS.txt` from the same release page next to the
`.tar.gz` and run this in that folder. It must answer `OK`:

```sh
sha256sum -c SHA256SUMS.txt --ignore-missing
```

And with the GitHub CLI, to check that it was built from this repository
(put the version you downloaded in the name):

```sh
gh attestation verify tocsin-<version>-linux-x64.tar.gz --repo giacomomicoli/tocsin
```

## Using it

### Reading the list

Each addon gets a badge:

| Badge | What it means |
|---|---|
| **Update available** | There's a newer version. |
| **Up to date** | You have the latest. |
| **Ahead of source** | You have something newer than the site shows (a test version, or the site is behind). |
| **Version unknown** | The site answered, but the addon doesn't say which version you have, so Tocsin can't compare. |
| **Check manually** | Tocsin can't ask anyone about this one. The link to check is shown under the name. |
| **No source** | Nothing in the addon says where it comes from. You can tell Tocsin (see *Something isn't right?*). |
| **Ignored** | You asked Tocsin to skip it. |
| **Missing** | Another addon needs this one, and you don't have it. *Install* fetches it. |
| **Error** | The site didn't answer, or it needs a CurseForge key (see below). |

A red note under a name means something looks wrong on disk, for example a
folder with the wrong name (it happens when you unzip a GitHub download as
it is).

A row marked **Not loaded** is a folder that holds addons one level too
deep: Windows' *Extract all* unpacks `Details-Details.2026….zip` into a
folder of that name, and copied into `AddOns` like that, the game sees
none of the addons inside. **Move up** puts them where the game looks. If
some of them are already installed, Tocsin asks first and keeps the old
copies, so *Rollback* brings them back. Installing a zip made that way
works as usual: Tocsin takes the addon folders out of the extra one. A grey "built for 12.1.0, game is 12.1.5" is the same *out of date*
warning the game shows, and is usually harmless.

### Updating, and going back

Press **Update** and Tocsin downloads the new version, checks it, and puts it
in place. The version you had is kept aside: if the new one breaks something,
**Rollback** puts the old one back (and you can change your mind again
afterwards).

You can update while the game is open. Type `/reload` in game and the new
version is loaded.

When a site doesn't offer a direct download, *Open* takes you to the page
instead.

Large addons, such as the voice-over packs (300–500 MB of recorded
dialogue), install like any other when the site says how big the file is,
as CurseForge does. Installing one from search asks first ("Download
453 MB?"); the bar at the bottom shows how far the download has come, and a
dropped connection picks up where it stopped. Tocsin checks there is room on
the disk first: count about twice the size while it installs.

### Turning addons off, or removing them

**Disable** moves an addon out of the game's way without deleting it;
**Enable** brings it back. It applies to the whole game folder, not to a
single character, and the addon disappears from the in-game list instead of
showing unticked.

**Remove** takes an addon away, but keeps a copy: it stays at the bottom of
the list with a **Restore** button until you change that addon again. Its
saved settings stay where they are, so reinstalling it later picks them back
up.

**Delete** gets rid of an addon for good. It is offered on a disabled addon
and on a removed one, and asks first: the files and the kept copy are
deleted and cannot be restored. Its saved settings stay, as with Remove.

### Getting new addons

**Get addons** searches CurseForge, WoWInterface, GitHub and Tukui at the same
time. An addon available on several sites shows up once, with one line per
site, so you can choose where to get it from. Each line shows how popular it
is and the year it was last updated, which is handy to spot an old copy
someone forgot on one of them.

Results are for the game you have selected: addons a site offers only for
other versions of WoW are left out. Each site line also says what that site
knows about your game:

- the game's name (*Retail*, *Classic Era*, *Classic*, *Forever*): the site
  lists a file for your game at its current build. When Tocsin does not
  know your game's build, it means the site lists a file for your game;
- *Out of date*: the site's file is for an older build of your game, which
  the game shows as out of date but still loads;
- *Newer build*: the file is for a newer build than the one you have;
- *Unverified*: the site doesn't say which game the file is for. GitHub
  never does in search (a release built with the packager says so once
  Tocsin looks at it), and many WoWInterface files don't either.

Click the **?** next to it for the details. Tocsin checks the downloaded zip
on **Install** anyway, and refuses one with nothing for your game.

Tocsin remembers where you installed an addon from and keeps checking there.
Addons you already have are marked *Installed*. Search runs when you press
Enter.

Above the results, chips sort and narrow them. *Most downloaded* and *Most
stars* (GitHub's) reorder the results the search found, up to twenty per
site, not a site's whole catalog; an addon on several sites counts its
highest download figure, as sites count differently. *Sites* keeps the
addons offered by any of the sites you pick: *GitHub* plus *WoWInterface*
shows everything on either, and puts those sites' lines first in each
result. They add to *Confirmed for* your game and *Everything found*, stay
as they are while you read an addon's page, and start over with each new
search.

> [!NOTE]
> Some sites can't be installed from in Tocsin, and those lines say
> *Site only* instead of showing **Install**. Click the **?** next to it to
> see why. On CurseForge, some authors only allow downloads from the
> CurseForge website, and search shows this up front. A GitHub project may
> have no releases to download, and Tocsin only finds that out the first time
> you try. Either way, use *Open* and install it by hand, or pick another
> site if one is listed.

If an addon you're installing brings along folders you already have (shared
libraries like `Ace3`), Tocsin tells you which and asks before replacing
them.

### An addon's page

Click an addon's name, in the library or in the search results, to read
what its site says about it: the summary, the screenshots and the full
description (CurseForge's page, the GitHub README, the WoWInterface or Tukui
description). When several sites have a page for it, a button per site
switches between them. **Back** returns to the list where you left it, and
from a search result **Install** is right there.

Tocsin shows pictures only from the addon sites and from `i.imgur.com`,
where many CurseForge descriptions keep theirs. Any other picture is shown
as a link you can open in your browser. A CurseForge page needs the
CurseForge key. In the library, a short line under the name says what the
addon is, when its site gave one with the update check (CurseForge,
WoWInterface and Tukui; GitHub would need one more request per addon).

### More than one game

Every game folder you add (Retail, Classic, …) appears in the sidebar, with
the game's own icon read from its executable (Tocsin ships none); click
one to switch. To stop managing one, select it and click **Remove folder** at
the top of the library (or the **×** that appears when you hover it in the
sidebar, or *Remove* in *Settings → Game Folders*): Tocsin asks first, then
forgets the folder. Nothing on disk is touched, and you can add it again any
time. In *Settings → Theme* you can choose between a dark look
(*Void*, the default) and a light one (*Sunwell*).

### A new Tocsin

Tocsin does not update itself, and does not look for a new version on its
own. Press **Check for Tocsin updates** at the bottom of *Settings*: it asks
GitHub for the newest release and says whether it is newer than yours. If
it is, **Open** takes you to its release page, and downloading it is up to
you, as the first time. (Why not an automatic update: the releases are not
signed, see [Why the releases aren't signed](#why-the-releases-arent-signed).)

### Moving your addons to another PC

Copying `Interface\AddOns` by hand works, but Tocsin can do it cleanly:
every addon downloaded fresh from where it comes from, nothing copied.

1. On the old PC, select the game in the sidebar, then *Settings → Move
   addons → Export Retail list…* (the button names the game) and save the
   file somewhere you can carry it: a USB stick, a cloud folder, an email to
   yourself. It is a small text file listing each addon, where it comes
   from and the version you had, plus what you told Tocsin in its settings
   (a source you set, an addon you ignore). Nothing else: no keys, no paths.
2. On the new PC, install Tocsin, add the game folder, and add your
   CurseForge key if you had one (addons only CurseForge has need it).
3. *Settings → Move addons → Import list…* and pick the file. Tocsin shows
   what it would do before downloading anything: which addons it will
   install, which ones you have to install by hand (Zygor and other addons
   whose site has no download for apps, or addons with no known source,
   each with an *Open* button when there is a page), and which are already
   there. Press **Install** to go ahead, or **Cancel**.

Addons are installed in their latest version, not the one you had, and a
family (Routine and Routine Data, the BigWigs modules) comes along as one.
An addon whose zip would replace folders you already have is not installed
by the import: it says so, and you can install it from *Get addons*, which
asks first.

Your settings and profiles (the `WTF` folder) are not moved: copy `WTF` by
hand if you want them, with the game closed.

## CurseForge key (optional, but recommended)

GitHub, WoWInterface and Tukui answer anyone. CurseForge only answers people
who have a personal key. It's free and takes a couple of minutes:

1. Go to https://console.curseforge.com/ and sign in.
2. Open *API keys* and copy yours.
3. Paste it in Tocsin under **Settings → API keys**.

Without it, Tocsin still finds a good share of your addons through the other
sites. The ones it can't will say *API key needed*.

## GitHub token (optional)

GitHub answers anyone, up to a point: without a token it allows 60 questions
an hour from your connection, and 10 searches a minute. Each check asks once
per addon that comes from GitHub, so a dozen of them and a few checks an hour
are fine. You'll want a token if:

- many of your addons come from GitHub, or you press *Check updates* often;
- you're on a VPN or a shared network, where the 60 are shared with
  strangers;
- Tocsin says GitHub is answering *too many searches, try again in a minute*,
  or GitHub addons show an error after a few checks.

With a token the limit goes up to 5,000 an hour. The token only proves
you're you: Tocsin reads public pages with it and nothing else. To get one:

1. Go to https://github.com/settings/tokens (sign in, or make a free
   account).
2. Choose *Fine-grained tokens* → *Generate new token*.
3. Give it a name ("Tocsin" will do) and an expiration. Under *Repository
   access* leave *Public repositories*. Don't add any permissions; it needs
   none.
4. Press *Generate token* and copy it. GitHub shows it only once.
5. Paste it in Tocsin under **Settings → API keys**.

When it expires, GitHub stops accepting it. Tocsin notices, carries on
without it, and tells you on the *Get addons* page with a *Fix in Settings*
button.

## Where keys are kept

Keys are kept in Windows' own Credential Manager, or on Linux in your
desktop's keyring (GNOME Keyring, KWallet or another Secret Service
provider). They are never written to a file by Tocsin, and are only sent to
the site they belong to. If you prefer, set `TOCSIN_CURSEFORGE_KEY` /
`TOCSIN_GITHUB_TOKEN` in your environment instead; those win.

On a Linux system with no keyring running, saving a key in Settings fails
and says so. The environment variables are the way to go there, or install
and start a keyring and open Tocsin again.

## Privacy

- Tocsin has no account, no analytics, and no server of its own. It talks
  only to the addon sites listed above, to their picture servers for the
  addon icons and pages, and to `i.imgur.com` for pictures on addon pages.
- When you search, it sends what you typed to GitHub and CurseForge
  (WoWInterface and Tukui are searched in lists Tocsin downloads, so they
  never see your query). When it checks for updates, it asks each site about
  the addons that come from it. If you added a CurseForge key, it also asks
  CurseForge for the logos of your CurseForge addons, which tells CurseForge
  which ones you have. Opening an addon's page asks its site for that page
  and its pictures, so the site (and `i.imgur.com`, for pictures kept there)
  sees which addon you looked at. **Check for Tocsin updates** asks GitHub
  for Tocsin's own releases, which tells GitHub that you run Tocsin, and
  nothing about your addons. Nothing else about you or your computer is
  sent.
- It writes only in your `AddOns` folder (the addons, plus three hidden
  folders for downloads in progress, previous versions and disabled addons),
  in its own settings file (`%APPDATA%\tocsin`, or `~/.config/tocsin` on
  Linux) and cache (`%LOCALAPPDATA%\tocsin`, or `~/.cache/tocsin`), and in
  the addon list file you choose when you export one; your keys go to
  Windows' Credential Manager or to your Linux desktop's keyring. It never
  writes into `WTF`.
- It never installs anything without you pressing a button.

The details, for those who want them, are in
[docs/technical.md](docs/technical.md).

## Something isn't right?

- **An addon is matched to the wrong source, or never updates.** You can tell
  Tocsin where to look, or to skip it. See *Overriding the guess* in
  [docs/technical.md](docs/technical.md).
- **On Linux, *Add game folder* opens no window.** Your desktop has no file
  chooser: install `xdg-desktop-portal` with the backend for your desktop,
  or `zenity` (see [On Linux](#on-linux)).
- **On Linux, a key can't be saved.** No keyring is running. Start one, or
  give the key through the environment (see
  [Where keys are kept](#where-keys-are-kept)).
- **I want to undo everything.** Previous versions live in
  `AddOns\.tocsin-backup\<Addon>@<version>\`, disabled addons in
  `AddOns\.tocsin-disabled\`. Moving an addon's folder from there back into
  `AddOns` restores it by hand (Tocsin's own *Restore* button for it won't
  work after that, which is expected).
- **Found a bug?** Open an issue. For a security problem, see
  [SECURITY.md](SECURITY.md).

## What's next

- Signed Windows releases, if an affordable way to sign them comes along.
- A preview of what changed before you update.
- Linux packages (AppImage, Flatpak, AUR) and a macOS build.

## A word on how it was written

Tocsin is my first Rust project, and most of the code was written with a lot
of help from AI coding tools. I'm a developer, but my low-level background
stops at basic C, so I didn't write this the way a Rust veteran would.

What I did do is supervise it, with security, performance and plain good
practice as the bar: I reviewed the design and the security model
([docs/technical.md](docs/technical.md)), the tests, and what the app reads
and writes on disk. Both crates forbid `unsafe` code, and every change has
to pass formatting, `clippy`, the tests on Windows and Linux, and
`cargo deny` (known vulnerabilities, licences, banned dependencies) before
it's merged.

That's the honest picture. If you know Rust better than I do and something
looks wrong, odd or unidiomatic, I'd be glad to hear it: open an issue or a
pull request.

## For developers

Tocsin is written in Rust and builds the same way on Windows and Linux
(see [Building it yourself](#building-it-yourself)). The build in more
detail, how it decides where an addon comes from, and its security model are
in [docs/technical.md](docs/technical.md). Issues and pull requests are welcome.

## Why the releases aren't signed

Windows trusts a program more when it carries a code signing certificate.
Those certificates cost money every year, and the free program for open
source projects I applied to turned Tocsin down, so for now the releases
are unsigned. That's why Windows warns you the first time, and why Smart App
Control blocks it. Linux has no such check for a program you download
yourself, so nothing warns you there, and nothing vouches for the file
either.

What you get instead is a release you can check for yourself:

- Every release is built by GitHub from the public code in this repository,
  by the [release workflow](.github/workflows/release.yml), from a version
  tag. Nothing built on a personal computer is ever published.
- Each download comes with its SHA-256 checksum and a GitHub build attestation
  that ties it to the exact commit it was built from (see
  [Checking the download](#checking-the-download-optional)).
- If you'd rather not run a downloaded program at all, you can build Tocsin
  yourself from the source, on Windows or Linux (see
  [Building it yourself](#building-it-yourself)).

## License

MIT, see [LICENSE](LICENSE). The bundled fonts (Cinzel, Alegreya Sans,
JetBrains Mono, in `crates/tocsin/assets/fonts`) are under the SIL Open Font
License 1.1; their licence texts sit next to them. Each release archive
carries the MIT licence next to the program, and the font licences in its
`licenses` folder together with `THIRD-PARTY-LICENSES.html`, which lists
every open-source library inside Tocsin and its licence.

World of Warcraft is a trademark of Blizzard Entertainment. This project is
not affiliated with Blizzard, CurseForge, WoWInterface, Tukui or GitHub.
