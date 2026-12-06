//! The settings page: game folders, API keys, the theme and Tocsin's own
//! version, each in a gilded frame.

use iced::widget::{column, container, row, space, text, text_input};
use iced::{Alignment, Element, Fill, Length, Task, Theme};

use tocsin_core::app_release::{self, Verdict};
use tocsin_core::detect;
use tocsin_core::secrets::{KeyStatus, Secret};

use super::widgets::{self, frame};
use super::{App, Message, Typed};
use crate::theme::{self, size, Tone};

impl App {
    pub(super) fn settings(&self) -> Element<'_, Message> {
        let config = self
            .manifest_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let body = column![
            frame(self.folders_section()),
            frame(self.keys_section()),
            frame(self.move_section()),
            frame(self.theme_section()),
            frame(self.version_section()),
            row![
                space::horizontal(),
                widgets::primary(if self.busy { "Saving…" } else { "Save" }, size::CONTROL, [9, 18])
                    .on_press_maybe((!self.busy && self.form.dirty()).then_some(Message::SaveSettings)),
            ],
        ]
        .spacing(16);
        column![
            widgets::page_head("Settings", config, None),
            widgets::scroll(body),
        ]
        .spacing(theme::space::PAGE_GAP)
        .into()
    }

    fn folders_section(&self) -> Element<'_, Message> {
        let folders = &self.manifest.settings.game_folders;
        let mut col = column![
            section_title("Game Folders"),
            description(
                "Pick your World of Warcraft folder (e.g. _retail_) or its Interface folder, like in any addon \
                 manager. Add one per game version you play."
            ),
        ]
        .spacing(10);
        if folders.is_empty() {
            col = col.push(
                text("No game folder added yet.")
                    .size(size::CONTROL)
                    .style(theme::muted),
            );
        }
        for (i, f) in folders.iter().enumerate() {
            let tag = container(
                text(detect::label_of(f).to_uppercase())
                    .size(size::XS)
                    .font(theme::DISPLAY),
            )
            .padding(theme::space::BADGE)
            .style(theme::tag_gold);
            col = col.push(
                container(
                    row![
                        container(tag).width(Length::Fixed(96.0)),
                        text(f.display().to_string())
                            .size(size::CONTROL)
                            .font(theme::MONO)
                            .width(Fill),
                        widgets::danger("Remove", size::META, [4, 10])
                            .on_press_maybe((!self.busy).then_some(Message::RemoveGameFolder(i))),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding([8, 12])
                .style(theme::row),
            );
        }
        col.push(row![
            space::horizontal(),
            widgets::primary("Add game folder…", size::CONTROL, [9, 14]).on_press(Message::AddGameFolder),
        ])
        .into()
    }

    fn keys_section(&self) -> Element<'_, Message> {
        let mut col = column![
            section_title("API Keys"),
            description(
                "GitHub, WoWInterface and Tukui need nothing. CurseForge only answers with a personal \
                 key: free, two minutes to get, stored in your OS credential manager, never in a file."
            ),
        ]
        .spacing(12);

        for s in Secret::ALL {
            let status = self.key_status.get(&s).copied();
            let typed = self.form.input.get(&s).map(String::as_str).unwrap_or("");
            let (label, placeholder) = match status {
                None => ("reading…".to_string(), ""),
                Some(KeyStatus::Env) => (format!("set by {}", s.env_var()), "set by the environment"),
                Some(KeyStatus::Stored) => ("saved".to_string(), "type a new key to replace it"),
                Some(KeyStatus::Config) => ("set in tocsin.toml".to_string(), "type a key to save it"),
                Some(KeyStatus::NotSet) => ("not set".to_string(), "paste your key"),
            };
            // GitHub answered 401 to this token earlier in the session: say so
            // where it can be fixed. Requests already go out without it.
            let refused = s == Secret::Github && self.github_token_refused();
            let (label, label_style): (String, fn(&Theme) -> text::Style) = if refused {
                (
                    "refused by GitHub: replace or remove it (working without it for now)".to_string(),
                    |t| theme::tone(Tone::Update)(t),
                )
            } else {
                (label, theme::muted)
            };
            let mut input = text_input(placeholder, typed)
                .padding(10)
                .size(size::CONTROL)
                .font(theme::MONO)
                .secure(true)
                .style(theme::input);
            if status.is_some_and(|st| st != KeyStatus::Env) {
                input = input.on_input(move |v| Message::KeyChanged(s, Typed(v)));
            }
            let mut title = row![
                text(s.label()).size(size::CONTROL).font(theme::UI_MEDIUM),
                text(label).size(size::XS).style(label_style),
                space::horizontal(),
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            if status == Some(KeyStatus::Stored) {
                title = title.push(
                    widgets::danger("Remove", size::META, [4, 10])
                        .on_press_maybe((!self.busy).then_some(Message::RemoveKey(s))),
                );
            }
            title = title.push(
                widgets::ghost("Get a key", size::META, [4, 10])
                    .on_press(Message::OpenUrl(s.help_url().to_string())),
            );
            col = col.push(column![title, input].spacing(6));
        }
        col.into()
    }

    /// Tocsin Void (dark) or Tocsin Sunwell (light). Not saved: the app
    /// opens dark.
    fn theme_section(&self) -> Element<'_, Message> {
        column![
            section_title("Theme"),
            row![
                widgets::chip("Void", self.dark).on_press(Message::SetDark(true)),
                widgets::chip("Sunwell", !self.dark).on_press(Message::SetDark(false)),
            ]
            .spacing(8),
        ]
        .spacing(10)
        .into()
    }
}

