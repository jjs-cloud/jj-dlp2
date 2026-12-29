//! The window chrome: header, banners, tabs and the changelog and setup dialogs.

use super::*;
use crate::gui::update_panel::UpdaterMsg;
use iced::widget::column;
use crate::gui::LookMsg;

impl App {
    /// The "What's new" window: the full changelog over a dimmed page.
    pub(super) fn changelog_window(&self, s: Skin) -> Element<'_, Msg> {
        let mut lines = Column::new().spacing(6);
        for line in crate::changelog::text().lines() {
            let line = line.trim_end();
            if let Some(h) = line.strip_prefix("## ") {
                lines = lines.push(Space::new().height(8));
                let version = h.trim();
                let version = version.strip_prefix(['v', 'V']).unwrap_or(version);
                lines = lines.push(iced::widget::text(format!("v{version}")).font(s.font).size(16).color(s.accent2));
            } else if let Some(b) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
                lines = lines.push(t(&s, format!("•  {b}")).size(13));
            } else if !line.trim().is_empty() {
                lines = lines.push(t(&s, line.to_string()).size(13));
            }
        }
        let header = row![
            iced::widget::text("What's new").font(s.font).size(18).color(s.accent2),
            Space::new().width(Length::Fill),
            button(btn_label(&s, "X").size(13))
                .on_press(Msg::Updater(UpdaterMsg::CloseChangelog))
                .padding([4.0, 10.0])
                .style(skin::btn(s, BtnKind::Ghost)),
        ]
        .align_y(Alignment::Center);
        let card = container(
            column![header, scrollable(container(lines).padding([0.0, 12.0])).height(Length::Fill)].spacing(12),
        )
        .padding(18)
        .width(Length::Fill)
        .max_width(680.0)
        .height(Length::Fill)
        .max_height(600.0)
        .style(skin::card(s, None));
        let dim = |_: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.6))),
            ..Default::default()
        };
        let backdrop = container(opaque(card)).padding(40.0).center_x(Length::Fill).center_y(Length::Fill).style(dim);
        opaque(mouse_area(backdrop).on_press(Msg::Updater(UpdaterMsg::CloseChangelog)))
    }

    pub(super) fn header(&self, s: Skin) -> Element<'_, Msg> {
        let live = self.board.statuses.values().filter(|x| x.live).count();
        let rec = self.processes.len();
        let monitoring = self
            .settings
            .streamers
            .iter()
            .filter(|st| st.enabled && !self.settings.sites.iter().any(|site| site.id == st.site_id && site.checking.paused))
            .count();
        let p = self.pulse();
        let title = row![
            dot(s, s.accent, 0.4 + 0.6 * p),
            row![
                iced::widget::text("jj-dlp")
                    .font(s.font)
                    .size(22)
                    .color(s.accent2),
                iced::widget::text(format!("v{}", crate::policy::update::CURRENT))
                    .font(s.font)
                    .size(12)
                    .color(s.muted),
            ]
            .spacing(8)
            .align_y(Alignment::End),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        let chips = row![
            chip(
                s,
                format!("{monitoring} monitoring"),
                if monitoring > 0 { s.accent2 } else { s.muted }
            ),
            chip(
                s,
                format!("{live} live"),
                if live > 0 { s.live } else { s.muted }
            ),
            chip(
                s,
                format!("{rec} recording"),
                if rec > 0 { s.accent } else { s.muted }
            ),
        ]
        .spacing(8);
        let mut right = Row::new().spacing(10).align_y(Alignment::Center);
        if let Some(disks) = self.disk_chips(s) {
            right = right.push(disks);
        }
        let right = right.push(pick_list(ThemeKind::ALL, Some(self.kind), |v| Msg::Look(LookMsg::ThemeChosen(v))).padding(8));
        container(
            row![title, chips, Space::new().width(Length::Fill), right]
                .spacing(18)
                .align_y(Alignment::Center),
        )
        .padding([12.0, 18.0])
        .width(Length::Fill)
        .style(skin::header(s))
        .into()
    }

    /// Warns that a config file failed to load and saving is paused; `None` when all loaded.
    pub(super) fn config_banner(&self, s: Skin) -> Option<Element<'_, Msg>> {
        let reasons: Vec<String> = [crate::settings::load_problem(), crate::posts::load_problem()].into_iter().flatten().collect();
        if reasons.is_empty() {
            return None;
        }
        let left = Column::new()
            .spacing(4)
            .push(iced::widget::text("A config file could not be loaded, so changes are not being saved").font(s.font).size(15).color(s.danger))
            .push(iced::widget::text(reasons.join("; ")).font(s.font).size(12).color(s.warn))
            .push(muted(&s, "Fix or restore the file from its .bad copy and restart, or start fresh to overwrite it."));
        let buttons = row![
            button(t(&s, "Open config folder").size(13))
                .on_press(Msg::OpenConfigDir)
                .padding([6.0, 14.0])
                .style(skin::btn(s, BtnKind::Ghost)),
            button(t(&s, "Start fresh").size(13))
                .on_press(Msg::StartFresh)
                .padding([6.0, 14.0])
                .style(skin::btn(s, BtnKind::Danger)),
        ]
        .spacing(8);
        Some(
            container(row![left, Space::new().width(Length::Fill), buttons].spacing(12).align_y(Alignment::Center))
                .padding([10.0, 14.0])
                .width(Length::Fill)
                .style(skin::card(s, Some((s.danger, self.pulse()))))
                .into(),
        )
    }

    /// The "Update available!" banner with its confirm step; `None` when up to date.
    pub(super) fn update_banner(&self, s: Skin) -> Option<Element<'_, Msg>> {
        let a = self.updates.info.as_ref()?;
        let kind = if a.is_rc { " (release candidate)" } else { "" };
        let heading = iced::widget::text(format!(
            "Update available! v{}{kind} (running v{})",
            a.version,
            crate::policy::update::CURRENT
        ))
        .font(s.font)
        .size(15)
        .color(s.accent2);
        let (detail, buttons): (Option<String>, Element<'_, Msg>) = match self.updates.stage {
            UpdateStage::Idle => (
                self.updates.error.as_ref().map(|e| format!("Last attempt failed: {e}")),
                button(btn_label(&s, "Update").size(13))
                    .on_press(Msg::Updater(UpdaterMsg::Clicked))
                    .padding([6.0, 14.0])
                    .style(skin::btn(s, BtnKind::Primary))
                    .into(),
            ),
            UpdateStage::Confirm => {
                let n = self.processes.len();
                let text = if n > 0 {
                    format!("Installing will stop {n} active recording(s) and restart jj-dlp.")
                } else {
                    "jj-dlp will restart to install the update.".to_string()
                };
                (
                    Some(text),
                    row![
                        button(t(&s, "Install & restart").size(13))
                            .on_press(Msg::Updater(UpdaterMsg::Confirm))
                            .padding([6.0, 14.0])
                            .style(skin::btn(s, BtnKind::Danger)),
                        button(t(&s, "Cancel").size(13))
                            .on_press(Msg::Updater(UpdaterMsg::Cancel))
                            .padding([6.0, 14.0])
                            .style(skin::btn(s, BtnKind::Ghost)),
                    ]
                    .spacing(8)
                    .into(),
                )
            }
            UpdateStage::Installing => (
                Some("Downloading the update; jj-dlp restarts when it is ready.".to_string()),
                Space::new().into(),
            ),
        };
        let mut left = Column::new().spacing(4).push(heading);
        if let Some(d) = detail {
            left = left.push(iced::widget::text(d).font(s.font).size(12).color(s.warn));
        }
        Some(
            container(
                row![left, Space::new().width(Length::Fill), buttons]
                    .spacing(12)
                    .align_y(Alignment::Center),
            )
            .padding([10.0, 14.0])
            .width(Length::Fill)
            .style(skin::card(s, Some((s.accent, self.pulse()))))
            .into(),
        )
    }

    pub(super) fn tabs(&self, s: Skin) -> Element<'_, Msg> {
        let alert = self.monitor_alert();
        let tab = |label: String, which: Tab| {
            let pulsing = alert && which == Tab::Livestreams;
            let kind = if self.tab == which {
                BtnKind::TabActive
            } else {
                BtnKind::TabIdle
            };
            let b = button(
                t(&s, label)
                    .size(14)
                    .color(if self.tab == which || pulsing { s.bg } else { s.muted }),
            )
            .on_press(Msg::SetTab(which))
            .padding([7.0, 18.0]);
            if pulsing {
                b.style(skin::tab_alert(s, self.pulse()))
            } else {
                b.style(skin::btn(s, kind))
            }
        };
        let mut bar = row![
            tab("Livestreams".to_string(), Tab::Livestreams),
            tab(self.posts_tab_label(), Tab::Posts),
            tab("Processes".to_string(), Tab::Processes),
            tab("Files".to_string(), Tab::Files),
            tab("Settings".to_string(), Tab::Settings),
            tab("Log".to_string(), Tab::Log)
        ]
        .spacing(8);
        // Reopens the setup popup on the tabs that show it.
        if !self.notices.is_empty() && matches!(self.tab, Tab::Livestreams | Tab::Posts) {
            bar = bar.push(Space::new().width(Length::Fill)).push(
                button(t(&s, "Problems found").size(14).color(s.warn))
                    .on_press(Msg::OpenSetup)
                    .padding([7.0, 18.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            );
        }
        bar.into()
    }

    pub(super) fn warning_line<'a>(&self, s: Skin, msg: &str) -> Element<'a, Msg> {
        row![
            iced::widget::text("⚠").font(s.font).size(13).color(s.warn),
            iced::widget::text(clip(msg, 300))
                .font(s.font)
                .size(12)
                .color(s.warn)
                .width(Length::Fill),
        ]
        .spacing(8)
        .into()
    }

    /// The "Setup needed" popup over a dimmed page.
    pub(super) fn setup_window(&self, s: Skin) -> Element<'_, Msg> {
        let header = row![
            self.section_title(s, "SETUP NEEDED"),
            Space::new().width(Length::Fill),
            button(t(&s, "Re-check").size(13))
                .on_press(Msg::Recheck)
                .padding([6.0, 12.0])
                .style(skin::btn(s, BtnKind::Ghost)),
            button(btn_label(&s, "X").size(13))
                .on_press(Msg::CloseSetup)
                .padding([4.0, 10.0])
                .style(skin::btn(s, BtnKind::Ghost)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let mut col = Column::new().spacing(10).padding(iced::Padding {
            right: 12.0,
            ..Default::default()
        });
        for n in &self.notices {
            let mut item = Column::new()
                .spacing(4)
                .push(
                    iced::widget::text(n.title.as_str())
                        .font(s.font)
                        .size(14)
                        .color(s.warn),
                )
                .push(muted(&s, n.steps.as_str()));
            if let Some(cmd) = &n.command {
                item = item.push(
                    row![
                        container(
                            iced::widget::text(cmd.as_str())
                                .font(iced::Font::MONOSPACE)
                                .size(12)
                                .color(s.text)
                        )
                        .padding([6.0, 10.0])
                        .style(skin::inset(s)),
                        button(t(&s, "Copy").size(12))
                            .on_press(Msg::CopyText(cmd.clone()))
                            .padding([5.0, 10.0])
                            .style(skin::btn(s, BtnKind::Ghost)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
            col = col.push(item);
        }
        let card = container(column![header, scrollable(col)].spacing(12))
            .padding(18)
            .width(Length::Fill)
            .max_width(620.0)
            .max_height(520.0)
            .style(skin::card(s, None));
        let dim = |_: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.6))),
            ..Default::default()
        };
        let backdrop = container(opaque(card)).padding(40.0).center_x(Length::Fill).center_y(Length::Fill).style(dim);
        opaque(mouse_area(backdrop).on_press(Msg::CloseSetup))
    }
}
