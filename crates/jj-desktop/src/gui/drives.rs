//! Disk-space display: the header chips, the Settings > General card and the background refresh.

use super::skin::{self, BtnKind, Skin};
use super::view::{btn_label, card_box, chip, muted, t};
use super::{App, Msg};
use crate::disks::{self, DiskInfo};
use crate::layout;
use iced::widget::{button, column, container, pick_list, row, text_input, toggler, tooltip, Row};
use iced::{Alignment, Element, Length, Task};
use std::path::PathBuf;
use crate::gui::DiskMsg;

/// Seconds between free-space refreshes.
const REFRESH_SECS: u64 = 30;
/// Drive chips shown in the header before the rest collapse into one.
const HEADER_MAX: usize = 6;

/// A drive offered in the "Add a drive" list.
#[derive(Debug, Clone, PartialEq)]
pub struct DriveChoice {
    mount: PathBuf,
    text: String,
}

impl std::fmt::Display for DriveChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// The drive's name for a chip: the last part of the mount path, else the whole label.
fn short_label(d: &DiskInfo) -> String {
    d.mount.file_name().map_or_else(|| d.label(), |n| n.to_string_lossy().into_owned())
}

/// A tooltip bubble holding `text`.
pub(super) fn tip<'a>(s: Skin, text: String) -> Element<'a, Msg> {
    container(iced::widget::text(text).font(s.font).size(12).color(s.text))
        .padding([4.0, 8.0])
        .style(skin::card(s, None))
        .into()
}

impl App {
    /// The output folders in use, each labelled by what uses it.
    fn disk_folders(&self) -> Vec<(String, PathBuf)> {
        let global = &self.settings.default_output_dir;
        let mut folders = vec![("Global".to_string(), PathBuf::from(layout::base_dir("", global)))];
        for site in &self.settings.sites {
            folders.push((site.name.clone(), PathBuf::from(layout::base_dir(&site.recording.output_dir, global))));
        }
        for site in &self.posts.board.cfg.sites {
            folders.push((format!("Posts: {}", site.name), site.output_folder(global)));
        }
        folders
    }

    /// Starts a background refresh when the folders changed or the numbers are old.
    pub(super) fn disks_tick(&mut self) -> Task<Msg> {
        let stale = self.now.saturating_sub(self.disk_panel.at) >= REFRESH_SECS;
        if self.disk_panel.busy || !(self.disk_panel.dirty || stale) {
            return Task::none();
        }
        self.disk_panel.busy = true;
        self.disk_panel.dirty = false;
        self.disk_panel.at = self.now;
        let (folders, extras) = (self.disk_folders(), self.disk_panel.extra_drives.clone());
        Task::perform(
            async move { tokio::task::spawn_blocking(move || disks::snapshot(&folders, &extras)).await.unwrap_or_default() },
            |v| Msg::Disk(DiskMsg::DisksRefreshed(v)),
        )
    }

