//! *Move addons*, in Settings: export the addon list of the installation
//! shown to a file, and import one: a preview of what would happen, then the
//! installs, each from the addon's own source (`tocsin_core::import`).
//! Nothing of `WTF` is read or written.

use std::collections::HashMap;
use std::path::PathBuf;

use iced::futures::stream::{self, StreamExt};
use iced::widget::{column, container, row, space, text};
use iced::{Alignment, Element, Fill, Length, Task};

use tocsin_core::export::{self, Parsed, Rejected};
use tocsin_core::import::{self, Destination, Item, Outcome, Plan, Report, Step, Tally};
use tocsin_core::{desktop, detect};

use super::settings::{description, section_title};
use super::widgets;
use super::{App, Message, KEYS_LOADING};
use crate::theme::{self, size, space as sp, Tone};

/// What the section holds between messages.
#[derive(Debug, Default)]
pub(super) struct Moving {
    /// The imported list on screen, until the user closes it.
    shown: Option<Box<Shown>>,
}

/// An imported list: its plan for one installation and, once it ran, how
/// each entry went.
#[derive(Debug)]
struct Shown {
    /// The `AddOns` folder it was planned for: another installation shown
    /// hides it, as its "already installed" answers would be wrong there.
    dir: PathBuf,
    /// The file's name, for the summary line.
    file: String,
    plan: Plan,
    /// Reports by head folder.
    results: HashMap<String, Report>,
    /// `Some((done, total))` while the installs run.
    running: Option<(usize, usize)>,
    /// The import ran: only Close is left.
    finished: bool,
}

/// Messages of the section, carried by [`Message::Move`].
#[derive(Debug, Clone)]
pub enum Msg {
    /// Ask where to save the list.
    Export,
    /// The save window answered (`None`: closed, or none could open).
    ExportTo(Option<PathBuf>),
    /// The list was written: (file, addons in it), or the error.
    Exported(Result<(PathBuf, usize), String>),
    /// Ask which list to import.
    Import,
    /// The open window answered.
    ImportFrom(Option<PathBuf>),
    /// The file was read: (file, list or error).
    Read(PathBuf, Result<Box<Parsed>, String>),
    /// Close the preview, or the results.
    Close,
    /// Install what the plan says.
    Start,
    /// One entry is done.
    Report(Box<Report>),
    /// Every entry is done.
    Done,
}

