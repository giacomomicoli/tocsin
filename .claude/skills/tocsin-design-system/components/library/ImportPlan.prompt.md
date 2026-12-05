ImportPlan: Settings' **Move addons** section. It exports the addon list of the installation shown, and imports one: the plan of what would happen comes first, then the installs. It is a gilded frame like the other Settings sections, built only from existing pieces: `section_title`, `description`, `widgets::ghost` / `widgets::primary`, rows in `theme::row`, `widgets::badge`. Nothing in it has a style of its own.

In the app (`crates/tocsin/src/app/moving.rs`):

- **Idle.** Title "Move addons", the muted description, then bottom-right a ghost **Export Retail list…** (the installation's label) and a primary **Import list…**, `space::BTN_MD`, `space::ROW_GAP` apart. Both wait while something runs. Export needs a scanned library.
- **Plan.** Once a list is read, it takes the buttons' place, for the installation it was read for only:
  - a muted 12px summary line, ` · ` between facts: "tocsin-addons-retail.toml · 12 to install · 2 to install by hand · 5 already installed · 1 left out";
  - when the list was made on another game, one line in the update tone: "This list was made on Classic Era, this installation is Retail: …";
  - one row per entry, `theme::row`, padding `space::ROW_CHILD_PAD`, cells `space::SECTION_GAP` apart: the name (13px, medium) over the mono folders of the family (12px, muted, cut at the edge), an optional third line (the reason it failed in the error tone, the members that did not come in the update tone, what to do in the manual tone); then the provider (12px muted) for an install, a ghost **Open** for a page to install by hand, and the badge in the 150px column (`space::BADGE_COL_W`), right-aligned;
  - rows of entries the file had but could not use: the folder (or "An entry without a folder"), the reason, badge **Left out** in the error tone;
  - bottom-right: ghost **Cancel** and primary **Install N addons** ("Installing…" while it runs). Once done: ghost **Close** only.
- While the installs run, the footer says "Importing addons · 3 of 12…" with the loader, like a check.

Badges (labels from the core, tones in the view):

| Label | When | Tone |
|---|---|---|
| To install | `Step::Install` | `Tone::Update` |
| Install by hand | `Step::ByHand` (a manual source, or none) | `Tone::Manual` |
| Needs a key | `Step::NeedsKey` (CurseForge only, no key) | `Tone::Manual` |
| Already installed | `Step::Present`, `Outcome::CameWithAnother` | `Tone::Muted` |
| Installing… | an install row while the import runs | `Tone::Muted` |
| Installed | `Outcome::Installed` | `Tone::Ok` |
| Failed | `Outcome::Failed` | `Tone::Error` |
| Left out | `export::Rejected` | `Tone::Error` |

Rules:

- Nothing is downloaded before the user presses Install: the plan is the confirmation, so the import asks nothing else. A zip that would replace folders the user already had is not installed; its row says so and points to Get addons, where the question is asked.
- Copy follows the content rules: plain, sentence case, no URLs in messages, no lore-speak. The section never mentions profiles as moved: they are not.
- No new token beyond `space::SECTION_GAP` (the parts of a Settings section, the cells of its rows) and `space::LINE_GAP` (a row's name ↔ the lines under it).

```jsx
<Frame title="Move addons">
  <Muted>Export the list of addons of this installation, then import it on another PC: …</Muted>
  <Muted>tocsin-addons-retail.toml · 1 to install · 1 to install by hand</Muted>
  <PlanRow name="Routine" folders="Routine · RoutineData" provider="GitHub" status="update" statusLabel="To install" />
  <PlanRow name="Zygor Guides" folders="ZygorGuidesViewer" action={<Button size="sm">Open</Button>} status="manual" statusLabel="Install by hand" />
  <Actions><Button>Cancel</Button><Button variant="primary">Install 1 addon</Button></Actions>
</Frame>
```
