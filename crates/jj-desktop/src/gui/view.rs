//! View functions for every screen.

use super::logcolor::{self, WordList};
use super::logs::LogsMsg;
use super::skin::{self, BtnKind, Skin, ThemeKind};
use super::{
    App, DraftField, Msg, NEW_SITE_ID, OutputLog, PickerTarget, SITE_SWATCHES, ScheduleIssue, SettingsTab, SiteDraft, SiteOption, SiteSel, SiteSelOption, StreamerDraft,
    LogTab, PriorityChoice, StreamerField, Tab, UpdateStage, interval_short, priority_choices, prefs,
};
use crate::api::*;
use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use crate::layout;
use crate::policy::{WarningChip, Warnings};
use iced::widget::text::{IntoFragment, Wrapping};
use iced::widget::{
    Column, Row, Space, Text, button, column, container, mouse_area, opaque, pick_list, row, scrollable, slider, stack,
    text_input, toggler, tooltip,
};
use iced::{Alignment, Color, Element, Length};
use iced_aw::date_picker::Date;
use iced_aw::DatePicker;

mod compact;
mod frame;
mod livestreams;
mod log_tab;
mod processes;
mod row_state;
mod settings_tab;
mod site_editor;
mod streamer_window;

const DAY_NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

pub(super) fn t<'a>(s: &Skin, v: impl IntoFragment<'a>) -> Text<'a> {
    iced::widget::text(v).font(s.font).color(s.text)
}

/// Width of the "Add streamer" button.
const STREAMER_BTN_W: f32 = 130.0;

/// Button label that inherits the button style's text colour.
pub(super) fn btn_label<'a>(s: &Skin, v: impl IntoFragment<'a>) -> Text<'a> {
    iced::widget::text(v).font(s.font)
}

/// Whether any streamer setting differs from inheriting the site's, or a timing option is on.
fn streamer_has_overrides(o: &StreamerOptions) -> bool {
    o.folder_layout.is_some()
        || o.notify.is_some()
        || o.auto_suffix.is_some()
        || o.upgrade_quality.is_some()
        || o.quick_check.is_some()
        || o.split.is_some()
        || o.intro_delay_enabled
        || o.schedule.enabled
        || o.pause_checking
        || !o.recorder_args.trim().is_empty()
}

pub(super) fn muted<'a>(s: &Skin, v: impl IntoFragment<'a>) -> Text<'a> {
    iced::widget::text(v).font(s.font).color(s.muted).size(12)
}

pub(super) fn chip<'a>(s: Skin, label: impl IntoFragment<'a>, color: Color) -> Element<'a, Msg> {
    container(iced::widget::text(label).font(s.font).size(11).color(color))
        .padding([3.0, 10.0])
        .style(skin::chip(s, color))
        .into()
}

/// The REC/RECORDING chip; clicking opens the file when one is confirmed.
fn rec_chip<'a>(s: Skin, label: &'static str, size: f32, pad: [f32; 2], open: Option<RecorderId>) -> Element<'a, Msg> {
    let text = iced::widget::text(label).font(s.font).size(size).color(s.accent);
    match open {
        Some(id) => button(text)
            .on_press(Msg::OpenRecording(id))
            .padding(pad)
            .style(skin::chip_btn(s, s.accent))
            .into(),
        None => container(text).padding(pad).style(skin::chip(s, s.accent)).into(),
    }
}

/// A glowing warning chip; clicking dismisses that warning for the streamer.
fn warn_chip<'a>(s: Skin, label: impl IntoFragment<'a>, color: Color, size: f32, pad: [f32; 2], id: StreamerId, kind: WarningChip) -> Element<'a, Msg> {
    button(iced::widget::text(label).font(s.font).size(size).color(color))
        .on_press(Msg::DismissWarning(id, kind))
        .padding(pad)
        .style(skin::chip_btn(s, color))
        .into()
}

fn dot<'a>(s: Skin, color: Color, glow: f32) -> Element<'a, Msg> {
    let _ = s;
    container(Space::new().width(10).height(10))
        .style(skin::dot(color, glow))
        .into()
}

fn fmt_mem(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else {
        format!("{mb:.1} MB")
    }
}