impl App {
    pub(super) fn update_move(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Export => {
                if self.busy || self.addons.is_empty() {
                    return Task::none();
                }
                let name = export::file_name(self.flavor);
                Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title("Save the addon list")
                            .set_file_name(name)
                            .add_filter("Tocsin addon list", &["toml"])
                            .save_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    |p| Message::Move(Msg::ExportTo(p)),
                )
            }
            Msg::ExportTo(None) | Msg::ImportFrom(None) => {
                Task::perform(desktop::file_dialog_problem(), Message::FolderDialogChecked)
            }
            Msg::ExportTo(Some(path)) => self.export_to(path),
            Msg::Exported(Ok((path, n))) => {
                let file = file_name(&path);
                self.notice = Some((false, format!("Saved the list of {n} addons to {file}.")));
                Task::none()
            }
            Msg::Exported(Err(e)) => {
                self.notice = Some((true, format!("Could not save the list: {e}")));
                Task::none()
            }
            Msg::Import => {
                if self.busy {
                    return Task::none();
                }
                Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title("Import an addon list")
                            .add_filter("Tocsin addon list", &["toml"])
                            .pick_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    |p| Message::Move(Msg::ImportFrom(p)),
                )
            }
            Msg::ImportFrom(Some(path)) => Task::perform(
                async move {
                    let read = path.clone();
                    let parsed = tokio::task::spawn_blocking(move || export::read(&read))
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|r| r.map(Box::new).map_err(|e| e.to_string()));
                    (path, parsed)
                },
                |(path, parsed)| Message::Move(Msg::Read(path, parsed)),
            ),
            Msg::Read(path, Ok(parsed)) => {
                self.show_plan(path, *parsed);
                Task::none()
            }
            Msg::Read(_, Err(e)) => {
                self.notice = Some((true, format!("Could not read the list: {e}")));
                Task::none()
            }
            Msg::Close => {
                if self.moving.shown.as_ref().is_some_and(|s| s.running.is_some()) {
                    return Task::none();
                }
                self.moving.shown = None;
                Task::none()
            }
            Msg::Start => self.start_import(),
            Msg::Report(report) => {
                if let Some(shown) = self.moving.shown.as_mut() {
                    if let Some((done, _)) = shown.running.as_mut() {
                        *done += 1;
                    }
                    shown.results.insert(report.folder.clone(), *report);
                }
                Task::none()
            }
            Msg::Done => self.import_done(),
        }
    }

    /// Build the list of the installation shown and write it to `path`,
    /// off the UI thread.
    fn export_to(&mut self, path: PathBuf) -> Task<Message> {
        if self.busy {
            return Task::none();
        }
        let list = export::build(&self.addons, &self.manifest, self.flavor);
        let n = list.addons.len();
        let folders = self.manifest.settings.game_folders.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    export::save(&list, &path, &folders)
                        .map(|()| (path, n))
                        .map_err(|e| e.to_string())
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            },
            |r| Message::Move(Msg::Exported(r)),
        )
    }

    /// Plan `parsed` against the installation shown and put it on screen.
    fn show_plan(&mut self, path: PathBuf, parsed: Parsed) {
        let (Some(dir), Some(creds)) = (self.active_dir().cloned(), self.creds.as_ref()) else {
            self.notice = Some((false, KEYS_LOADING.into()));
            return;
        };
        if self.busy {
            self.notice = Some((false, "Tocsin is busy; import the list again in a moment.".into()));
            return;
        }
        let plan = Plan::new(parsed, &self.addons, creds);
        self.notice = None;
        self.moving.shown = Some(Box::new(Shown {
            dir,
            file: file_name(&path),
            plan,
            results: HashMap::new(),
            running: None,
            finished: false,
        }));
    }

    /// Install what the plan on screen says: its overrides go into
    /// `tocsin.toml` first (one the user wrote here wins), then the jobs run.
    fn start_import(&mut self) -> Task<Message> {
        let Some(dir) = self.active_dir().cloned() else {
            return Task::none();
        };
        let Some(creds) = self.creds.clone() else {
            self.notice = Some((false, KEYS_LOADING.into()));
            return Task::none();
        };
        if self.busy {
            return Task::none();
        }
        let Some(shown) = self.moving.shown.as_mut().filter(|s| s.dir == dir && !s.finished) else {
            return Task::none();
        };
        let jobs = shown.plan.jobs();
        if jobs.is_empty() {
            return Task::none();
        }
        let overrides = shown.plan.new_overrides(&self.manifest);
        shown.running = Some((0, jobs.len()));
        if !overrides.is_empty() {
            self.manifest.overrides.extend(overrides);
            self.save_manifest();
        }
        self.busy = true;
        self.notice = None;
        let http = self.http.clone();
        let dest = Destination {
            addons_dir: dir,
            flavor: self.flavor,
            client_interface: self.client_interface,
        };
        // Spawned when this future first runs, inside the runtime: `update`
        // runs on the UI thread, outside of it.
        let run = async move { import::run(&http, &creds, dest, jobs).await };
        let reports = stream::once(run)
            .flat_map(|rx| stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|r| (r, rx)) }));
        Task::run(reports, |r| Message::Move(Msg::Report(Box::new(r))))
            .chain(Task::done(Message::Move(Msg::Done)))
    }

    /// Say how the import went and rescan: what it installed is checked.
    fn import_done(&mut self) -> Task<Message> {
        let Some(shown) = self.moving.shown.as_mut() else {
            self.busy = false;
            return Task::none();
        };
        shown.running = None;
        shown.finished = true;
        self.busy = false;
        let Tally {
            installed,
            failed,
            folders,
        } = Tally::of(shown.results.values());
        let mut parts = vec![format!("Imported {installed} addons")];
        if failed > 0 {
            parts.push(format!("{failed} failed"));
        }
        let by_hand = shown.plan.counts().by_hand;
        if by_hand > 0 {
            parts.push(format!("{by_hand} to install by hand"));
        }
        self.notice = Some((failed > 0, parts.join(" · ") + ". Rescanning…"));
        self.recheck = Some(folders);
        self.update(Message::Scan)
    }

    /// The footer's line while the installs run: "Importing addons · 3 of 12…".
    pub(super) fn import_activity(&self) -> Option<String> {
        let (done, total) = self.moving.shown.as_ref()?.running?;
        Some(format!("Importing addons · {done} of {total}…"))
    }

    // ------------------------------------------------------------------ view

    /// The section: what it does, Export and Import, and the imported list.
    pub(super) fn move_section(&self) -> Element<'_, Message> {
        let label = self.active_dir().map(|d| detect::label_of(d)).unwrap_or_default();
        let mut col = column![
            section_title("Move addons"),
            description(
                "Export the list of addons of this installation, then import it on another PC: Tocsin \
                 downloads each addon again from its own source. Settings and profiles (WTF) are not moved."
            ),
        ]
        .spacing(sp::SECTION_GAP);
        let shown = self
            .moving
            .shown
            .as_deref()
            .filter(|s| self.active_dir() == Some(&s.dir));
        match shown {
            Some(shown) => col = col.push(self.plan_view(shown)),
            None => {
                let idle = !self.busy && self.active_dir().is_some();
                col = col.push(
                    row![
                        space::horizontal(),
                        widgets::ghost(format!("Export {label} list…"), size::CONTROL, sp::BTN_MD)
                            .on_press_maybe(
                                (idle && !self.addons.is_empty()).then_some(Message::Move(Msg::Export))
                            ),
                        widgets::primary("Import list…", size::CONTROL, sp::BTN_MD)
                            .on_press_maybe(idle.then_some(Message::Move(Msg::Import))),
                    ]
                    .spacing(sp::ROW_GAP),
                );
            }
        }
        col.into()
    }

    /// The summary, a warning when the list is of another game, one row per
    /// entry, and the answers.
    fn plan_view<'a>(&'a self, shown: &'a Shown) -> Element<'a, Message> {
        let plan = &shown.plan;
        let c = plan.counts();
        let mut facts = vec![shown.file.clone(), format!("{} to install", c.install)];
        if c.by_hand > 0 {
            facts.push(format!("{} to install by hand", c.by_hand));
        }
        if c.present > 0 {
            facts.push(format!("{} already installed", c.present));
        }
        if c.rejected > 0 {
            facts.push(format!("{} left out", c.rejected));
        }
        let mut col = column![widgets::one_line(
            text(facts.join(" · ")).size(size::META).style(theme::muted)
        )]
        .spacing(sp::ROW_GAP);
        if let Some(game) = plan.other_game(self.flavor) {
            col = col.push(
                text(format!(
                    "This list was made on {}, this installation is {}: addons made for one game only \
                     will not install.",
                    game.label(),
                    self.flavor.label()
                ))
                .size(size::META)
                .style(theme::tone(Tone::Update)),
            );
        }
        for item in &plan.items {
            col = col.push(self.plan_row(shown, item));
        }
        for r in &plan.rejected {
            col = col.push(rejected_row(r));
        }
        col.push(self.plan_actions(shown)).into()
    }

    /// One entry: name, folders and what happens or happened to it.
    fn plan_row<'a>(&self, shown: &'a Shown, item: &'a Item) -> Element<'a, Message> {
        let entry = &item.entry;
        let report = shown.results.get(&entry.folder);
        let (label, tone) = match (report, &item.step) {
            (Some(r), _) => (r.outcome.label(), outcome_tone(&r.outcome)),
            (None, Step::Install(_)) if shown.running.is_some() => ("Installing…", Tone::Muted),
            (None, step) => (step.label(), step_tone(step)),
        };
        let mut folders = vec![entry.folder.as_str()];
        folders.extend(entry.members.iter().map(|m| m.folder.as_str()));
        let mut info = column![
            text(entry.name.as_str())
                .size(size::CONTROL)
                .font(theme::UI_MEDIUM),
            widgets::one_line(
                text(folders.join(" · "))
                    .size(size::META)
                    .font(theme::MONO)
                    .style(theme::muted)
            ),
        ]
        .spacing(sp::LINE_GAP);
        if let Some((body, tone)) = detail(item, report) {
            info = info.push(text(body).size(size::META).style(theme::tone(tone)));
        }
        let mut cells = row![container(info).width(Fill).clip(true)]
            .spacing(sp::SECTION_GAP)
            .align_y(Alignment::Center);
        if let Step::Install(source) = &item.step {
            cells = cells.push(text(source.provider()).size(size::META).style(theme::muted));
        }
        if let Step::ByHand(Some(url)) = &item.step {
            cells = cells
                .push(widgets::ghost("Open", size::META, sp::BTN_SM).on_press(Message::OpenUrl(url.clone())));
        }
        cells = cells.push(
            container(widgets::badge(label, tone))
                .width(Length::Fixed(sp::BADGE_COL_W))
                .align_x(Alignment::End),
        );
        container(cells)
            .padding(sp::ROW_CHILD_PAD)
            .style(theme::row)
            .into()
    }

    /// Close (or Cancel), and Install while there is something to install.
    fn plan_actions<'a>(&self, shown: &'a Shown) -> Element<'a, Message> {
        let running = shown.running.is_some();
        let close = if shown.finished { "Close" } else { "Cancel" };
        let mut actions = row![
            space::horizontal(),
            widgets::ghost(close, size::CONTROL, sp::BTN_MD)
                .on_press_maybe((!running).then_some(Message::Move(Msg::Close))),
        ]
        .spacing(sp::ROW_GAP);
        if !shown.finished {
            let n = shown.plan.counts().install;
            let label = if running {
                "Installing…".to_string()
            } else {
                format!("Install {n} {}", if n == 1 { "addon" } else { "addons" })
            };
            let ready = !running && !self.busy && n > 0;
            actions = actions.push(
                widgets::primary(label, size::CONTROL, sp::BTN_MD)
                    .on_press_maybe(ready.then_some(Message::Move(Msg::Start))),
            );
        }
        actions.into()
    }
}

