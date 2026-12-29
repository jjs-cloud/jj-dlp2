//! The full Livestreams view: site columns and streamer rows.

use super::*;
use iced::widget::column;
use crate::gui::SiteMsg;
use crate::gui::StreamerMsg;

impl App {
    /// Whether checking is off for the streamer: switched off, paused itself, or its site is paused.
    pub(super) fn checking_paused(&self, st: &Streamer) -> bool {
        !st.enabled || st.options.pause_checking || self.settings.sites.iter().any(|x| x.id == st.site_id && x.checking.paused)
    }

    /// The group that has the website's turn while the streamer's priority check group waits for it; `None` for a live streamer.
    pub(super) fn waiting_on(&self, st: &Streamer) -> Option<&str> {
        let live = self.board.statuses.get(&st.id).is_some_and(|x| x.live);
        if live || st.options.pause_checking {
            return None;
        }
        self.board.waiting.get(&(st.site_id, st.options.priority)).map(String::as_str)
    }

    pub(super) fn monitor(&self, s: Skin) -> Element<'_, Msg> {
        let mut title = row![Space::new().width(Length::Fill)]
            .spacing(8)
            .padding(iced::Padding {
                right: 8.0,
                ..Default::default()
            })
            .align_y(Alignment::Center);
        if self.any_warning_chip() {
            title = title.push(
                button(btn_label(&s, "Clear warnings").size(12))
                    .on_press(Msg::ClearWarnings)
                    .padding([3.0, 10.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            );
        }
        title = title.push(
            button(btn_label(&s, if self.compact { "Full View" } else { "Compact View" }).size(12))
                .on_press(Msg::SetCompact(!self.compact))
                .padding([5.0, 10.0])
                .style(skin::btn(s, BtnKind::Ghost)),
        );
        title = title.push(
            pick_list(prefs::SortItem::rows(self.live_first, self.group_by_site), Some(prefs::SortItem::Key(self.sort_key)), Msg::SetSortItem)
                .padding([3.0, 8.0])
                .text_size(12),
        );
        title = title.push(
            button(sort_dir_icon(s, self.sort_asc))
                .on_press(Msg::ToggleSortDir)
                .padding([5.0, 8.0])
                .style(skin::btn(s, BtnKind::Ghost)),
        );
        let mut col = Column::new().spacing(12).padding(iced::Padding {
            right: 8.0,
            ..Default::default()
        });
        if self.compact {
            col = self.compact_list(s, col);
        } else {
            for p in &self.check_problems() {
                col = col.push(self.warning_line(s, p));
            }
            if self.settings.streamers.is_empty() {
                col = col.push(muted(&s, "No streamers yet. Pick a site and add a username below."));
            }
            let (live, rest) = self.split_live();
            if !live.is_empty() {
                col = col.push(self.live_block(s, live));
            }
            if !self.group_by_site {
                if !rest.is_empty() {
                    col = col.push(self.offline_block(s, rest));
                }
                return self.livestreams_frame(s, title, col);
            }
            let shown: Vec<(&Site, Vec<&Streamer>)> = self
                .settings
                .sites
                .iter()
                .map(|site| (site, rest.iter().copied().filter(|x| x.site_id == site.id).collect::<Vec<_>>()))
                .filter(|(_, list)| !list.is_empty())
                .collect();
            let ids: Vec<SiteId> = shown.iter().map(|(site, _)| site.id).collect();
            for (i, (site, list)) in shown.into_iter().enumerate() {
                let up = i.checked_sub(1).map(|k| ids[k]);
                let down = ids.get(i + 1).copied();
                col = col.push(self.site_block(s, site, list, up, down));
            }
        }
        self.livestreams_frame(s, title, col)
    }

    /// The Livestreams tab: the title bar, the scrolling panels and the add bar.
    pub(super) fn livestreams_frame<'a>(&'a self, s: Skin, title: Row<'a, Msg>, col: Column<'a, Msg>) -> Element<'a, Msg> {
        column![title, scrollable(col).id(crate::gui::livestreams_scroll_id()).height(Length::Fill)]
            .spacing(12)
            .push(container(self.streamer_add_bar(s)).padding(iced::Padding { right: 8.0, ..Default::default() }))
            .into()
    }

    /// Streamers in the chosen sort order, in settings (priority) order for ties.
    pub(super) fn sorted_streamers(&self) -> Vec<&Streamer> {
        let mut v: Vec<(usize, &Streamer)> = self.settings.streamers.iter().enumerate().collect();
        v.sort_by(|(ia, a), (ib, b)| {
            let o = match self.sort_key {
                prefs::SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                prefs::SortKey::Added => a.id.cmp(&b.id),
                prefs::SortKey::LastLive => self.last_live_rank(a.id).cmp(&self.last_live_rank(b.id)),
                prefs::SortKey::Priority => ia.cmp(ib),
            };
            (if self.sort_asc { o } else { o.reverse() }).then(ia.cmp(ib))
        });
        v.into_iter().map(|(_, st)| st).collect()
    }

    /// Last-live sort value: live streamers rank newest and tie, so polling times don't reorder them.
    pub(super) fn last_live_rank(&self, id: StreamerId) -> Option<u64> {
        if self.board.statuses.get(&id).is_some_and(|x| x.live) {
            return Some(u64::MAX);
        }
        self.board.last_live.get(&id).copied()
    }

    /// Splits the sorted streamers into the currently live ones (only with Live first on) and the rest.
    pub(super) fn split_live(&self) -> (Vec<&Streamer>, Vec<&Streamer>) {
        let sorted = self.sorted_streamers();
        if !self.live_first {
            return (Vec::new(), sorted);
        }
        sorted.into_iter().partition(|st| self.board.statuses.get(&st.id).is_some_and(|x| x.live))
    }

    /// The "Live" panel shown above the site panels.
    pub(super) fn live_block<'a>(&'a self, s: Skin, streamers: Vec<&'a Streamer>) -> Element<'a, Msg> {
        let head = iced::widget::text("Live").font(s.font).size(18).color(s.live);
        let top = self.push_streamers(s, Column::new().spacing(8).push(head), streamers);
        container(top).padding(14).width(Length::Fill).style(skin::card(s, None)).into()
    }

    /// The ungrouped panel for all sites: "Offline" under Live first, else "Streamers".
    pub(super) fn offline_block<'a>(&'a self, s: Skin, streamers: Vec<&'a Streamer>) -> Element<'a, Msg> {
        let head = iced::widget::text(if self.live_first { "Offline" } else { "Streamers" }).font(s.font).size(18).color(s.muted);
        let top = self.push_streamers(s, Column::new().spacing(8).push(head), streamers);
        container(top).padding(14).width(Length::Fill).style(skin::card(s, None)).into()
    }

    /// Adds the streamer rows to a panel, in two columns when the window is wide enough.
    pub(super) fn push_streamers<'a>(&'a self, s: Skin, mut top: Column<'a, Msg>, streamers: Vec<&'a Streamer>) -> Column<'a, Msg> {
        if self.display_prefs.win_w >= 2.0 * self.appearance.full_col_w && streamers.len() > 1 {
            let per_col = streamers.len().div_ceil(2);
            let mut grid = Row::new().spacing(12).align_y(Alignment::Start);
            for chunk in streamers.chunks(per_col) {
                let mut c = Column::new().spacing(8).width(Length::Fill);
                for &st in chunk {
                    c = c.push(self.streamer_row(s, st));
                }
                grid = grid.push(c);
            }
            top = top.push(grid);
        } else {
            for st in streamers {
                top = top.push(self.streamer_row(s, st));
            }
        }
        top
    }

    /// Site selector, name and username boxes and Add button under the site panels.
    pub(super) fn streamer_add_bar(&self, s: Skin) -> Element<'_, Msg> {
        let choices = self.site_options();
        let selected = self.add_choice();
        let pulsing = self.settings.streamers.is_empty();
        let (calm, glow) = (skin::input(s), skin::input_pulse(s, self.pulse()));
        row![
            pick_list(choices, selected, |o: SiteOption| Msg::Streamer(StreamerMsg::PickStreamerSite(o.target))).placeholder("Site").padding(8).text_size(13).width(150),
            text_input("Streamer username", &self.streamer_form.new_streamer)
                .id(crate::gui::username_input_id())
                .on_input(|v| Msg::Streamer(StreamerMsg::NewStreamerUsername(v)))
                .on_submit(Msg::Streamer(StreamerMsg::AddStreamer))
                .padding(8)
                .width(Length::Fill)
                .style(move |th, st| if pulsing { glow(th, st) } else { calm(th, st) }),
            button(btn_label(&s, "Add streamer").size(13).width(Length::Fill).align_x(Alignment::Center))
                .on_press(Msg::Streamer(StreamerMsg::AddStreamer))
                .padding([8.0, 14.0])
                .width(STREAMER_BTN_W)
                .style(skin::btn(s, BtnKind::Primary)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    }

    /// Header text for a site's checks: paused, checking, or the time until the next one.
    pub(super) fn next_check_text(&self, site: &Site, last_at: u64) -> String {
        if site.checking.paused {
            return "paused".to_string();
        }
        let checking = self.settings.streamers.iter().any(|x| x.site_id == site.id && self.board.checking.contains(&x.id));
        let shortest = self.settings.streamers.iter().filter(|x| x.site_id == site.id && !x.options.pause_checking).map(|x| site.interval_for(x.options.priority)).min();
        let left = (last_at + shortest.unwrap_or_else(|| site.interval_for(CheckPriority::Normal))).saturating_sub(self.now);
        if checking || left == 0 {
            return "checking…".to_string();
        }
        format!("next check in {}", fmt_dur(left))
    }

    pub(super) fn site_block<'a>(
        &'a self,
        s: Skin,
        site: &'a Site,
        streamers: Vec<&'a Streamer>,
        up: Option<SiteId>,
        down: Option<SiteId>,
    ) -> Element<'a, Msg> {
        let check = match self.board.checks.get(&site.id) {
            Some(c) => {
                let color = if c.ok { s.live } else { s.danger };
                row![
                    iced::widget::text(if c.ok { "●" } else { "✕" })
                        .font(s.font)
                        .size(12)
                        .color(color),
                    muted(&s, self.next_check_text(site, c.at)),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            }
            None => row![muted(&s, "waiting for first check")],
        };
        let mut head: Row<'_, Msg> = Row::new().spacing(10).align_y(Alignment::Center).push(
            iced::widget::text(clip(&site.name, 30))
                .font(s.font)
                .size(18)
                .color(s.site_color(site.color.as_deref())),
        );
        if site.checking.log_checker_stdout || site.checking.log_checker_stderr {
            head = head.push(chip(s, "LOGGING", s.muted));
        }
        if site.checking.paused {
            head = head.push(chip(s, "PAUSED", s.warn));
        }
        let arrow = |label: &'static str, other: Option<SiteId>| {
            button(btn_label(&s, label).size(11))
                .on_press_maybe(other.map(|o| Msg::Site(SiteMsg::SwapSites(site.id, o))))
                .padding([2.0, 6.0])
                .style(skin::btn(s, BtnKind::Ghost))
        };
        let head = head.push(Space::new().width(Length::Fill)).push(check).push(arrow("▲", up)).push(arrow("▼", down));

        let top = Column::new().spacing(8).push(head);
        let top = self.push_streamers(s, top, streamers);
        container(top)
            .padding(14)
            .width(Length::Fill)
            .style(skin::card(s, None))
            .into()
    }

    pub(super) fn streamer_row<'a>(&'a self, s: Skin, st: &'a Streamer) -> Element<'a, Msg> {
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
        let mut chips: Row<'_, Msg> = Row::new().spacing(6);
        if status.recording && st.enabled {
            chips = chips.push(rec_chip(s, "RECORDING", 11.0, [3.0, 10.0], self.openable_recording(id)));
        }
        let stalls = self.stall_count(id);
        if stalls > 0 {
            chips = chips.push(warn_chip(s, format!("STALLED {stalls}×"), s.danger, 11.0, [3.0, 10.0], id, WarningChip::Stalled));
        }
        if status.live {
            chips = chips.push(chip(s, "LIVE", s.live));
        }
        if !status.live && !status.recording {
            chips = chips.push(chip(s, "OFFLINE", s.muted));
        }
        if self.checking_paused(st) {
            chips = chips.push(chip(s, "PAUSED", s.warn));
        }
        if st.options.schedule.enabled {
            chips = chips.push(chip(s, "SCHEDULED", s.muted));
        }
        let restarts = self.shown_restarts(st);
        if restarts > 0 {
            chips = chips.push(warn_chip(s, format!("RESTARTED {restarts}×"), s.warn, 11.0, [3.0, 10.0], id, WarningChip::Restarted));
        }
        let warns = self.warns(id);
        if warns.interrupts > 0 {
            chips = chips.push(warn_chip(s, format!("INTERRUPT {}×", warns.interrupts), s.warn, 11.0, [3.0, 10.0], id, WarningChip::Interrupt));
        }
        if warns.errors > 0 {
            chips = chips.push(warn_chip(s, format!("ERROR {}×", warns.errors), s.warn, 11.0, [3.0, 10.0], id, WarningChip::Error));
        }
        if st.options.log_stdout || st.options.log_stderr {
            chips = chips.push(chip(s, "LOGGING", s.muted));
        }
        let line = row![
            dot(s, color, glow),
            column![
                {
                    let mut name = Row::new().spacing(12).align_y(Alignment::Center).push(
                        iced::widget::text(clip(&st.name, 40))
                            .font(s.font)
                            .size(15)
                            .color(if st.enabled { s.text } else { s.muted }),
                    );
                    if let Some(q) = self.board.resolutions.get(&id) {
                        let fps = q.fps_rounded().map(|f| format!(" · {f} fps")).unwrap_or_default();
                        name = name.push(muted(&s, format!("{} x {}{fps}", q.width, q.height)));
                    }
                    if let Some(d) = self.live_for(id, status) {
                        name = name.push(
                            row![muted(&s, "live for "), muted(&s, fmt_dur(d)).font(iced::Font::MONOSPACE)]
                        );
                    }
                    if let Some(msg) = self.skip_message(st, status) {
                        name = name.push(muted(&s, msg).color(s.warn));
                    }
                    name
                },
                {
                    let (head, host, mut tail) = split_url_host(&clip(&st.url, 70));
                    if let Some(d) = self.last_live_ago(id, status) {
                        tail.push_str(&format!(" · last live {}", fmt_ago(d)));
                    }
                    let site_color = self.settings.sites.iter().find(|x| x.id == st.site_id).map_or(s.accent2, |x| s.site_color(x.color.as_deref()));
                    let (url_tail, last_live) = match tail.find(" · last live") {
                        Some(i) => (tail[..i].to_string(), tail[i..].to_string()),
                        None => (tail, String::new()),
                    };
                    let amt = if self.hovered_url == Some(id) { 0.45 } else { 0.0 };
                    let link = button(row![
                        muted(&s, head).color(skin::brighten(s.muted, amt)),
                        muted(&s, host).color(skin::brighten(site_color, amt)),
                        muted(&s, url_tail).color(skin::brighten(s.muted, amt)),
                    ])
                    .on_press(Msg::OpenUrl(st.url.clone()))
                    .padding(0.0)
                    .style(skin::link_btn(s));
                    let link = mouse_area(link).on_enter(Msg::HoverUrl(Some(id))).on_exit(Msg::HoverUrl(None));
                    row![link, muted(&s, last_live)]
                },
            ]
            .spacing(2)
            .width(Length::Fill),
            chips,
            toggler(st.enabled)
                .label("Record")
                .on_toggle(move |v| Msg::Streamer(StreamerMsg::ToggleStreamer(id, v)))
                .text_size(12),
            Row::new()
                .spacing(4)
                .align_y(Alignment::Center)
                .push({
                    let site = self.settings.sites.iter().find(|x| x.id == st.site_id);
                    let secs = site.map_or(LIVE_INTERVAL_DEFAULTS[st.options.priority.rank()], |x| x.interval_for(st.options.priority));
                    button(btn_label(&s, interval_short(secs)).size(12).width(Length::Fill).align_x(iced::alignment::Horizontal::Center))
                        .on_press(Msg::Streamer(StreamerMsg::PriorityMenu(Some(id))))
                        .width(Length::Fixed(36.0))
                        .padding([5.0, 3.0])
                        .style(skin::waiting_btn(s, self.waiting_on(st).map(|_| ph), skin::btn(s, BtnKind::Ghost)))
                })
                .push(
                    button(btn_label(&s, "Settings").size(12))
                        .on_press(Msg::Streamer(StreamerMsg::StreamerSettings(Some(id))))
                        .padding([5.0, 10.0])
                        .style({
                            let base = skin::btn(s, BtnKind::Ghost);
                            let lit = streamer_has_overrides(&st.options);
                            move |theme: &iced::Theme, status: button::Status| {
                                let mut style = base(theme, status);
                                if lit && status == button::Status::Active {
                                    style.text_color = s.text;
                                }
                                style
                            }
                        }),
                )
                .push(
                    button(t(&s, "Remove").size(12))
                        .on_press(Msg::Streamer(StreamerMsg::RemoveStreamer(id)))
                        .padding([5.0, 10.0])
                        .style(skin::btn(s, BtnKind::Danger)),
                ),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        let mut body = Column::new().spacing(10).push(line);
        if let Some(msg) = self.board.issues.get(&id) {
            body = body.push(self.warning_line(s, msg));
        }
        container(body)
            .padding([8.0, 12.0])
            .width(Length::Fill)
            .style(skin::outlined(s, (self.appearance.outline_streamers && self.board.checking.contains(&st.id)).then_some(ph), skin::inset_tinted(s, self.row_tint(s, st))))
            .into()
    }
}