fn fmt_dur(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, (secs / 60) % 60, secs % 60);
    if h > 0 {
        format!("{h}h {m:02}m {s:02}s")
    } else if m > 0 {
        format!("{m}m {s:02}s")
    } else {
        format!("{s}s")
    }
}

/// Largest whole unit of an elapsed time, e.g. `5m ago`, `3h ago`, `2d ago`.
pub(super) fn fmt_ago(secs: u64) -> String {
    match secs {
        0..=59 => "<1m ago".to_string(),
        60..=3599 => format!("{}m ago", secs / 60),
        3600..=86399 => format!("{}h ago", secs / 3600),
        _ => format!("{}d ago", secs / 86400),
    }
}

/// Splits a URL into the part before its domain, the domain, and the rest.
fn split_url_host(url: &str) -> (String, String, String) {
    let start = url.find("://").map_or(0, |i| i + 3);
    let end = url[start..].find(['/', '?', '#']).map_or(url.len(), |i| start + i);
    (url[..start].to_string(), url[start..end].to_string(), url[end..].to_string())
}

/// Sort-direction icon: an arrow beside horizontal lines, longest at the top for ascending.
pub(super) fn sort_dir_icon<'a>(s: Skin, asc: bool) -> Element<'a, Msg> {
    let bar = move |w: f32| -> Element<'static, Msg> {
        container(Space::new())
            .width(w)
            .height(2.0)
            .style(move |_| container::Style { background: Some(s.text.into()), ..Default::default() })
            .into()
    };
    let widths = if asc { [14.0, 10.0, 6.0] } else { [6.0, 10.0, 14.0] };
    let bars = column![bar(widths[0]), bar(widths[1]), bar(widths[2])].spacing(2);
    row![iced::widget::text(if asc { "▲" } else { "▼" }).font(s.font).size(10).color(s.text), bars]
        .spacing(4)
        .align_y(Alignment::Center)
        .into()
}

pub(super) fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push('…');
        out
    }
}

const ROW_GAP: f32 = 2.0;
const ROW_FLOOR: f32 = 15.0;
const ROW_CEIL: f32 = 34.0;
const COMPACT_CHROME_H: f32 = 200.0;
const COMPACT_SLACK_H: f32 = 16.0;
/// Height of the add-streamer bar under the compact list, with its gap.
const ADD_BAR_H: f32 = 48.0;
const COLUMN_FRAME: f32 = 1.0;
const COLUMN_GAP: f32 = 14.0;
const SITE_CLIP_CHARS: usize = 12;
const SITE_CHAR_W: f32 = 0.6;
const PW_SITE: u32 = 104;
const PW_STATE: u32 = 170;
const PW_OPEN: u32 = 56;
const PW_UP: u32 = 80;
const PW_YT: u32 = 140;
const PW_FF: u32 = 140;
const PW_OTHER: u32 = 140;

/// Sizes of one compact row, interpolated from its height; the site column fits the longest site chip and the name column takes the remaining width.
#[derive(Clone, Copy)]
struct RowMetrics {
    row_h: f32,
    name: f32,
    info: f32,
    chip: f32,
    chip_pad_v: f32,
    chip_pad_h: f32,
    dot: f32,
    toggler: f32,
    site_w: f32,
    spacing: f32,
    pad_h: f32,
}

impl RowMetrics {
    fn new(row_h: f32, site_chars: usize, pad_trim: f32) -> RowMetrics {
        let t = ((row_h - ROW_FLOOR) / (ROW_CEIL - ROW_FLOOR)).max(0.0);
        let at = |floor: f32, ceil: f32| floor + (ceil - floor) * t;
        let text = |floor: f32, ceil: f32| (at(floor, ceil) * 2.0).round() / 2.0;
        let name = text(11.0, 16.0);
        let chip = text(9.0, 11.0);
        let chip_pad_h = at(6.0, 10.0);
        RowMetrics {
            row_h,
            name,
            info: text(10.0, 12.0),
            chip,
            chip_pad_v: at(0.0, 4.0),
            chip_pad_h,
            dot: at(7.0, 10.0).round(),
            toggler: at(12.0, 18.0).round(),
            site_w: (site_chars as f32 * chip * SITE_CHAR_W + 2.0 * chip_pad_h).ceil() + 2.0,
            spacing: at(8.0, 12.0),
            pad_h: at(6.0, 12.0) - pad_trim,
        }
    }
}

