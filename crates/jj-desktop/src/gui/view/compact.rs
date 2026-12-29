//! The compact Livestreams view.

use super::*;
use crate::gui::StreamerMsg;

impl App {
    /// Picks one to three columns that are each at least the minimum column width wide; sizes rows to fit.
    pub(super) fn compact_layout(&self, rows: usize, extra_h: f32) -> (usize, f32) {
        let avail = (self.display_prefs.win_h - COMPACT_CHROME_H - COMPACT_SLACK_H - extra_h - 2.0 * COLUMN_FRAME).max(0.0);
        let cols = ((self.display_prefs.win_w / self.appearance.compact_col_w) as usize).clamp(1, 3);
        let per_col = rows.div_ceil(cols).max(1);
        let fit = ((avail + ROW_GAP) / per_col as f32 - ROW_GAP).floor();
        (cols, fit.clamp(self.appearance.row_min, self.appearance.row_max))
    }

    /// One line per site whose last check reported a problem or failed.
    pub(super) fn check_problems(&self) -> Vec<String> {
        let mut problems: Vec<String> = Vec::new();
        for site in &self.settings.sites {
            if let Some(c) = self.board.checks.get(&site.id) {
                if let Some(p) = &c.problem {
                    problems.push(format!("{}: {p}", site.name));
                } else if !c.ok {
                    problems.push(format!("{}: last check failed", site.name));
                }
            }
        }
        problems
    }

    pub(super) fn compact_list<'a>(&'a self, s: Skin, mut col: Column<'a, Msg>) -> Column<'a, Msg> {
        let problems = self.check_problems();
        for p in &problems {
            col = col.push(self.warning_line(s, p));
        }
        let mut entries: Vec<(&'a Site, &'a Streamer)> = Vec::new();
        let (live, rest) = self.split_live();
        for st in live {
            if let Some(site) = self.settings.sites.iter().find(|x| x.id == st.site_id) {
                entries.push((site, st));
            }
        }
        if self.group_by_site {
            for site in &self.settings.sites {
                for st in rest.iter().copied().filter(|x| x.site_id == site.id) {
                    entries.push((site, st));
                }
            }
        } else {
            for st in rest {
                if let Some(site) = self.settings.sites.iter().find(|x| x.id == st.site_id) {
                    entries.push((site, st));
                }
            }
        }
        if entries.is_empty() {
            col = col.push(muted(&s, "No streamers yet. Pick a site and add a username below."));
            return col;
        }
        let banner_h = if self.updates.info.is_some() { 70.0 } else { 0.0 };
        let extra_h = problems.len() as f32 * 32.0 + banner_h + ADD_BAR_H;
        let (cols, row_h) = self.compact_layout(entries.len(), extra_h);
        let longest_site = entries
            .iter()
            .map(|(site, _)| clip(&site.name, SITE_CLIP_CHARS).chars().count())
            .max()
            .unwrap_or(0);
        let frame = COLUMN_FRAME;
        let pad_trim = if cols == 1 { frame } else { 0.0 };
        let m = RowMetrics::new(row_h, longest_site, pad_trim);
        let per_col = entries.len().div_ceil(cols);
        let col_h = per_col as f32 * row_h + (per_col - 1) as f32 * ROW_GAP + 2.0 * frame;
        let mut grid = Row::new().spacing(COLUMN_GAP - 4.0 * frame);
        for chunk in entries.chunks(per_col) {
            let mut c = Column::new().spacing(ROW_GAP).width(Length::Fill);
            for (i, &(site, st)) in chunk.iter().enumerate() {
                c = c.push(self.compact_row(s, m, site, st, i % 2 == 1));
            }
            grid = grid.push(
                container(c)
                    .padding(COLUMN_FRAME)
                    .width(Length::Fill)
                    .height(col_h)
                    .clip(true)
                    .style(skin::column_frame(s)),
            );
        }
        col.push(grid)
    }