/// The version of this program, as Cargo knows it.
const RUNNING: &str = env!("CARGO_PKG_VERSION");

/// Where the "Check for Tocsin updates" button stands. Manual only: no
/// check at start-up, none on a timer (see [`app_release`]).
#[derive(Debug, Clone, Default)]
pub(super) enum AppRelease {
    #[default]
    Unchecked,
    Checking,
    Checked(Verdict),
    Failed,
}

/// Messages of the version section.
#[derive(Debug, Clone)]
pub(crate) enum AppReleaseMsg {
    /// The user pressed "Check for Tocsin updates".
    Check,
    /// GitHub answered, or did not.
    Checked(Result<Verdict, String>),
}

impl App {
    /// The check's state changes; `App::update` hands its messages here.
    pub(super) fn update_app_release(&mut self, msg: AppReleaseMsg) -> Task<Message> {
        match msg {
            AppReleaseMsg::Check => {
                if self.from_store || matches!(self.app_release, AppRelease::Checking) {
                    return Task::none();
                }
                self.app_release = AppRelease::Checking;
                let http = self.http.clone();
                // A token only raises GitHub's rate limit: before the keys
                // are read the check goes out without one.
                let creds = self.creds.clone().unwrap_or_default();
                Task::perform(
                    async move {
                        app_release::check(&http, &creds, RUNNING)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    |r| Message::AppRelease(AppReleaseMsg::Checked(r)),
                )
            }
            AppReleaseMsg::Checked(result) => {
                self.notice = Some(match &result {
                    Ok(verdict) => (false, verdict_notice(verdict)),
                    Err(e) => {
                        tracing::warn!("Tocsin release check failed: {e}");
                        (
                            true,
                            "Could not ask GitHub for the newest Tocsin. Try again later.".into(),
                        )
                    }
                });
                self.app_release = match result {
                    Ok(verdict) => AppRelease::Checked(verdict),
                    Err(_) => AppRelease::Failed,
                };
                Task::none()
            }
        }
    }

    /// The running version, the check button and, when a newer release is
    /// out, Open to its page on GitHub (a link built by the core, never one
    /// from the answer).
    fn version_section(&self) -> Element<'_, Message> {
        if self.from_store {
            return self.store_version_section();
        }
        let checking = matches!(self.app_release, AppRelease::Checking);
        let status = match &self.app_release {
            AppRelease::Checked(verdict) => format!("· {}", verdict_short(verdict)),
            AppRelease::Failed => "· GitHub did not answer".into(),
            _ => String::new(),
        };
        let open = match &self.app_release {
            AppRelease::Checked(Verdict::Newer(v)) => Some(
                widgets::ghost("Open", size::META, theme::space::BTN_SM)
                    .on_press(Message::OpenUrl(app_release::release_page(v))),
            ),
            _ => None,
        };
        let label = if checking {
            "Checking…"
        } else {
            "Check for Tocsin updates"
        };
        column![
            section_title("Tocsin"),
            description(
                "Asks GitHub for the newest release when you press the button, never on its own. \
                 Downloading it and replacing the program stay with you."
            ),
            row![
                text(format!("Tocsin {RUNNING}"))
                    .size(size::CONTROL)
                    .font(theme::MONO),
                text(status).size(size::CONTROL).style(theme::muted).width(Fill),
            ]
            .push(open)
            .push(
                widgets::ghost(label, size::META, theme::space::BTN_SM)
                    .on_press_maybe((!checking).then_some(Message::AppRelease(AppReleaseMsg::Check))),
            )
            .spacing(theme::space::ROW_GAP)
            .align_y(Alignment::Center),
        ]
        .spacing(theme::space::SECTION_GAP)
        .into()
    }

    /// The same section for the Store's copy: the Store updates it, so there
    /// is no button sending the user to the zip on GitHub.
    fn store_version_section(&self) -> Element<'_, Message> {
        column![
            section_title("Tocsin"),
            description("Installed from the Microsoft Store, which keeps it up to date."),
            text(format!("Tocsin {RUNNING}"))
                .size(size::CONTROL)
                .font(theme::MONO),
        ]
        .spacing(theme::space::SECTION_GAP)
        .into()
    }
}

/// The footer notice for a finished check.
fn verdict_notice(verdict: &Verdict) -> String {
    match verdict {
        Verdict::Newer(v) => {
            format!("Tocsin {v} is out · you run {RUNNING}. Open its page in Settings to get it.")
        }
        Verdict::Same => format!("Tocsin {RUNNING} is the newest release."),
        Verdict::Older(v) => format!("Tocsin {RUNNING} is newer than the latest release, {v}."),
        Verdict::Unparsable => "GitHub's newest Tocsin release has a version Tocsin cannot read.".into(),
    }
}

/// The same, after the running version in the section.
fn verdict_short(verdict: &Verdict) -> String {
    match verdict {
        Verdict::Newer(v) => format!("{v} is out"),
        Verdict::Same => "newest release".into(),
        Verdict::Older(v) => format!("newer than the latest release, {v}"),
        Verdict::Unparsable => "newest release unreadable".into(),
    }
}

pub(super) fn section_title(title: &str) -> Element<'_, Message> {
    text(title)
        .size(size::SECTION)
        .font(theme::DISPLAY)
        .style(theme::title)
        .into()
}

pub(super) fn description(body: &str) -> Element<'_, Message> {
    text(body).size(size::META).style(theme::muted).into()
}
