//! Priority tab state: an unsaved copy of the priority order, always-record flags and recording limit.

use super::{Msg, Reply};
use crate::api::{Settings, StreamerId};
use crate::policy::PolicyCommand;
use iced::Task;
use iced::widget::scrollable::{AbsoluteOffset, Viewport};
use std::collections::HashSet;

/// Height of one priority row and the gap between rows.
pub const ROW_H: f32 = 26.0;
pub const ROW_GAP: f32 = 3.0;

/// Scrollable id of the priority list.
pub fn scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("priority-scroll")
}

/// The unsaved priority edits.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PriorityDraft {
    pub order: Vec<StreamerId>,
    pub always: HashSet<StreamerId>,
    pub max: String,
}

impl PriorityDraft {
    pub fn from_settings(s: &Settings) -> Self {
        Self {
            order: s.streamers.iter().map(|st| st.id).collect(),
            always: s.streamers.iter().filter(|st| st.options.always_record).map(|st| st.id).collect(),
            max: s.max_recordings.map(|m| m.to_string()).unwrap_or_default(),
        }
    }

    /// The recording limit typed in; empty, zero or invalid means unlimited.
    pub fn max_value(&self) -> Option<u32> {
        self.max.trim().parse().ok().filter(|m| *m > 0)
    }

    /// True when the draft differs from the saved settings.
    pub fn dirty(&self, saved: &Settings) -> bool {
        let base = Self::from_settings(saved);
        self.order != base.order || self.always != base.always || self.max_value() != saved.max_recordings
    }

    /// Keeps these edits but drops removed streamers and appends new ones at the bottom.
    fn merged(&self, saved: &Settings) -> Self {
        let base = Self::from_settings(saved);
        let mut order: Vec<StreamerId> = self.order.iter().copied().filter(|id| base.order.contains(id)).collect();
        let added: Vec<StreamerId> = base.order.iter().copied().filter(|id| !order.contains(id)).collect();
        let always = self.always.iter().copied().filter(|id| order.contains(id)).chain(added.iter().copied().filter(|id| base.always.contains(id))).collect();
        order.extend(added);
        Self { order, always, max: self.max.clone() }
    }

    fn move_by(&mut self, id: StreamerId, delta: isize) {
        let Some(i) = self.order.iter().position(|x| *x == id) else { return };
        let Some(j) = i.checked_add_signed(delta).filter(|j| *j < self.order.len()) else { return };
        self.order.swap(i, j);
    }

    fn set_always(&mut self, id: StreamerId, on: bool) {
        if !on {
            self.always.remove(&id);
            return;
        }
        self.always.insert(id);
        if let Some(i) = self.order.iter().position(|x| *x == id) {
            self.order.remove(i);
            self.order.insert(0, id);
        }
    }
}

#[derive(Debug, Default)]
pub struct PriorityState {
    pub draft: PriorityDraft,
    pub selected: Option<StreamerId>,
    /// Scroll offset and height of the list as last reported.
    scroll_y: f32,
    view_h: f32,
}

#[derive(Debug, Clone)]
pub enum PriorityMsg {
    Select(StreamerId),
    MoveUp,
    MoveDown,
    ToggleAlways(StreamerId, bool),
    MaxEdit(String),
    Save,
    Revert,
    Scrolled(Viewport),
}

impl PriorityState {
    /// Handles an edit or a button. `saved` is the settings as stored; `window_h` estimates the
    /// height of the list until it has reported its own.
    pub(super) fn update(&mut self, m: PriorityMsg, saved: &Settings, window_h: f32) -> Reply {
        match m {
            PriorityMsg::Select(id) => self.selected = Some(id),
            PriorityMsg::MoveUp => return Reply::task(self.move_selected(-1, window_h)),
            PriorityMsg::MoveDown => return Reply::task(self.move_selected(1, window_h)),
            PriorityMsg::ToggleAlways(id, on) => self.draft.set_always(id, on),
            PriorityMsg::MaxEdit(v) => self.draft.max = v.chars().filter(char::is_ascii_digit).collect(),
            PriorityMsg::Save => {
                let d = &self.draft;
                return Reply::send(PolicyCommand::SetPriority { order: d.order.clone(), always: d.always.clone(), max: d.max_value() });
            }
            PriorityMsg::Revert => self.draft = PriorityDraft::from_settings(saved),
            PriorityMsg::Scrolled(v) => {
                self.scroll_y = v.absolute_offset().y;
                self.view_h = v.bounds().height;
            }
        }
        Reply::none()
    }

    /// Moves the selected row and scrolls so it stays visible.
    fn move_selected(&mut self, delta: isize, window_h: f32) -> Task<Msg> {
        if let Some(id) = self.selected {
            self.draft.move_by(id, delta);
        }
        self.reveal(window_h)
    }

    /// Scrolls the list so the selected row is inside the visible part.
    fn reveal(&mut self, window_h: f32) -> Task<Msg> {
        let Some(i) = self.selected.and_then(|id| self.draft.order.iter().position(|x| *x == id)) else { return Task::none() };
        let h = if self.view_h > 0.0 { self.view_h } else { (window_h - 420.0).max(ROW_H * 4.0) };
        let (top, off) = (i as f32 * (ROW_H + ROW_GAP), self.scroll_y);
        let y = if top < off {
            top
        } else if top + ROW_H > off + h {
            top + ROW_H - h
        } else {
            return Task::none();
        };
        self.scroll_y = y;
        iced::widget::operation::scroll_to(scroll_id(), AbsoluteOffset { x: 0.0, y })
    }

    /// Refreshes the draft for `new` settings, keeping unsaved edits to the `old` ones.
    pub(super) fn sync(&mut self, old: &Settings, new: &Settings) {
        self.draft = if self.draft.dirty(old) { self.draft.merged(new) } else { PriorityDraft::from_settings(new) };
        if self.selected.is_some_and(|id| !self.draft.order.contains(&id)) {
            self.selected = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(order: &[StreamerId]) -> PriorityState {
        PriorityState { draft: PriorityDraft { order: order.to_vec(), ..Default::default() }, ..Default::default() }
    }

    #[test]
    fn the_selected_row_moves_and_stops_at_the_ends() {
        let saved = crate::settings::default_settings();
        let mut s = state(&[1, 2, 3]);
        let _ = s.update(PriorityMsg::Select(3), &saved, 700.0);
        let _ = s.update(PriorityMsg::MoveUp, &saved, 700.0);
        assert_eq!(s.draft.order, vec![1, 3, 2]);
        let _ = s.update(PriorityMsg::MoveUp, &saved, 700.0);
        let _ = s.update(PriorityMsg::MoveUp, &saved, 700.0);
        assert_eq!(s.draft.order, vec![3, 1, 2]);
    }

    #[test]
    fn saving_sends_the_draft() {
        let saved = crate::settings::default_settings();
        let mut s = state(&[2, 1]);
        let _ = s.update(PriorityMsg::MaxEdit("3x".into()), &saved, 700.0);
        let reply = s.update(PriorityMsg::Save, &saved, 700.0);
        assert!(matches!(reply.commands.as_slice(), [PolicyCommand::SetPriority { order, max: Some(3), .. }] if *order == vec![2, 1]));
    }
}
