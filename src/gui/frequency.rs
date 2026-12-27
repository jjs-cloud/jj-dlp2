//! The Check Frequency settings tab: every streamer and account in a compact grid, grouped by site.

use super::drives::tip;
use super::skin::{self, Skin};
use super::view::{clip, fmt_ago, muted};
use super::{App, Msg, PriorityChoice, interval_text, short_priority_choices};
use crate::api::{CheckPriority, SiteId, StreamerId};
use crate::policy::PolicyCommand;
use crate::posts::PostsCommand;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, container, pick_list, responsive, row, scrollable, tooltip};
use iced::{Alignment, Element, Length, Size, Task};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Height of one row of the grid.
const ROW_H: f32 = 19.0;
/// Narrowest a column may be before rows overflow into scrolling instead of another column.
const MIN_COL_W: f32 = 200.0;
/// Widest a column grows when there are few rows.
const MAX_COL_W: f32 = 290.0;
/// Width of the frequency dropdown.
const PICK_W: f32 = 106.0;
const COL_GAP: f32 = 18.0;
const TEXT_SIZE: f32 = 11.0;
/// Estimated width of one character of row text, used to cut long names.
const CHAR_W: f32 = 6.4;
/// Space inside each row's outline, on the left and on the right.
const ROW_PAD: f32 = 3.0;
/// How long a changed row's outline takes to fade out.
const GLOW: Duration = Duration::from_millis(1500);
/// Width kept free on the right for the scrollbar.
const SCROLLBAR_W: f32 = 12.0;

/// One row of the tab: a livestream streamer or a Posts account.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FrequencyKey {
    Streamer(StreamerId),
    Account(SiteId, String),
}

#[derive(Debug, Clone)]
pub enum FrequencyMsg {
    Set(FrequencyKey, CheckPriority),
    /// Redraws the fading outlines.
    Fade,
}

/// The tab's own state; not saved to disk.
#[derive(Default)]
pub struct FrequencyState {
    /// When each recently changed row was changed, for its fading outline.
    changed: HashMap<FrequencyKey, Instant>,
}

impl FrequencyState {
    /// True while a changed row's outline still needs redrawing.
    pub(super) fn fading(&self) -> bool {
        !self.changed.is_empty()
    }
}

struct Item {
    key: FrequencyKey,
    name: String,
    priority: CheckPriority,
}

struct Group {
    title: String,
    /// The site's interval for each frequency, shown when the header is hovered.
    intervals: String,
    /// The dropdown entries of the site.
    choices: Vec<PriorityChoice>,
    items: Vec<Item>,
}

#[derive(Clone, Copy)]
enum Cell {
    Header { group: usize },
    Item { group: usize, item: usize },
}

fn send(m: FrequencyMsg) -> Msg {
    Msg::Frequency(m)
}

fn interval_lines(interval_for: impl Fn(CheckPriority) -> u64) -> String {
    CheckPriority::ALL.map(|p| format!("{p}: every {}", interval_text(interval_for(p)))).join("\n")
}

/// Splits the groups into columns of at most `per_col` rows; a group that continues gets no second header.
fn flow(groups: &[Group], per_col: usize) -> Vec<Vec<Cell>> {
    let mut cols: Vec<Vec<Cell>> = vec![Vec::new()];
    for (g, group) in groups.iter().enumerate() {
        // A header is never left alone at the bottom of a column.
        if cols.last().is_some_and(|c| !c.is_empty() && c.len() + 2 > per_col) {
            cols.push(Vec::new());
        }
        if let Some(col) = cols.last_mut() {
            col.push(Cell::Header { group: g });
        }
        for i in 0..group.items.len() {
            if cols.last().is_some_and(|c| c.len() >= per_col) {
                cols.push(Vec::new());
            }
            if let Some(col) = cols.last_mut() {
                col.push(Cell::Item { group: g, item: i });
            }
        }
    }
    cols
}

impl App {
    fn saved_frequency(&self, key: &FrequencyKey) -> Option<CheckPriority> {
        match key {
            FrequencyKey::Streamer(id) => self.settings.streamers.iter().find(|s| s.id == *id).map(|s| s.options.priority),
            FrequencyKey::Account(site, name) => self.posts.board.cfg.site(*site).and_then(|s| s.accounts.iter().find(|a| a.name == *name)).map(|a| a.priority),
        }
    }

