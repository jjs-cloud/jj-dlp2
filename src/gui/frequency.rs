//! The Check Frequency settings tab: every streamer and account in a compact grid, grouped by site.

use super::drives::tip;
use super::skin::{self, BtnKind, Skin};
use super::view::{btn_label, clip, muted, warn_text};
use super::{App, Msg, interval_text};
use crate::api::{CheckPriority, SiteId, StreamerId};
use crate::policy::PolicyCommand;
use crate::policy::posts::PostsCommand;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, Space, button, container, pick_list, responsive, row, scrollable, tooltip};
use iced::{Alignment, Element, Length, Size};
use std::collections::HashMap;

/// Height of one row of the grid.
const ROW_H: f32 = 19.0;
/// Narrowest a column may be before rows overflow into scrolling instead of another column.
const MIN_COL_W: f32 = 164.0;
/// Widest a column grows when there are few rows.
const MAX_COL_W: f32 = 270.0;
/// Width of the frequency dropdown.
const PICK_W: f32 = 82.0;
const COL_GAP: f32 = 8.0;
const TEXT_SIZE: f32 = 11.0;
/// Estimated width of one character of row text, used to cut long names.
const CHAR_W: f32 = 6.4;
/// Width kept free on the right for the scrollbar.
const SCROLLBAR_W: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrequencySort {
    #[default]
    Name,
    Frequency,
    Added,
}

/// One row of the tab: a livestream streamer or a Posts account.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FrequencyKey {
    Streamer(StreamerId),
    Account(SiteId, String),
}

#[derive(Debug, Clone)]
pub enum FrequencyMsg {
    Sort(FrequencySort),
    Set(FrequencyKey, CheckPriority),
    Save,
    Revert,
}

/// The tab's sort order and unsaved dropdown choices; neither is saved to disk.
#[derive(Default)]
pub struct FrequencyState {
    sort: FrequencySort,
    reversed: bool,
    draft: HashMap<FrequencyKey, CheckPriority>,
}

struct Item {
    key: FrequencyKey,
    name: String,
    saved: CheckPriority,
    /// Position in the order things were added, within its group.
    added: u64,
}

struct Group {
    title: String,
    /// The site's interval for each frequency, shown when the header is hovered.
    intervals: String,
    items: Vec<Item>,
}

#[derive(Clone, Copy)]
enum Cell {
    Header { group: usize, continued: bool },
    Item { group: usize, item: usize },
}

fn send(m: FrequencyMsg) -> Msg {
    Msg::Frequency(m)
}

fn interval_lines(interval_for: impl Fn(CheckPriority) -> u64) -> String {
    CheckPriority::ALL.map(|p| format!("{p}: every {}", interval_text(interval_for(p)))).join("\n")
}

