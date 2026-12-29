//! The Log tab.

use super::logcolor::LevelColor;
use super::*;
use crate::gui::log_panel::LogMsg;
use iced::widget::column;

impl App {
    pub(super) fn log_tab(&self, s: Skin) -> Element<'_, Msg> {
        let switch = |label: &'static str, which: LogTab| {
            let on = self.log_panel.tab == which;
            let kind = if on { BtnKind::TabActive } else { BtnKind::TabIdle };
            button(t(&s, label).size(13).color(if on { s.bg } else { s.muted }))
                .on_press(Msg::SetLogTab(which))
                .padding([6.0, 16.0])
                .style(skin::btn(s, kind))
        };
        let switcher = row![
            switch("Engine", LogTab::Engine),
            switch("Output", LogTab::Output),
            Space::new().width(Length::Fill),
            button(btn_label(&s, "Open Log").size(12))
                .on_press(Msg::Logs(LogsMsg::OpenUiLog))
                .padding([5.0, 12.0])
                .style(skin::btn(s, BtnKind::Ghost)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let body = match self.log_panel.tab {
            LogTab::Engine => self.log_view(s),
            LogTab::Output => self.logs_output(s),
        };
        column![switcher, body].spacing(12).height(Length::Fill).into()
    }

    /// One keyword field of the Log card in Settings.
    pub(super) fn log_word_row(&self, s: Skin, label: &'static str, color: Color, which: WordList) -> Element<'_, Msg> {
        let value = match which {
            WordList::Error => &self.log_panel.words.error,
            WordList::Warn => &self.log_panel.words.warn,
            WordList::Good => &self.log_panel.words.good,
            WordList::ErrorNot => &self.log_panel.words.error_not,
            WordList::WarnNot => &self.log_panel.words.warn_not,
            WordList::GoodNot => &self.log_panel.words.good_not,
        };
        row![
            t(&s, label).size(13).color(color).width(150),
            text_input("words separated by |", value)
                .on_input(move |v| Msg::LogPanel(LogMsg::Words(which, v)))
                .padding(5)
                .size(13)
                .style(skin::input(s)),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
    }

    pub(super) fn log_view(&self, s: Skin) -> Element<'_, Msg> {
        // Rows are keyed by line number so a new line does not make every older line re-lay out.
        let query = self.log_panel.filter.trim().to_lowercase();
        // Numbered before filtering, so a line keeps its key while the filter changes.
        let shown: Vec<(usize, &String)> =
            self.log.iter().enumerate().filter(|(_, line)| query.is_empty() || line.to_lowercase().contains(&query)).collect();
        let count = shown.len();
        let body: Element<'_, Msg> = if self.log.is_empty() {
            muted(&s, "Nothing logged yet.").into()
        } else if shown.is_empty() {
            muted(&s, "No log lines match your filter.").into()
        } else {
            let rows: Vec<(u64, Element<'_, Msg>)> = shown
                .into_iter()
                .map(|(i, line)| {
                    let (stamp, msg) = logcolor::split_stamp(line);
                    let color = self.log_panel.matcher.level(msg).color(s);
                    let mut row = Row::new().spacing(14);
                    if !stamp.is_empty() {
                        row = row.push(iced::widget::text(stamp).font(iced::Font::MONOSPACE).size(12).color(s.muted));
                    }
                    let msg = iced::widget::text(msg).font(iced::Font::MONOSPACE).size(12).color(color).width(Length::Fill);
                    (self.log_seq.wrapping_sub(i as u64), row.push(msg).into())
                })
                .collect();
            iced::widget::keyed_column(rows).spacing(4).into()
        };
        let mut title = row![
            self.section_title(s, "ENGINE LOG"),
            muted(&s, format!("Showing {count} of {} recent lines", self.log.len())),
            Space::new().width(Length::Fill),
            text_input("Filter log lines…", &self.log_panel.filter)
                .on_input(|v| Msg::LogPanel(LogMsg::Filter(v)))
                .padding([5.0, 8.0])
                .width(260)
                .size(13)
                .style(skin::input(s)),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        if !self.log_panel.filter.is_empty() {
            title = title.push(
                button(btn_label(&s, "Clear").size(12))
                    .on_press(Msg::LogPanel(LogMsg::Filter(String::new())))
                    .padding([5.0, 10.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            );
        }
        container(column![title, scrollable(body).height(Length::Fill)].spacing(10))
            .padding(14)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(skin::card(s, None))
            .into()
    }
}