    pub(super) fn frequency_update(&mut self, m: FrequencyMsg) -> Task<Msg> {
        match m {
            FrequencyMsg::Set(key, p) => self.set_frequency(key, p),
            FrequencyMsg::Fade => self.frequency.changed.retain(|_, at| at.elapsed() < GLOW),
        }
        Task::none()
    }

    /// Saves one row's new frequency at once, keeping an open settings draft in step.
    fn set_frequency(&mut self, key: FrequencyKey, priority: CheckPriority) {
        if self.saved_frequency(&key).is_none_or(|saved| saved == priority) {
            return;
        }
        self.frequency.changed.insert(key.clone(), Instant::now());
        match key {
            FrequencyKey::Streamer(id) => self.set_streamer_priority(id, priority),
            FrequencyKey::Account(site_id, name) => {
                let Some(tikwm) = self.posts.board.cfg.site(site_id).and_then(|s| s.accounts.iter().find(|a| a.name == name)).map(|a| a.tikwm) else { return };
                if let Some(d) = self.posts.account_drafts.get_mut(&(site_id, name.clone())) {
                    d.priority = priority;
                }
                self.client.send(PolicyCommand::Posts(PostsCommand::SetAccountSettings { site_id, name, priority, tikwm }));
            }
        }
    }

    /// Livestream sites then Posts sites, each with its rows Highest first, then by name; sites with no rows are left out.
    fn frequency_groups(&self) -> Vec<Group> {
        let mut groups = Vec::new();
        for site in &self.settings.sites {
            let items: Vec<Item> = self
                .settings
                .streamers
                .iter()
                .filter(|s| s.site_id == site.id)
                .map(|s| Item { key: FrequencyKey::Streamer(s.id), name: s.name.clone(), priority: s.options.priority })
                .collect();
            if !items.is_empty() {
                groups.push(Group { title: format!("{} (Livestreams) ({})", site.name, items.len()), intervals: interval_lines(|p| site.interval_for(p)), choices: short_priority_choices(|p| site.interval_for(p)), items });
            }
        }
        for site in &self.posts.board.cfg.sites {
            let items: Vec<Item> = site
                .accounts
                .iter()
                .map(|a| Item { key: FrequencyKey::Account(site.id, a.name.clone()), name: a.name.clone(), priority: a.priority })
                .collect();
            if !items.is_empty() {
                groups.push(Group { title: format!("{} (Posts) ({})", site.name, items.len()), intervals: interval_lines(|p| site.interval_for(p)), choices: short_priority_choices(|p| site.interval_for(p)), items });
            }
        }
        for group in &mut groups {
            group.items.sort_by_cached_key(|i| (i.priority.rank(), i.name.to_lowercase()));
        }
        groups
    }

