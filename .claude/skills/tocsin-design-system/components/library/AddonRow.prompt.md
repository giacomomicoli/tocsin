The library's addon row — use for every line in the installed list, including family members, missing dependencies and removed families.

```jsx
<AddonRow name="Routine" meta="MidnightRoutine · GitHub" installed="v12.0.376" latest="v12.0.381"
  status="update" statusLabel="Update available"
  actions={<><Button>Open</Button><Button variant="primary">Update</Button><Button>Disable</Button><Button variant="danger">Remove</Button></>} />
<AddonRow child name="Routine Data" meta="RoutineData · GitHub" installed="dv12.0.13" latest="dv12.0.13" status="ok" statusLabel="Up to date" />
<AddonRow kind="missing" name="LibDataBroker-1.1" meta="required by HandyNotes · not installed" actions={<Button variant="primary">Install</Button>} />
```

Columns: name (fill) · versions 120px right-aligned mono, cut with `…` to fit and whole in a HoverTip (`widgets::mono_fitted`) · badge 150px right-aligned · actions. Children get no Disable/Remove (they follow the head).

```jsx
<AddonRow kind="wrapped" name="Details-Details.20261104.15400.172-1-gcec582c"
  meta="8 addons one level too deep · the game does not load them"
  notes={[{ text: "Details, Details_Compare2, Details_DataStorage, …", tone: "muted" }]}
  actions={<Button variant="primary">Move up</Button>} />
```

A **wrapped** row is a folder in AddOns that holds addon folders one level too deep (a zip unpacked with Windows' "Extract all"): the missing row's look (transparent, red-tinted border, dimmed 32px icon slot) at head level, no versions column, the meta line in the error tone, the inner folders in a muted line, badge **Not loaded** (`Tone::Error`), one primary **Move up**. Wrapped rows come first in the list, under every filter but Updates. When the move would replace folders already there, Move up raises the ConfirmBanner ("Replace N folders?") instead of acting.

A disabled head adds a danger **Delete** after Remove (Open · Enable · Remove · Delete); a removed row shows ghost **Restore** then danger **Delete**. Delete never acts at once: it raises the ConfirmBanner (`feedback/Notice`) above the list.

**Disclosure.** A head with members starts with a "▾" (`widgets::disclosure(true)`, style `theme::disclosure`): a 20px square (`space::DISCLOSURE_W`, `--w-disclosure`), the glyph at 12px in `--text-2`, gold on the ghost wash under the cursor. Pressing it hides the members and the missing rows under the head and turns it into "▸". A head with no members keeps the place empty (`widgets::disclosure_slot`) so every name starts at the same x, and so does a wrapped row; members, missing rows and removed rows have none.

```jsx
<AddonRow fold="shut" name="Deadly Boss Mods" meta="DBM-Core · CurseForge" installed="12.0.28" latest="12.0.30"
  status="ok" statusLabel="Up to date"
  notes={[{ text: "3 modules hidden · 1 update available · 1 missing dependency", tone: "error" }]}
  actions={<Button>Open</Button>} />
```

A shut head adds one line under its name that says what it hides (`family::Hidden::describe`): "N modules hidden", then the updates of their own (not the head's zip), the members that need attention and the missing dependencies, each only when there is one. Tone: error when a dependency is missing, update when anything else asks for the user, muted otherwise. While a search is typed or a filter other than All is on, the members that match show anyway and the "▾" rests faded (disabled). Open is the default; the choice lasts the session.
