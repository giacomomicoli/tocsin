//! The library page: page head, filter chips, the addon list grouped by
//! family, and the ghost rows for missing dependencies and removed families.

use iced::widget::{button, column, container, row, text, text_input, Column};
use iced::{Alignment, Element, Fill, Length, Padding, Theme};

use tocsin_core::addon::Compat;
use tocsin_core::family::Hidden;
use tocsin_core::{detect, InstalledAddon, SourceRef, UpdateStatus};

use super::widgets::{self, badge, icon_slot, monogram};
use super::{App, Counts, Filter, Message, Screen, LIBRARY_LIST};
use crate::theme::{self, size, space, Tone};

/// Where an addon row sits in its family.
#[derive(Debug, Clone, Copy)]
enum Place {
    Head(Fold),
    Child,
}

/// A family head's disclosure.
#[derive(Debug, Clone, Copy)]
enum Fold {
    /// A family of one: nothing to show or hide.
    Alone,
    /// Members shown; "▾" hides them.
    Open,
    /// Members hidden; "▸" shows them, and a line says what they hold.
    Shut(Hidden),
    /// A search or a filter shows the members that match whatever the
    /// user chose, so the control rests.
    Forced,
}

impl App {
    /// Head ("Installed Addons", client and path, Remove folder / Rescan /
    /// Check updates), filter chips, then the list.
    pub(super) fn library_page(&self) -> Element<'_, Message> {
        let subtitle = match self.active_dir() {
            Some(dir) if self.client.is_empty() => dir.display().to_string(),
            Some(dir) => format!("{} · {}", self.client, dir.display()),
            None => "No game folder yet".to_string(),
        };
        // Ghost, not danger: it only raises the confirm banner, whose answer
        // is the danger button. The sidebar's "×" shows only under the cursor;
        // this is the place the user finds without looking for it.
        let remove = self.active_dir().is_some() && !self.busy;
        let actions = row![
            text(format!("{} addons", self.addons.len()))
                .size(size::META)
                .style(theme::muted),
            row![
                widgets::ghost("Remove folder", size::CONTROL, space::BTN_MD)
                    .on_press_maybe(remove.then_some(Message::RemoveGameFolder(self.active_folder))),
                widgets::ghost("Rescan", size::CONTROL, space::BTN_MD)
                    .on_press_maybe((!self.busy).then_some(Message::Scan)),
                widgets::primary(
                    if self.checking_any() {
                        "Checking…"
                    } else if self.busy {
                        "Working…"
                    } else {
                        "Check updates"
                    },
                    size::CONTROL,
                    space::BTN_MD
                )
                .on_press_maybe((!self.busy && !self.addons.is_empty()).then_some(Message::CheckUpdates)),
            ]
            .spacing(8),
        ]
        .spacing(14)
        .align_y(Alignment::Center);
        let mut page = column![
            widgets::page_head("Installed Addons", subtitle, Some(actions.into())),
            self.toolbar(),
        ]
        .spacing(space::PAGE_GAP);
        if let Some(key) = &self.confirm_delete {
            page = page.push(self.delete_banner(key));
        }
        if let Some(wrapper) = &self.confirm_move {
            page = page.push(self.move_banner(wrapper));
        }
        page.push(self.list()).into()
    }

    /// "Replace N folders?": moving a wrapper's addons up puts the folders
    /// of the same name in the backup.
    fn move_banner<'a>(&'a self, wrapper: &'a str) -> Element<'a, Message> {
        let replaces = self
            .wrapped
            .iter()
            .find(|w| w.folder == wrapper)
            .map_or(&[][..], |w| w.replaces.as_slice());
        let n = replaces.len();
        let body = format!(
            "{} already in AddOns {} replaced by the copies in {wrapper}. Rollback brings {} back.",
            replaces.join(", "),
            if n == 1 { "is" } else { "are" },
            if n == 1 { "it" } else { "them" },
        );
        let actions = row![
            widgets::ghost("Cancel", size::META, space::BTN_SM).on_press(Message::CancelMoveUp),
            widgets::danger("Replace", size::META, space::BTN_SM)
                .on_press_maybe((!self.busy).then_some(Message::ConfirmMoveUp)),
        ]
        .spacing(10);
        let title = if n == 1 {
            "Replace 1 folder?".to_string()
        } else {
            format!("Replace {n} folders?")
        };
        widgets::confirm_banner(title, body, actions)
    }

    /// "Delete X?": nothing comes back after this, so the user is asked.
    fn delete_banner<'a>(&'a self, key: &'a str) -> Element<'a, Message> {
        let name = self
            .addons
            .iter()
            .find(|a| a.folder == key)
            .map_or(key, |a| a.display_name.as_str());
        let body = format!(
            "{name} and its kept copy are deleted from AddOns. This cannot be undone; \
             its saved settings stay, so reinstalling it picks them back up."
        );
        let actions = row![
            widgets::ghost("Cancel", size::META, space::BTN_SM).on_press(Message::CancelDelete),
            widgets::danger("Delete", size::META, space::BTN_SM)
                .on_press_maybe((!self.busy).then_some(Message::ConfirmDelete)),
        ]
        .spacing(10);
        widgets::confirm_banner(format!("Delete {name}?"), body, actions)
    }

    fn toolbar(&self) -> Element<'_, Message> {
        let Counts {
            outdated, attention, ..
        } = self.counts;

        let chip = |label: String, f: Filter| {
            widgets::chip(label, self.filter == f).on_press(Message::FilterChanged(f))
        };

        row![
            chip("All".into(), Filter::All),
            chip(format!("Updates {outdated}"), Filter::Outdated),
            chip(format!("Needs attention {attention}"), Filter::Attention),
            iced::widget::space::horizontal(),
            text_input("Search…", &self.search)
                .on_input(Message::SearchChanged)
                .padding(8)
                .size(size::CONTROL)
                .width(Length::Fixed(space::SEARCH_W))
                .style(theme::input),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    }

    fn passes(&self, idx: usize, a: &InstalledAddon, needle: &str) -> bool {
        let status = self.statuses.get(&a.folder);
        let pass_filter = match self.filter {
            Filter::All => true,
            Filter::Outdated => matches!(status, Some(UpdateStatus::Outdated(_))),
            Filter::Attention => {
                self.missing.contains_key(&idx)
                    || a.issues.iter().any(|i| i.is_blocking())
                    || status.is_some_and(UpdateStatus::needs_attention)
            }
        };
        pass_filter
            && (needle.is_empty()
                || a.display_name.to_lowercase().contains(needle)
                || a.folder.to_lowercase().contains(needle))
    }

    fn list(&self) -> Element<'_, Message> {
        if self.addons.is_empty() && self.wrapped.is_empty() {
            if self.busy {
                let scanning = match self.active_dir() {
                    Some(dir) => format!("Scanning {}…", detect::label_of(dir)),
                    None => "Scanning…".to_string(),
                };
                return container(self.loader(scanning)).center(Fill).into();
            }
            let hint = "No addons found. Check the game folder in Settings.";
            return container(text(hint).size(size::CONTROL).style(theme::muted))
                .center(Fill)
                .into();
        }
        let needle = self.search.trim().to_lowercase();
        // Looking for something shows it, even inside a collapsed family.
        let forced = self.filter != Filter::All || !needle.is_empty();
        let mut col = Column::new().spacing(space::ROW_GAP);
        // First: the game loads none of what they hold. Shown under every
        // filter but a search that matches neither them nor their addons.
        for w in &self.wrapped {
            let hit = needle.is_empty()
                || w.folder.to_lowercase().contains(&needle)
                || w.addons.iter().any(|a| a.to_lowercase().contains(&needle));
            if hit && self.filter != Filter::Outdated {
                col = col.push(self.wrapped_row(w));
            }
        }
        for fam in &self.families {
            let head = &self.addons[fam.head];
            let members: Vec<usize> = fam
                .members
                .iter()
                .copied()
                .filter(|&i| self.passes(i, &self.addons[i], &needle))
                .collect();
            // A family shows when its head passes or any member does.
            if !self.passes(fam.head, head, &needle) && members.is_empty() {
                continue;
            }
            let fold = if fam.members.is_empty() {
                Fold::Alone
            } else if forced {
                Fold::Forced
            } else if self.collapsed.contains(&head.folder) {
                Fold::Shut(Hidden::of(fam, &self.addons, &self.statuses, &self.missing))
            } else {
                Fold::Open
            };
            col = col.push(self.addon_row(head, Place::Head(fold)));
            // Shut: its members and the missing rows under it, all hidden.
            if matches!(fold, Fold::Shut(_)) {
                continue;
            }
            for &i in &members {
                col = col.push(self.addon_row(&self.addons[i], Place::Child));
            }
            // Ghost rows for hard dependencies that are not installed.
            for idx in std::iter::once(fam.head).chain(members.iter().copied()) {
                if let Some(deps) = self.missing.get(&idx) {
                    for d in deps {
                        let head_folder = &self.addons[fam.head].folder;
                        // Installable when the head resolves through a provider
                        // that can serve a file by name (anything but Manual).
                        let via_head = self.addons[fam.head]
                            .source()
                            .is_some_and(|s| !matches!(s, SourceRef::Manual { .. }));
                        col = col.push(self.missing_row(
                            d,
                            &self.addons[idx].display_name,
                            via_head.then(|| head_folder.clone()),
                        ));
                    }
                }
            }
        }
        for (key, version) in &self.removed {
            col = col.push(self.removed_row(key, version));
        }
        // Its position is kept for the addon page's Back.
        widgets::scroll(col)
            .id(LIBRARY_LIST)
            .on_scroll(|v| Message::ListScrolled(Screen::Library, v.absolute_offset()))
            .into()
    }

    fn removed_row<'a>(&'a self, key: &'a str, version: &'a str) -> Element<'a, Message> {
        let name_col = column![
            text(key).size(size::CHILD).font(theme::UI_MEDIUM),
            text(format!("removed · {version} kept until the next change"))
                .size(size::META)
                .style(theme::faint),
        ]
        .spacing(2);
        container(
            row![
                icon_slot(monogram(key), true, true, None),
                name_col.width(Fill),
                row![
                    widgets::ghost("Restore", size::META, space::BTN_SM)
                        .on_press_maybe((!self.busy).then(|| Message::Rollback(key.to_string()))),
                    widgets::danger("Delete", size::META, space::BTN_SM)
                        .on_press_maybe((!self.busy).then(|| Message::Delete(key.to_string()))),
                ]
                .spacing(8),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .padding(space::ROW_CHILD_PAD)
        .style(theme::row_disabled)
        .into()
    }

    /// A folder holding addons one level too deep: the missing row's look
    /// (the game does not load them), at head level, with Move up.
    fn wrapped_row<'a>(&'a self, w: &'a tocsin_core::Wrapped) -> Element<'a, Message> {
        let n = w.addons.len();
        let name_col = column![
            text(&w.folder).size(size::ROW).font(theme::UI_MEDIUM),
            text(format!(
                "{} {} one level too deep · the game does not load {}",
                n,
                if n == 1 { "addon" } else { "addons" },
                if n == 1 { "it" } else { "them" },
            ))
            .size(size::META)
            .style(theme::tone(Tone::Error)),
            text(w.addons.join(", ")).size(size::META).style(theme::muted),
        ]
        .spacing(2);
        let moving = self.installing.as_deref() == Some(w.folder.as_str());
        container(
            row![
                // Head level: its name lines up with the heads'.
                widgets::disclosure_slot(),
                icon_slot(monogram(&w.folder), false, true, None),
                name_col.width(Fill),
                container(badge("Not loaded", Tone::Error))
                    .width(Length::Fixed(space::BADGE_COL_W))
                    .align_x(Alignment::End),
                widgets::primary(
                    if moving { "Moving…" } else { "Move up" },
                    size::META,
                    space::BTN_SM
                )
                .on_press_maybe((!self.busy).then(|| Message::MoveUp(w.folder.clone()))),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .padding(space::ROW_PAD)
        .style(theme::row_missing)
        .into()
    }

    fn missing_row<'a>(
        &'a self,
        folder: &'a str,
        needed_by: &'a str,
        install_via: Option<String>,
    ) -> Element<'a, Message> {
        let name_col = column![
            text(folder).size(size::CHILD).font(theme::UI_MEDIUM),
            text(format!("required by {needed_by} · not installed"))
                .size(size::META)
                .style(theme::tone(Tone::Error)),
        ]
        .spacing(2);
        let inner = container(
            row![
                text("└").size(size::CHILD).style(theme::faint),
                icon_slot(monogram(folder), true, true, None),
                name_col.width(Fill),
                container(badge("Missing", Tone::Error))
                    .width(Length::Fixed(space::BADGE_COL_W))
                    .align_x(Alignment::End),
                widgets::primary("Install", size::META, space::BTN_SM).on_press_maybe(
                    (!self.busy)
                        .then_some(install_via)
                        .flatten()
                        .map(|head| Message::InstallMissing(folder.to_string(), head)),
                ),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .padding(space::ROW_CHILD_PAD)
        .style(theme::row_missing);
        container(inner)
            .padding(Padding::ZERO.left(space::CHILD_INDENT))
            .into()
    }

    fn addon_row<'a>(&'a self, a: &'a InstalledAddon, place: Place) -> Element<'a, Message> {
        let child = matches!(place, Place::Child);
        let status = self.statuses.get(&a.folder);

        let installed = a
            .installed
            .as_ref()
            .map(|v| v.label().to_string())
            .unwrap_or_else(|| "—".into());

        let latest = match status {
            Some(
                UpdateStatus::UpToDate(r)
                | UpdateStatus::Outdated(r)
                | UpdateStatus::Ahead(r)
                | UpdateStatus::Unknown(r),
            ) => {
                // A fallback provider answered: say which, since it may differ
                // in version string and may offer no direct download.
                let first = a.source().map(SourceRef::provider).unwrap_or("");
                if r.provider.is_empty() || r.provider == first {
                    r.version.label().to_string()
                } else {
                    format!("{} · {}", r.version.label(), r.provider)
                }
            }
            _ => "—".into(),
        };

        let (badge_text, badge_tone) = match status {
            _ if a.disabled => ("Disabled", Tone::Muted),
            None if self.checking(&a.folder) => ("Checking…", Tone::Muted),
            None => ("Not checked", Tone::Muted),
            Some(s @ UpdateStatus::Outdated(_)) => (s.label(), Tone::Update),
            Some(s @ UpdateStatus::UpToDate(_)) => (s.label(), Tone::Ok),
            Some(s @ UpdateStatus::Ahead(_)) => (s.label(), Tone::Ahead),
            Some(s @ (UpdateStatus::Unknown(_) | UpdateStatus::Manual(_))) => (s.label(), Tone::Manual),
            Some(s @ UpdateStatus::Error(_)) => (s.label(), Tone::Error),
            Some(s @ (UpdateStatus::NoSource | UpdateStatus::Ignored)) => (s.label(), Tone::Muted),
        };

        let source_label = a.source().map(SourceRef::provider).unwrap_or("—");
        let link = match (status, a.source()) {
            (
                Some(
                    UpdateStatus::Outdated(r)
                    | UpdateStatus::UpToDate(r)
                    | UpdateStatus::Ahead(r)
                    | UpdateStatus::Unknown(r),
                ),
                _,
            ) => Some(r.url.clone()),
            (_, Some(src)) => Some(src.web_url()),
            _ => None,
        }
        .filter(|u| u.starts_with("https://"));

        let open_btn =
            widgets::ghost("Open", size::META, space::BTN_SM).on_press_maybe(link.map(Message::OpenUrl));

        // Update: only when outdated with a direct download. A member whose
        // release is the same zip as its head's shows no button of its own.
        let head_download = self
            .head_of
            .get(&a.folder)
            .and_then(|h| match self.statuses.get(h) {
                Some(UpdateStatus::Outdated(r)) => r.download.as_deref(),
                _ => None,
            });
        let updatable = match status {
            Some(UpdateStatus::Outdated(r)) => {
                !a.disabled && r.download.is_some() && r.download.as_deref() != head_download
            }
            _ => false,
        };
        let is_installing = self.installing.as_deref() == Some(&a.folder);
        let update_btn = widgets::primary(
            if is_installing { "Installing…" } else { "Update" },
            size::META,
            space::BTN_SM,
        )
        .on_press_maybe((updatable && !self.busy).then(|| Message::Update(a.folder.clone())));
        let rollback_btn = widgets::ghost("Rollback", size::META, space::BTN_SM).on_press_maybe(
            (!self.busy && self.rollbackable.contains(&a.folder))
                .then(|| Message::Rollback(a.folder.clone())),
        );

        // A line under the name when there is something to say about the
        // update: an error, a page to check, a zip to fetch by hand, or a
        // release the site says is for another build of this game (a GitHub
        // release built with the packager says).
        // TODO(design): search shows the fit as a badge; the library row has
        // one badge column, so a second badge needs the system extended.
        let detail: Option<(String, Tone)> = match status {
            Some(UpdateStatus::Error(e)) => Some((e.clone(), Tone::Update)),
            Some(UpdateStatus::Manual(url)) => Some((format!("Check {url}"), Tone::Update)),
            Some(UpdateStatus::Outdated(r)) if r.download.is_none() && !a.disabled => Some((
                format!("{} offers no direct download — use Open", r.provider),
                Tone::Update,
            )),
            Some(UpdateStatus::Outdated(r)) => match r.fit(self.flavor, self.client_interface) {
                Some(fit @ Compat::Older { .. }) => {
                    Some((fit.describe(self.flavor, self.client_interface), Tone::Update))
                }
                Some(fit @ Compat::Newer { .. }) => {
                    Some((fit.describe(self.flavor, self.client_interface), Tone::Ahead))
                }
                _ => None,
            },
            _ => None,
        };

        let meta_style: fn(&Theme) -> text::Style = if a.disabled { theme::faint } else { theme::muted };
        let mut name_col = column![
            text(&a.display_name)
                .size(if child { size::CHILD } else { size::ROW })
                .font(theme::UI_MEDIUM),
            text(format!("{} · {}", a.folder, source_label))
                .size(size::META)
                .style(meta_style),
        ]
        .spacing(2);
        // What the addon is, when its site said it with the release. A
        // family member shares its head's project: said once.
        if let Some(summary) = status.and_then(UpdateStatus::summary).filter(|_| !child) {
            name_col = name_col.push(
                container(widgets::one_line(
                    text(summary).size(size::META).style(meta_style),
                ))
                .width(Fill)
                .clip(true),
            );
        }
        if let Some((d, tone)) = detail {
            name_col = name_col.push(text(d).size(size::META).style(theme::tone(tone)));
        }
        if let Place::Head(Fold::Shut(hidden)) = place {
            name_col = name_col.push(
                text(hidden.describe())
                    .size(size::META)
                    .style(theme::tone(hidden_tone(&hidden))),
            );
        }
        for issue in &a.issues {
            let style: fn(&Theme) -> text::Style = if issue.is_blocking() {
                |t| theme::tone(Tone::Error)(t)
            } else {
                theme::muted
            };
            name_col = name_col.push(text(issue.describe()).size(size::META).style(style));
        }

        // A file name standing in for a version ("AztarecHelper-2.9.0.zip")
        // would run into the badge: cut to the column, whole on hover.
        let versions = column![
            widgets::mono_fitted(installed, size::CONTROL, space::VERSIONS_W, |t| t),
            widgets::mono_fitted(latest, size::META, space::VERSIONS_W, |t| t.style(theme::muted)),
        ]
        .spacing(2)
        .align_x(Alignment::End)
        .width(Length::Fixed(space::VERSIONS_W));

        let mut actions = row![open_btn].spacing(8);
        if updatable || is_installing {
            actions = actions.push(update_btn);
        }
        if self.rollbackable.contains(&a.folder) {
            actions = actions.push(rollback_btn);
        }
        if !child {
            let toggle = if a.disabled {
                widgets::ghost("Enable", size::META, space::BTN_SM)
                    .on_press_maybe((!self.busy).then(|| Message::Enable(a.folder.clone())))
            } else {
                widgets::ghost("Disable", size::META, space::BTN_SM)
                    .on_press_maybe((!self.busy).then(|| Message::Disable(a.folder.clone())))
            };
            let remove = widgets::danger("Remove", size::META, space::BTN_SM)
                .on_press_maybe((!self.busy).then(|| Message::Remove(a.folder.clone())));
            actions = actions.push(toggle).push(remove);
            // Out of the game's sight already: offer to be rid of it for good.
            if a.disabled {
                actions = actions.push(
                    widgets::danger("Delete", size::META, space::BTN_SM)
                        .on_press_maybe((!self.busy).then(|| Message::Delete(a.folder.clone()))),
                );
            }
        }

        let mut r = row![].spacing(14).align_y(Alignment::Center);
        r = match place {
            Place::Child => r.push(text("└").size(size::CHILD).style(theme::faint)),
            Place::Head(Fold::Alone) => r.push(widgets::disclosure_slot()),
            Place::Head(Fold::Open) => {
                r.push(widgets::disclosure(true).on_press(Message::ToggleFamily(a.folder.clone())))
            }
            Place::Head(Fold::Shut(_)) => {
                r.push(widgets::disclosure(false).on_press(Message::ToggleFamily(a.folder.clone())))
            }
            Place::Head(Fold::Forced) => r.push(widgets::disclosure(true)),
        };
        // Icon and name open the addon's page, when a site has one.
        let has_page = a.sources.iter().any(tocsin_core::page::has_page);
        let named = button(
            row![
                icon_slot(
                    monogram(&a.display_name),
                    child,
                    a.disabled,
                    self.icon(self.library_icons.get(&a.folder).map(String::as_str)),
                ),
                name_col.width(Fill),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .padding(Padding::ZERO)
        .width(Fill)
        .style(theme::name_link(a.disabled))
        .on_press_maybe(has_page.then(|| Message::OpenLibraryPage(a.folder.clone())));
        let r = r
            .push(named)
            .push(versions)
            .push(
                container(badge(badge_text, badge_tone))
                    .width(Length::Fixed(space::BADGE_COL_W))
                    .align_x(Alignment::End),
            )
            .push(actions);

        let inner = container(r)
            .padding(if child {
                space::ROW_CHILD_PAD
            } else {
                space::ROW_PAD
            })
            .style(if a.disabled {
                theme::row_disabled
            } else if child {
                theme::row_child
            } else {
                theme::row
            });
        if child {
            container(inner)
                .padding(Padding::ZERO.left(space::CHILD_INDENT))
                .into()
        } else {
            inner.into()
        }
    }
}

/// The tone of a collapsed head's line: what is most pressing among what
/// it hides, as the badges would show it.
fn hidden_tone(h: &Hidden) -> Tone {
    if h.missing > 0 {
        Tone::Error
    } else if h.is_notable() {
        Tone::Update
    } else {
        Tone::Muted
    }
}