    pub(super) fn frequency_settings(&self, s: Skin) -> Element<'_, Msg> {
        responsive(move |size| self.frequency_grid(s, size)).into()
    }

    /// The rows flowed into as many columns as fit, filling the height before adding a column.
    fn frequency_grid<'a>(&self, s: Skin, size: Size) -> Element<'a, Msg> {
        let groups = self.frequency_groups();
        if groups.is_empty() {
            return muted(&s, "No streamers or accounts yet.").into();
        }
        let width = (size.width - SCROLLBAR_W).max(MIN_COL_W);
        let max_cols = (((width + COL_GAP) / (MIN_COL_W + COL_GAP)).floor() as usize).max(1);
        let total: usize = groups.iter().map(|g| g.items.len() + 1).sum();
        let fit_rows = ((size.height / ROW_H).floor() as usize).max(2);
        let mut per_col = fit_rows.max(total.div_ceil(max_cols));
        let mut cols = flow(&groups, per_col);
        // Headers kept off the bottom of columns can spill into an extra column; lengthen the columns until they fit.
        while cols.len() > max_cols {
            per_col += 1;
            cols = flow(&groups, per_col);
        }
        let count = cols.len() as f32;
        let col_w = ((width - COL_GAP * (count - 1.0)) / count).min(MAX_COL_W);
        let name_chars = (((col_w - PICK_W - 6.0 - ROW_PAD * 2.0) / CHAR_W).floor() as usize).max(4);
        let title_chars = ((col_w / CHAR_W).floor() as usize).max(8);
        let mut grid: Row<'a, Msg> = Row::new().spacing(COL_GAP);
        for cells in cols {
            let mut column: Column<'a, Msg> = Column::new().width(col_w);
            for cell in cells {
                column = column.push(match cell {
                    Cell::Header { group } => {
                        let g = &groups[group];
                        let title = g.title.clone();
                        let label = iced::widget::text(clip(&title, title_chars)).font(s.font).size(TEXT_SIZE).color(s.accent2).wrapping(Wrapping::None);
                        let head = container(label).width(Length::Fill).height(ROW_H).align_y(Alignment::Center).clip(true);
                        Element::from(tooltip(head, tip(s, format!("{title}\n{}", g.intervals)), tooltip::Position::Bottom))
                    }
                    Cell::Item { group, item } => self.frequency_row(s, &groups[group], &groups[group].items[item], name_chars),
                });
            }
            grid = grid.push(column);
        }
        scrollable(grid).width(Length::Fill).height(Length::Fill).into()
    }

    /// How long ago a streamer was last live, such as `3d ago`, or `live`; `None` for accounts and streamers never seen live.
    fn frequency_last_live(&self, key: &FrequencyKey) -> Option<(String, bool)> {
        let FrequencyKey::Streamer(id) = key else { return None };
        if self.board.statuses.get(id).is_some_and(|x| x.live) {
            return Some(("live".to_string(), true));
        }
        let ago = fmt_ago(self.now.saturating_sub(*self.board.last_live.get(id)?));
        Some((ago, false))
    }

    /// Strength of a changed row's outline, from 1 down to 0; steady while animations are off.
    fn frequency_glow(&self, key: &FrequencyKey) -> Option<f32> {
        let elapsed = self.frequency.changed.get(key)?.elapsed();
        (elapsed < GLOW).then(|| if self.animations_active() { 1.0 - elapsed.as_secs_f32() / GLOW.as_secs_f32() } else { 1.0 })
    }

    fn frequency_row<'a>(&self, s: Skin, group: &Group, item: &Item, name_chars: usize) -> Element<'a, Msg> {
        let small = move |v: String, color: iced::Color| iced::widget::text(v).font(s.font).size(TEXT_SIZE).color(color).wrapping(Wrapping::None);
        let last = self.frequency_last_live(&item.key);
        // The name gives up room to the time after it, so the time is never cut off.
        let suffix = last.map(|(ago, live)| (format!(" · {ago}"), if live { s.live } else { s.muted }));
        let room = name_chars.saturating_sub(suffix.as_ref().map_or(0, |(t, _)| t.chars().count())).max(3);
        let clipped = item.name.chars().count() > room;
        let shown = clip(&item.name, if clipped { room - 1 } else { room });
        let mut label: Row<'a, Msg> = Row::new().push(small(shown, s.text));
        if let Some((time, color)) = suffix {
            label = label.push(small(time, color));
        }
        let mut name: Element<'a, Msg> = container(label).width(Length::Fill).clip(true).into();
        if clipped {
            name = tooltip(name, tip(s, item.name.clone()), tooltip::Position::Bottom).into();
        }
        let key = item.key.clone();
        let selected = group.choices.iter().find(|c| c.priority == item.priority).cloned();
        let picker = pick_list(group.choices.clone(), selected, move |c: PriorityChoice| send(FrequencyMsg::Set(key.clone(), c.priority)))
            .padding([0.0, 6.0])
            .text_size(TEXT_SIZE)
            .width(PICK_W);
        let glow = self.frequency_glow(&item.key);
        container(row![name, picker].spacing(6).align_y(Alignment::Center))
            .padding([0.0, ROW_PAD])
            .height(ROW_H)
            .align_y(Alignment::Center)
            .style(skin::fading_outline(s, glow))
            .into()
    }
}