/// Splits the groups into columns of at most `per_col` rows; a group that continues gets its header again.
fn flow(groups: &[Group], per_col: usize) -> Vec<Vec<Cell>> {
    let mut cols: Vec<Vec<Cell>> = vec![Vec::new()];
    for (g, group) in groups.iter().enumerate() {
        // A header is never left alone at the bottom of a column.
        if cols.last().is_some_and(|c| !c.is_empty() && c.len() + 2 > per_col) {
            cols.push(Vec::new());
        }
        if let Some(col) = cols.last_mut() {
            col.push(Cell::Header { group: g, continued: false });
        }
        for i in 0..group.items.len() {
            if cols.last().is_some_and(|c| c.len() >= per_col) {
                cols.push(vec![Cell::Header { group: g, continued: true }]);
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
            FrequencyKey::Account(site, name) => self.posts.cfg.site(*site).and_then(|s| s.accounts.iter().find(|a| a.name == *name)).map(|a| a.priority),
        }
    }

    /// Choices that differ from what is saved, leaving out rows that no longer exist.
    fn frequency_changes(&self) -> Vec<(FrequencyKey, CheckPriority)> {
        self.frequency
            .draft
            .iter()
            .filter(|(key, p)| self.saved_frequency(key).is_some_and(|saved| saved != **p))
            .map(|(key, p)| (key.clone(), *p))
            .collect()
    }

    pub(super) fn frequency_update(&mut self, m: FrequencyMsg) -> iced::Task<Msg> {
        match m {
            FrequencyMsg::Sort(sort) => {
                let st = &mut self.frequency;
                st.reversed = st.sort == sort && !st.reversed;
                st.sort = sort;
            }
            FrequencyMsg::Set(key, p) => {
                if self.saved_frequency(&key) == Some(p) {
                    self.frequency.draft.remove(&key);
                } else {
                    self.frequency.draft.insert(key, p);
                }
            }
            FrequencyMsg::Revert => self.frequency.draft.clear(),
            FrequencyMsg::Save => self.save_frequencies(),
        }
        iced::Task::none()
    }

    /// Sends every changed row in one command per kind, and keeps open settings drafts in step.
    fn save_frequencies(&mut self) {
        let mut streamers = Vec::new();
        let mut accounts = Vec::new();
        for (key, p) in self.frequency_changes() {
            match key {
                FrequencyKey::Streamer(id) => {
                    if let Some(d) = self.streamer_drafts.get_mut(&id) {
                        d.priority = p;
                    }
                    streamers.push((id, p));
                }
                FrequencyKey::Account(site, name) => {
                    if let Some(d) = self.posts.account_drafts.get_mut(&(site, name.clone())) {
                        d.priority = p;
                    }
                    accounts.push((site, name, p));
                }
            }
        }
        self.frequency.draft.clear();
        if !streamers.is_empty() {
            self.client.send(PolicyCommand::SetStreamerPriorities(streamers));
        }
        if !accounts.is_empty() {
            self.client.send(PolicyCommand::Posts(PostsCommand::SetAccountPriorities(accounts)));
        }
    }

    /// Livestream sites then Posts sites, each with its rows in the chosen order; sites with no rows are left out.
    fn frequency_groups(&self) -> Vec<Group> {
        let mut groups = Vec::new();
        for site in &self.settings.sites {
            let items: Vec<Item> = self
                .settings
                .streamers
                .iter()
                .filter(|s| s.site_id == site.id)
                .map(|s| Item { key: FrequencyKey::Streamer(s.id), name: s.name.clone(), saved: s.options.priority, added: s.id })
                .collect();
            if !items.is_empty() {
                groups.push(Group { title: format!("{} streamers ({})", site.name, items.len()), intervals: interval_lines(|p| site.interval_for(p)), items });
            }
        }
        for site in &self.posts.cfg.sites {
            // Accounts are stored in the order they were added.
            let items: Vec<Item> = site
                .accounts
                .iter()
                .enumerate()
                .map(|(i, a)| Item { key: FrequencyKey::Account(site.id, a.name.clone()), name: a.name.clone(), saved: a.priority, added: i as u64 })
                .collect();
            if !items.is_empty() {
                groups.push(Group { title: format!("{} posts ({})", site.name, items.len()), intervals: interval_lines(|p| site.interval_for(p)), items });
            }
        }
        let FrequencyState { sort, reversed, .. } = self.frequency;
        for group in &mut groups {
            // Sorted by the saved frequency, so a row does not jump while it is being edited.
            group.items.sort_by(|a, b| {
                let by_name = || a.name.to_lowercase().cmp(&b.name.to_lowercase());
                let o = match sort {
                    FrequencySort::Name => by_name(),
                    FrequencySort::Frequency => a.saved.rank().cmp(&b.saved.rank()).then_with(by_name),
                    FrequencySort::Added => a.added.cmp(&b.added),
                };
                if reversed { o.reverse() } else { o }
            });
        }
        groups
    }

    pub(super) fn frequency_settings(&self, s: Skin) -> Element<'_, Msg> {
        let st = &self.frequency;
        let changes = self.frequency_changes().len();
        let dirty = changes > 0;
        let mut bar: Row<'_, Msg> = Row::new().spacing(8).align_y(Alignment::Center).push(muted(&s, "Sort by"));
        for (label, sort) in [("Name", FrequencySort::Name), ("Check frequency", FrequencySort::Frequency), ("Added", FrequencySort::Added)] {
            let on = st.sort == sort;
            let text = match (on, st.reversed) {
                (false, _) => label.to_string(),
                (true, false) => format!("{label} ▲"),
                (true, true) => format!("{label} ▼"),
            };
            bar = bar.push(
                button(btn_label(&s, text).size(12))
                    .on_press(send(FrequencyMsg::Sort(sort)))
                    .padding([4.0, 10.0])
                    .style(skin::btn(s, if on { BtnKind::Primary } else { BtnKind::Ghost })),
            );
        }
        bar = bar.push(Space::new().width(Length::Fill));
        if dirty {
            bar = bar.push(warn_text(&s, format!("⚠ {changes} unsaved")));
        }
        bar = bar
            .push(
                button(btn_label(&s, "Revert").size(12))
                    .on_press_maybe(dirty.then_some(send(FrequencyMsg::Revert)))
                    .padding([4.0, 12.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            )
            .push(
                button(btn_label(&s, "Save changes").size(12))
                    .on_press_maybe(dirty.then_some(send(FrequencyMsg::Save)))
                    .padding([4.0, 12.0])
                    .style(skin::btn(s, BtnKind::Primary)),
            );
        let grid = responsive(move |size| self.frequency_grid(s, size));
        Column::new().spacing(8).push(bar).push(grid).height(Length::Fill).into()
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
        // Repeated headers can spill into an extra column; lengthen the columns until they fit.
        while cols.len() > max_cols {
            per_col += 1;
            cols = flow(&groups, per_col);
        }
        let count = cols.len() as f32;
        let col_w = ((width - COL_GAP * (count - 1.0)) / count).min(MAX_COL_W);
        let name_chars = (((col_w - PICK_W - 6.0) / CHAR_W).floor() as usize).max(4);
        let title_chars = ((col_w / CHAR_W).floor() as usize).max(8);
        let mut grid: Row<'a, Msg> = Row::new().spacing(COL_GAP);
        for cells in cols {
            let mut column: Column<'a, Msg> = Column::new().width(col_w);
            for cell in cells {
                column = column.push(match cell {
                    Cell::Header { group, continued } => {
                        let g = &groups[group];
                        let title = if continued { format!("{} (cont.)", g.title) } else { g.title.clone() };
                        let label = iced::widget::text(clip(&title, title_chars)).font(s.font).size(TEXT_SIZE).color(s.accent2).wrapping(Wrapping::None);
                        let head = container(label).width(Length::Fill).height(ROW_H).align_y(Alignment::Center).clip(true);
                        Element::from(tooltip(head, tip(s, format!("{title}\n{}", g.intervals)), tooltip::Position::Bottom))
                    }
                    Cell::Item { group, item } => self.frequency_row(s, &groups[group].items[item], name_chars),
                });
            }
            grid = grid.push(column);
        }
        scrollable(grid).width(Length::Fill).height(Length::Fill).into()
    }

    fn frequency_row<'a>(&self, s: Skin, item: &Item, name_chars: usize) -> Element<'a, Msg> {
        let chosen = self.frequency.draft.get(&item.key).copied().unwrap_or(item.saved);
        // An edited row's name takes the warning color until it is saved.
        let color = if chosen != item.saved { s.warn } else { s.text };
        let clipped = item.name.chars().count() > name_chars;
        let shown = clip(&item.name, if clipped { name_chars - 1 } else { name_chars });
        let label = iced::widget::text(shown).font(s.font).size(TEXT_SIZE).color(color).wrapping(Wrapping::None);
        let mut name: Element<'a, Msg> = container(label).width(Length::Fill).clip(true).into();
        if clipped {
            name = tooltip(name, tip(s, item.name.clone()), tooltip::Position::Bottom).into();
        }
        let key = item.key.clone();
        let picker = pick_list(CheckPriority::ALL, Some(chosen), move |p| send(FrequencyMsg::Set(key.clone(), p)))
            .padding([1.0, 6.0])
            .text_size(TEXT_SIZE)
            .width(PICK_W);
        row![name, picker].spacing(6).height(ROW_H).align_y(Alignment::Center).into()
    }
}