fn mini_dot<'a>(m: RowMetrics, color: Color, glow: f32) -> Element<'a, Msg> {
    container(Space::new().width(m.dot).height(m.dot))
        .style(skin::dot(color, glow * 0.5))
        .into()
}

fn mini_chip<'a>(
    s: Skin,
    m: RowMetrics,
    label: impl IntoFragment<'a>,
    color: Color,
) -> Element<'a, Msg> {
    container(
        iced::widget::text(label)
            .font(s.font)
            .size(m.chip)
            .color(color),
    )
    .padding([m.chip_pad_v, m.chip_pad_h])
    .style(skin::chip(s, color))
    .into()
}

/// The compact-row site chip; clicking opens the streamer's URL in the browser.
fn site_chip_btn<'a>(s: Skin, m: RowMetrics, label: impl IntoFragment<'a>, color: Color, url: String) -> Element<'a, Msg> {
    button(iced::widget::text(label).font(s.font).size(m.chip).color(color))
        .on_press(Msg::OpenUrl(url))
        .padding([m.chip_pad_v, m.chip_pad_h])
        .style(skin::chip_btn_flat(s, color))
        .into()
}

fn compact_chips<'a>(
    s: Skin,
    m: RowMetrics,
    st: &Streamer,
    paused: bool,
    status: StreamerStatus,
    stalls: u32,
    restarts: u32,
    warns: Warnings,
    open: Option<RecorderId>,
) -> Row<'a, Msg> {
    let mut chips: Row<'a, Msg> = Row::new()
        .spacing(m.spacing / 2.0)
        .align_y(Alignment::Center);
    if status.recording && st.enabled {
        chips = chips.push(rec_chip(s, "REC", m.chip, [m.chip_pad_v, m.chip_pad_h], open));
    }
    if stalls > 0 {
        chips = chips.push(warn_chip(s, format!("STALLED {stalls}×"), s.danger, m.chip, [m.chip_pad_v, m.chip_pad_h], st.id, WarningChip::Stalled));
    }
    if paused {
        chips = chips.push(mini_chip(s, m, "PAUSED", s.warn));
    }
    if st.options.schedule.enabled {
        chips = chips.push(mini_chip(s, m, "SCH", s.muted));
    }
    if status.live && !(status.recording && st.enabled) {
        chips = chips.push(mini_chip(s, m, "LIVE", s.live));
    }
    if restarts > 0 {
        chips = chips.push(warn_chip(s, format!("RESTARTED {restarts}×"), s.warn, m.chip, [m.chip_pad_v, m.chip_pad_h], st.id, WarningChip::Restarted));
    }
    if warns.interrupts > 0 {
        chips = chips.push(warn_chip(s, format!("INTERRUPT {}×", warns.interrupts), s.warn, m.chip, [m.chip_pad_v, m.chip_pad_h], st.id, WarningChip::Interrupt));
    }
    if warns.errors > 0 {
        chips = chips.push(warn_chip(s, format!("ERROR {}×", warns.errors), s.warn, m.chip, [m.chip_pad_v, m.chip_pad_h], st.id, WarningChip::Error));
    }
    if st.options.log_stdout || st.options.log_stderr {
        chips = chips.push(mini_chip(s, m, "LOG", s.muted));
    }
    chips
}

/// Total CPU and memory across every process of one recording.
fn proc_totals(p: &ProcessInfo) -> (f32, u64) {
    let mut cpu = 0.0_f32;
    let mut mem = 0_u64;
    let mut add = |x: &ProcSample| {
        cpu += x.cpu_percent;
        mem += x.mem_bytes;
    };
    if p.has_bootloader {
        if let Some(r) = &p.root {
            add(r);
        }
    }
    let ytdlp = p.ytdlp.as_ref().or(if p.has_bootloader {
        None
    } else {
        p.root.as_ref()
    });
    if let Some(y) = ytdlp {
        add(y);
    }
    for f in p.ffmpeg.iter().chain(&p.other) {
        add(f);
    }
    (cpu, mem)
}