    /// One header chip per connected drive, in list order; `None` when there are none.
    pub(super) fn disk_chips(&self, s: Skin) -> Option<Element<'_, Msg>> {
        let shown: Vec<&DiskInfo> = self.disk_panel.snapshot.disks.iter().filter(|d| d.present).collect();
        if shown.is_empty() {
            return None;
        }
        let mut chips = Row::new().spacing(6).align_y(Alignment::Center);
        for d in shown.iter().take(HEADER_MAX) {
            chips = chips.push(self.disk_chip(s, d));
        }
        if shown.len() > HEADER_MAX {
            let rest = &shown[HEADER_MAX..];
            let color = if rest.iter().any(|d| d.is_low()) { s.warn } else { s.muted };
            let lines: Vec<String> = rest.iter().map(|d| format!("{}: {}", d.label(), disks::free_text(d.total, d.free))).collect();
            chips = chips.push(tooltip(chip(s, format!("+{}", rest.len()), color), tip(s, lines.join("\n")), tooltip::Position::Bottom));
        }
        Some(chips.into())
    }

    fn disk_chip(&self, s: Skin, d: &DiskInfo) -> Element<'_, Msg> {
        let free = disks::free_text(d.total, d.free);
        let color = if d.is_low() { s.warn } else { s.muted };
        let mut lines = vec![d.label(), format!("{} free of {} ({:.0}%)", disks::format_size(d.free), disks::format_size(d.total), d.free_percent())];
        if d.is_low() {
            lines.push("Low on space".to_string());
        }
        if !d.used_by.is_empty() {
            lines.push(format!("Used by: {}", d.used_by.join(", ")));
        }
        tooltip(chip(s, format!("{} {free}", short_label(d)), color), tip(s, lines.join("\n")), tooltip::Position::Bottom).into()
    }

    /// The Settings > General card listing the tracked drives and the list for adding more.
    pub(super) fn drives_card(&self, s: Skin) -> Element<'_, Msg> {
        let mut col = column![
            self.section_title(s, "DISK SPACE"),
            muted(&s, "Drives holding your output folders are tracked automatically and shown in the header and in notifications."),
            row![
                toggler(self.disk_panel.limits.show_percent).label("Show percentage").on_toggle(|v| Msg::Disk(DiskMsg::DiskShowPercent(v))).text_size(12),
                toggler(self.disk_panel.limits.show_free).label("Show free").on_toggle(|v| Msg::Disk(DiskMsg::DiskShowFree(v))).text_size(12),
            ]
            .spacing(24),
            self.low_limits_row(s),
        ]
        .spacing(8);
        if self.disk_panel.snapshot.disks.is_empty() {
            col = col.push(muted(&s, "No drives found for the output folders."));
        }
        let last = self.disk_panel.snapshot.disks.len().saturating_sub(1);
        for (i, d) in self.disk_panel.snapshot.disks.iter().enumerate() {
            col = col.push(self.drive_row(s, d, i, last));
        }
        let choices: Vec<DriveChoice> = self
            .disk_panel.snapshot
            .others
            .iter()
            .map(|d| DriveChoice { mount: d.mount.clone(), text: format!("{}  ({} free)", d.label(), disks::format_size(d.free)) })
            .collect();
        if !choices.is_empty() {
            col = col.push(
                pick_list(choices, None::<DriveChoice>, |c: DriveChoice| Msg::Disk(DiskMsg::AddDrive(c.mount)))
                    .placeholder("Add a drive...")
                    .padding(8),
            );
        }
        card_box(s, col)
    }

    /// The inputs for the "Low" thresholds.
    fn low_limits_row(&self, s: Skin) -> Element<'_, Msg> {
        let pct_hint = disks::DEFAULT_LOW_PERCENT.to_string();
        let gb_hint = disks::DEFAULT_LOW_GB.to_string();
        row![
            muted(&s, "Mark a drive low below"),
            text_input(&pct_hint, &self.disk_panel.low_percent_text).on_input(|v| Msg::Disk(DiskMsg::DiskLowPercent(v))).padding(5).size(13).width(Length::Fixed(70.0)).style(skin::input(s)),
            muted(&s, "% free or"),
            text_input(&gb_hint, &self.disk_panel.low_gb_text).on_input(|v| Msg::Disk(DiskMsg::DiskLowGb(v))).padding(5).size(13).width(Length::Fixed(70.0)).style(skin::input(s)),
            muted(&s, "GB free"),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    }

    fn drive_row(&self, s: Skin, d: &DiskInfo, i: usize, last: usize) -> Element<'_, Msg> {
        let detail = if d.present {
            format!("{} free of {} ({:.0}% free)", disks::format_size(d.free), disks::format_size(d.total), d.free_percent())
        } else {
            "Not connected".to_string()
        };
        let color = if d.is_low() { s.warn } else { s.text };
        let who = if d.used_by.is_empty() { "Added manually".to_string() } else { format!("Used by {}", d.used_by.join(", ")) };
        let mut r = row![
            t(&s, d.label()).size(13).width(Length::Fixed(160.0)),
            iced::widget::text(detail).font(s.font).size(13).color(color).width(Length::Fixed(260.0)),
            muted(&s, who).width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let arrow = |label: &'static str, delta: isize, enabled: bool| {
            button(btn_label(&s, label).size(12))
                .on_press_maybe(enabled.then(|| Msg::Disk(DiskMsg::MoveDrive(d.mount.clone(), delta))))
                .padding([4.0, 8.0])
                .style(skin::btn(s, BtnKind::Ghost))
        };
        if d.extra {
            r = r.push(
                button(btn_label(&s, "Remove").size(12))
                    .on_press(Msg::Disk(DiskMsg::RemoveDrive(d.mount.clone())))
                    .padding([4.0, 10.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            );
        }
        r = r.push(arrow("\u{25B2}", -1, i > 0)).push(arrow("\u{25BC}", 1, i < last));
        r.into()
    }
}
