# Microsoft Store package

Why: the zip on the release page is unsigned, so Windows warns about it and
Smart App Control refuses to start it (README, "Why the releases aren't
signed"). An MSIX published through the Store is signed by Microsoft, and
both checks accept it. No certificate to buy.

## What the repository does

- `crates/tocsin/assets/windows/msix/` holds the package manifest
  (`AppxManifest.xml`, with four placeholders) and the three logos it names,
  made from the 256 px picture in `assets/icon.ico`.
- The `msix` job of `.github/workflows/release.yml` runs after the Windows
  build, unpacks its zip (the same `tocsin.exe`, licence texts included),
  fills the manifest and packs `tocsin-vX.Y.Z-x64.msix` with the SDK's
  `makeappx`. It is uploaded as the workflow artifact `msix`, not to the
  release: unsigned, nobody could install it.
- The job is skipped while the repository variable `MSIX_PUBLISHER` is
  empty, so releases work as before until the Store account exists.
- The version comes from the tag: `v0.4.1` becomes `0.4.1.0` (the Store wants
  the last number at 0). A tag that is not `vX.Y.Z` fails the job.

## One-time setup

1. Open a developer account at Partner Center as an individual and pass the
   identity check.
2. Create the app and reserve the name *Tocsin*.
3. On *Product management → Product identity*, copy three values into the
   repository's *Settings → Secrets and variables → Actions → Variables*
   (they are public, not secrets):

   | Variable | Partner Center field |
   |---|---|
   | `MSIX_IDENTITY_NAME` | Package/Identity/Name |
   | `MSIX_PUBLISHER` | Package/Identity/Publisher (`CN=…`) |
   | `MSIX_PUBLISHER_DISPLAY_NAME` | Package/Properties/PublisherDisplayName |

4. Store listing: description, at least one screenshot, the age rating
   questionnaire, and a privacy policy URL (the README's "Privacy" section
   can serve as one).

## Each release

1. Push the tag as usual. When the workflow is done, download the `msix`
   artifact from the run's page.
2. In Partner Center, start a new submission, upload the `.msix` under
   *Packages*, submit. Certification usually takes from a few hours to three
   working days.

## Differences from the zip

- **Settings and cache.** Windows redirects a packaged app's writes under
  `%APPDATA%` and `%LOCALAPPDATA%` to the package's own folder
  (`%LOCALAPPDATA%\Packages\<package family name>\LocalCache`). Tocsin's code
  is the same; only where the files end up changes, and Windows deletes them
  when the app is uninstalled.
- **Updates.** The Store updates the app. Tocsin itself still never updates
  itself.
  Its *Settings → Tocsin* section says so instead of offering *Check for
  Tocsin updates*, which would point at the zip on GitHub
  (`desktop::installed_from_store`).
- **Unchanged.** The `AddOns` folder the user picks, the `.tocsin-*`
  folders, Credential Manager and the network surface are those of the zip:
  the package runs with `runFullTrust` and asks for no other capability.

## Not done yet

- The logos exist at one size each (no `scale-200` or `targetsize`
  variants, which would need a `resources.pri` from `makepri`). Windows
  scales them up on high-DPI screens; the icon of the exe itself is sharp.
- Uploading through the Store submission API instead of by hand.