    pub(super) fn compact_row<'a>(
        &'a self,
        s: Skin,
        m: RowMetrics,
        site: &'a Site,
        st: &'a Streamer,
        shaded: bool,
    ) -> Element<'a, Msg> {
        let status = self.board.statuses.get(&st.id).copied().unwrap_or_default();
        let ph = self.pulse();
        let color = if status.live && !st.enabled {
            s.muted
        } else if status.recording {
            s.accent
        } else if status.live {
            s.live
        } else {
            s.muted
        };
        let glow = if status.live || status.recording {
            0.4 + 0.6 * ph
        } else {
            0.0
        };
        let id = st.id;
        let name_color = if st.enabled { s.text } else { s.muted };
        let shown_name = clip(&st.name, self.appearance.name_clip.round() as usize);
        let was_clipped = shown_name != st.name;
        let name_cell = container(
            button(iced::widget::text(shown_name).font(s.font).size(m.name).wrapping(Wrapping::None))
                .on_press(Msg::Streamer(StreamerMsg::StreamerSettings(Some(id))))
                .padding(0.0)
                .width(Length::Fill)
                .style(skin::name_btn(name_color)),
        )
        .width(Length::Fill)
        .clip(true);
        // Full name on hover, only when it was cut.
        let name_el: Element<'a, Msg> = if was_clipped {
            tooltip(
                name_cell,
                container(iced::widget::text(st.name.as_str()).font(s.font).size(12).color(s.text))
                    .padding([4.0, 8.0])
                    .style(skin::card(s, None)),
                tooltip::Position::Bottom,
            )
            .into()
        } else {
            name_cell.into()
        };
        // Live duration while live, otherwise time since last live.
        let (time_text, time_color, time_font) = match self.live_for(id, status) {
            Some(d) => (format!("{:>12}", fmt_dur(d)), s.live, iced::Font::MONOSPACE),
            None => (self.last_live_ago(id, status).map(fmt_ago).unwrap_or_default(), s.muted, s.font),
        };
        let line = row![
            mini_dot(m, color, glow),
            container(site_chip_btn(
                s,
                m,
                clip(&site.name, SITE_CLIP_CHARS),
                s.site_color(site.color.as_deref()),
                st.url.clone(),
            ))
            .width(m.site_w)
            .clip(true),
            name_el,
            {
                let mut times = Row::new().spacing(4).align_y(Alignment::Center);
                if let Some(q) = self.board.resolutions.get(&id) {
                    let fps = q.fps_rounded().map(|f| f.to_string()).unwrap_or_default();
                    times = times.push(iced::widget::text(format!("{}p{fps} ", q.width.min(q.height))).font(s.font).size(m.info).color(s.muted).wrapping(Wrapping::None));
                }
                times.push(iced::widget::text(time_text).font(time_font).size(m.info).color(time_color).wrapping(Wrapping::None))
            },
            compact_chips(s, m, st, self.checking_paused(st), status, self.stall_count(id), self.shown_restarts(st), self.warns(id), self.openable_recording(id)),
            row![
                toggler(st.enabled)
                    .on_toggle(move |v| Msg::Streamer(StreamerMsg::ToggleStreamer(id, v)))
                    .size(m.toggler),
                button(btn_label(&s, "x").size(m.info))
                    .on_press(Msg::Streamer(StreamerMsg::RemoveStreamer(id)))
                    .padding(0.0)
                    .style(skin::bare_x(s)),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        ]
        .spacing(m.spacing)
        .align_y(Alignment::Center);
        container(line)
            .center_y(m.row_h)
            .width(Length::Fill)
            .padding([0.0, m.pad_h])
            .clip(true)
            .style(skin::outlined(s, (self.appearance.outline_streamers && self.board.checking.contains(&st.id)).then_some(ph), skin::stripe_tinted(s, shaded, self.row_tint(s, st))))
            .into()
    }
}