impl App {
    pub(super) fn view(&self) -> Element<'_, Msg> {
        let label = match self.tab {
            Tab::Livestreams => "gui.view[livestreams]",
            Tab::Posts => "gui.view[posts]",
            Tab::Processes => "gui.view[processes]",
            Tab::Files => "gui.view[files]",
            Tab::Settings => "gui.view[settings]",
            Tab::Log => "gui.view[log]",
        };
        let _t = crate::perf::timer(label, 30);
        let _p = crate::perf::view_phase(label);
        crate::perf::count("gui.view");
        self.view_inner()
    }

    fn view_inner(&self) -> Element<'_, Msg> {
        let s = self.skin();
        let body: Element<'_, Msg> = match self.tab {
            Tab::Livestreams => self.monitor(s),
            Tab::Posts => self.posts_view(s),
            Tab::Processes => self.processes(s),
            Tab::Files => self.files_view(s),
            Tab::Settings => self.settings_tab(s),
            Tab::Log => self.log_tab(s),
        };
        let mut page = Column::new().spacing(14).push(self.header(s));
        if let Some(banner) = self.config_banner(s) {
            page = page.push(banner);
        }
        if let Some(banner) = self.update_banner(s) {
            page = page.push(banner);
        }
        let base: Element<'_, Msg> = container(page.push(self.tabs(s)).push(body))
            .padding(18)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(skin::app_bg(s))
            .into();
        let popup: Element<'_, Msg> = if self.updates.changelog_open {
            self.changelog_window(s)
        } else if let Some(id) = self.streamer_form.streamer_settings {
            self.streamer_settings_window(s, id)
        } else if let Some(id) = self.streamer_form.priority_menu {
            self.priority_menu_window(s, id)
        } else if let Some(key) = &self.posts.account_settings {
            self.account_settings_window(s, key)
        } else if !self.notices.is_empty() && !self.setup_dismissed && matches!(self.tab, Tab::Livestreams | Tab::Posts) {
            self.setup_window(s)
        } else {
            Space::new().into()
        };
        stack([base, popup]).into()
    }

    pub(super) fn section_title<'a>(&self, s: Skin, label: &'a str) -> Element<'a, Msg> {
        iced::widget::text(label)
            .font(s.font)
            .size(13)
            .color(s.accent2)
            .into()
    }
}

/// Shown when the checker arguments cannot tell the app how to read yt-dlp's output.
const CHECKER_FLAG_WARNING: &str = "Add --dump-json or --simulate: otherwise no live streams can be detected.";

/// Shown when an absolute `--output` path stops the subfolder setting from applying.
/// The streamer's own recorder arguments when set, else the site's.
fn recorder_hint_or_own<'a>(site: Option<&'a Site>, own: &'a str) -> Option<&'a str> {
    let own = own.trim();
    if own.is_empty() { site.map(|x| x.recorder_or_default()) } else { Some(own) }
}

const ABSOLUTE_TEMPLATE_WARNING: &str = "The recorder arguments use an absolute --output path, so subfolders are not applied.";

pub(super) fn warn_text<'a>(s: &Skin, v: impl IntoFragment<'a>) -> Text<'a> {
    iced::widget::text(v).font(s.font).size(12).color(s.warn)
}

/// One entry in a streamer's subfolder dropdown: a layout, or `None` to inherit the site's.
#[derive(Clone, PartialEq)]
struct LayoutChoice {
    value: Option<FolderLayout>,
    label: String,
}

impl std::fmt::Display for LayoutChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// One entry in a streamer's notification dropdown: on, off, or `None` to inherit the site's.
#[derive(Clone, PartialEq)]
struct NotifyChoice {
    value: Option<bool>,
    label: String,
}

impl std::fmt::Display for NotifyChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

fn on_off(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

/// True when the recorder arguments contain a `--no-part` token.
fn has_no_part(args: &str) -> bool {
    args.split_whitespace().any(|t| t == "--no-part")
}

/// Wraps content in the standard settings card.
pub(super) fn card_box<'a>(s: Skin, content: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(content)
        .padding(14)
        .width(Length::Fill)
        .style(skin::card(s, None))
        .into()
}