/// The line under a row's folders, when there is something to say: why it
/// failed, which members did not come, or what the user has to do.
fn detail(item: &Item, report: Option<&Report>) -> Option<(String, Tone)> {
    if let Some(r) = report {
        if let Outcome::Failed(e) = &r.outcome {
            return Some((e.clone(), Tone::Error));
        }
        if !r.missing.is_empty() {
            let missing: Vec<String> = r.missing.iter().map(|(f, e)| format!("{f}: {e}")).collect();
            return Some((missing.join(" · "), Tone::Update));
        }
        return None;
    }
    match &item.step {
        Step::NeedsKey => Some((
            "Only on CurseForge: add a CurseForge key in API Keys to install it.".into(),
            Tone::Manual,
        )),
        Step::ByHand(None) => Some(("No known source: install it by hand.".into(), Tone::Manual)),
        _ => None,
    }
}

/// An entry of the file that could not be used, and why.
fn rejected_row(r: &Rejected) -> Element<'_, Message> {
    let name = r.folder.as_deref().unwrap_or("An entry without a folder");
    let info = column![
        text(name).size(size::CONTROL).font(theme::UI_MEDIUM),
        text(r.reason.as_str()).size(size::META).style(theme::muted),
    ]
    .spacing(sp::LINE_GAP);
    container(
        row![
            container(info).width(Fill).clip(true),
            container(widgets::badge(r.label(), Tone::Error))
                .width(Length::Fixed(sp::BADGE_COL_W))
                .align_x(Alignment::End),
        ]
        .spacing(sp::SECTION_GAP)
        .align_y(Alignment::Center),
    )
    .padding(sp::ROW_CHILD_PAD)
    .style(theme::row)
    .into()
}

fn step_tone(step: &Step) -> Tone {
    match step {
        Step::Install(_) => Tone::Update,
        Step::NeedsKey | Step::ByHand(_) => Tone::Manual,
        Step::Present => Tone::Muted,
    }
}

fn outcome_tone(outcome: &Outcome) -> Tone {
    match outcome {
        Outcome::Installed(_) => Tone::Ok,
        Outcome::CameWithAnother => Tone::Muted,
        Outcome::Failed(_) => Tone::Error,
    }
}

/// The last component of `path`, for messages.
fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}
