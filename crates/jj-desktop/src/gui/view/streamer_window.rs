//! The per-streamer priority menu, settings window and schedule editor.

use super::*;
use iced::widget::column;
use crate::gui::StreamerMsg;

impl App {
    /// The popup that picks one streamer's check priority, over a dimmed page.
    pub(super) fn priority_menu_window(&self, s: Skin, id: StreamerId) -> Element<'_, Msg> {
        let Some(st) = self.settings.streamers.iter().find(|x| x.id == id) else { return Space::new().into() };
        let site = self.settings.sites.iter().find(|x| x.id == st.site_id);
        let mut options = Column::new().spacing(6);
        for c in priority_choices(|p| site.map_or(LIVE_INTERVAL_DEFAULTS[p.rank()], |x| x.interval_for(p))) {
            let kind = if c.priority == st.options.priority { BtnKind::Primary } else { BtnKind::Ghost };
            options = options.push(
                button(btn_label(&s, c.to_string()).size(13))
                    .on_press(Msg::Streamer(StreamerMsg::SetStreamerPriority(id, c.priority)))
                    .width(Length::Fill)
                    .padding([6.0, 12.0])
                    .style(skin::btn(s, kind)),
            );
        }
        let header = row![
            iced::widget::text(format!("{} Check frequency", clip(&st.name, 30))).font(s.font).size(18).color(s.accent2),
            Space::new().width(Length::Fill),
            button(btn_label(&s, "X").size(13))
                .on_press(Msg::Streamer(StreamerMsg::PriorityMenu(None)))
                .padding([4.0, 10.0])
                .style(skin::btn(s, BtnKind::Ghost)),
        ]
        .align_y(Alignment::Center);
        let mut body = Column::new().spacing(12).push(header);
        if let Some(holder) = self.waiting_on(st) {
            body = body.push(iced::widget::text(format!("warning: waiting on {holder}")).font(s.font).size(12).color(s.danger));
        }
        let card = container(body.push(options)).padding(18).width(Length::Fill).max_width(380.0).style(skin::card(s, None));
        let dim = |_: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.6))),
            ..Default::default()
        };
        let backdrop = container(opaque(card)).padding(40.0).center_x(Length::Fill).center_y(Length::Fill).style(dim);
        opaque(mouse_area(backdrop).on_press(Msg::Streamer(StreamerMsg::PriorityMenu(None))))
    }

    /// The popup with one streamer's settings, over a dimmed page.
    pub(super) fn streamer_settings_window(&self, s: Skin, id: StreamerId) -> Element<'_, Msg> {
        let body: Element<'_, Msg> = match self.settings.streamers.iter().find(|x| x.id == id) {
            Some(st) => scrollable(container(self.streamer_settings_panel(s, st)).padding([0.0, 12.0])).into(),
            None => muted(&s, "This streamer no longer exists.").into(),
        };
        let title = self.settings.streamers.iter().find(|x| x.id == id).map_or("Streamer", |x| x.name.as_str());
        let header = row![
            iced::widget::text(format!("{} Settings", clip(title, 30))).font(s.font).size(18).color(s.accent2),
            Space::new().width(Length::Fill),
            button(btn_label(&s, "X").size(13))
                .on_press(Msg::Streamer(StreamerMsg::StreamerSettings(None)))
                .padding([4.0, 10.0])
                .style(skin::btn(s, BtnKind::Ghost)),
        ]
        .align_y(Alignment::Center);
        let card = container(column![header, body].spacing(12))
        .padding(18)
        .width(Length::Fill)
        .max_width(760.0)
        .max_height(640.0)
        .style(skin::card(s, None));
        let dim = |_: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.6))),
            ..Default::default()
        };
        let backdrop = container(opaque(card)).padding(40.0).center_x(Length::Fill).center_y(Length::Fill).style(dim);
        opaque(mouse_area(backdrop).on_press(Msg::Streamer(StreamerMsg::StreamerSettings(None))))
    }

    pub(super) fn streamer_settings_panel<'a>(&'a self, s: Skin, st: &'a Streamer) -> Element<'a, Msg> {
        let id = st.id;
        let d = self
            .streamer_form
            .drafts
            .get(&id)
            .cloned()
            .unwrap_or_else(|| StreamerDraft::from_streamer(st));
        let labeled = |label: &'static str, input: Element<'a, Msg>| -> Element<'a, Msg> {
            column![muted(&s, label), input].spacing(2).into()
        };
        let cell = |e: Element<'a, Msg>, w: Length| -> Element<'a, Msg> { container(e).width(w).into() };
        let toggle = |label: &'static str, on: bool, f: fn(bool) -> StreamerField| {
            toggler(on)
                .label(label)
                .on_toggle(move |v| Msg::Streamer(StreamerMsg::StreamerEdit(id, f(v))))
                .text_size(12)
        };
        let inherit_choices = |inherited: bool| {
            vec![
                NotifyChoice { value: None, label: format!("Inherit ({})", on_off(inherited)) },
                NotifyChoice { value: Some(true), label: "On".to_string() },
                NotifyChoice { value: Some(false), label: "Off".to_string() },
            ]
        };
        let inherit_pick = |inherited: bool, current: Option<bool>, f: fn(Option<bool>) -> StreamerField| {
            let choices = inherit_choices(inherited);
            let selected = choices.iter().find(|c| c.value == current).cloned();
            pick_list(choices, selected, move |c: NotifyChoice| Msg::Streamer(StreamerMsg::StreamerEdit(id, f(c.value))))
                .padding(5)
                .text_size(13)
                .width(Length::Fill)
        };

        let site = self.settings.sites.iter().find(|x| x.id == st.site_id);
        let site_layout = site.map(|x| x.recording.folder_layout).unwrap_or_default();
        let layout_choices: Vec<LayoutChoice> = std::iter::once(LayoutChoice {
            value: None,
            label: format!("Inherit ({site_layout})"),
        })
        .chain(FolderLayout::ALL.into_iter().map(|l| LayoutChoice {
            value: Some(l),
            label: l.to_string(),
        }))
        .collect();
        let layout_selected = layout_choices.iter().find(|c| c.value == d.folder_layout).cloned();
        let effective_layout = d.folder_layout.unwrap_or(site_layout);
        let base = layout::base_dir(
            site.map_or("", |x| x.recording.output_dir.as_str()),
            &self.settings.default_output_dir,
        );
        let shown_name = if d.name.trim().is_empty() { st.name.as_str() } else { d.name.trim() };
        let path = layout::preview(base, effective_layout, site.map_or("", |x| x.name.as_str()), Some(shown_name));
        let site_notify = site.is_some_and(|x| x.alerts.notify);
        let site_suffix = site.is_some_and(|x| x.split.auto_suffix);
        let site_upgrade = site.is_some_and(|x| x.recording.upgrade_quality);
        let site_quick = site.is_some_and(|x| x.checking.quick_check);

        let priority_choices_list = priority_choices(|p| site.map_or(LIVE_INTERVAL_DEFAULTS[p.rank()], |x| x.interval_for(p)));
        let priority_selected = priority_choices_list.iter().find(|c| c.priority == d.priority).cloned();
        let name_row = row![
            cell(
                labeled(
                    "Display Name",
                    text_input("Defaults to the username", &d.name)
                        .on_input(move |v| Msg::Streamer(StreamerMsg::StreamerEdit(id, StreamerField::Name(v))))
                        .padding(5)
                        .size(13)
                        .style(skin::input(s))
                        .into()
                ),
                Length::FillPortion(1)
            ),
            cell(
                labeled(
                    "Check frequency",
                    pick_list(priority_choices_list, priority_selected, move |c: PriorityChoice| {
                        Msg::Streamer(StreamerMsg::StreamerEdit(id, StreamerField::Priority(c.priority)))
                    })
                    .padding(5)
                    .text_size(13)
                    .width(Length::Fill)
                    .into()
                ),
                Length::FillPortion(1)
            ),
            cell(Space::new().into(), Length::FillPortion(1)),
        ]
        .spacing(8);

        let top = row![
            cell(
                labeled(
                    "Subfolders",
                    pick_list(layout_choices, layout_selected, move |c: LayoutChoice| Msg::Streamer(StreamerMsg::StreamerEdit(
                        id,
                        StreamerField::FolderLayout(c.value)
                    )))
                    .padding(5)
                    .text_size(13)
                    .width(Length::Fill)
                    .into(),
                ),
                Length::FillPortion(1)
            ),
            cell(
                labeled(
                    "Notifications",
                    inherit_pick(site_notify, d.notify, StreamerField::Notify).into()
                ),
                Length::FillPortion(1)
            ),
            cell(Space::new().into(), Length::FillPortion(1)),
        ]
        .spacing(8);
        let mut paths = column![muted(&s, format!("Effective path: {path}"))].spacing(2);
        if effective_layout != FolderLayout::Flat && recorder_hint_or_own(site, &d.recorder_args).is_some_and(layout::has_absolute_template) {
            paths = paths.push(warn_text(&s, ABSOLUTE_TEMPLATE_WARNING));
        }

        let inherited_split = self.inherited_split(st);
        let split_invalid = d.split_invalid();
        let split_hint = if d.split.is_none() { inherited_split.map(|m| m.to_string()).unwrap_or_default() } else { String::new() };
        let splitting = row![
            cell(
                labeled(
                    "Split recordings",
                    inherit_pick(inherited_split.is_some(), d.split, StreamerField::Split).into()
                ),
                Length::FillPortion(1)
            ),
            cell(
                labeled(
                    "Split the recording after (minutes)",
                    text_input(&split_hint, &d.split_minutes)
                        .on_input(move |v| Msg::Streamer(StreamerMsg::StreamerEdit(id, StreamerField::SplitMinutes(v))))
                        .padding(5)
                        .size(13)
                        .style(skin::input_required(s, split_invalid))
                        .into()
                ),
                Length::FillPortion(1)
            ),
            cell(Space::new().into(), Length::FillPortion(1)),
        ]
        .spacing(8);

        let inherit_row = row![
            cell(
                labeled(
                    "Name restarted recordings _partN",
                    inherit_pick(site_suffix, d.auto_suffix, StreamerField::AutoSuffix).into()
                ),
                Length::FillPortion(1)
            ),
            cell(
                labeled(
                    "Upgrade quality when available",
                    inherit_pick(site_upgrade, d.upgrade_quality, StreamerField::UpgradeQuality).into()
                ),
                Length::FillPortion(1)
            ),
            cell(
                labeled(
                    "Quick check ended streams",
                    inherit_pick(site_quick, d.quick_check, StreamerField::QuickCheck).into()
                ),
                Length::FillPortion(1)
            ),
        ]
        .spacing(8);

        let recorder_hint = site.map_or(DEFAULT_RECORDER_ARGS, |x| x.recorder_or_default());
        let recorder_copy = if d.recorder_args.is_empty() { recorder_hint.to_string() } else { d.recorder_args.clone() };
        let recorder_row = labeled(
            "yt-dlp recorder arguments",
            row![
                text_input(recorder_hint, &d.recorder_args)
                    .on_input(move |v| Msg::Streamer(StreamerMsg::StreamerEdit(id, StreamerField::RecorderArgs(v))))
                    .padding(5)
                    .size(13)
                    .style(skin::input(s))
                    .width(Length::Fill),
                button(btn_label(&s, "Copy").size(13))
                    .on_press(Msg::CopyText(recorder_copy))
                    .padding([5.0, 12.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        );

        let intro_delay = column![
            row![
                toggle("Intro Delay", d.intro_enabled, StreamerField::IntroEnabled),
                toggler(d.intro_split && d.intro_enabled)
                    .label("Split the intro into its own file instead of waiting")
                    .on_toggle_maybe(
                        d.intro_enabled.then(|| move |v: bool| Msg::Streamer(StreamerMsg::StreamerEdit(id, StreamerField::IntroSplit(v))))
                    )
                    .text_size(12),
            ]
            .spacing(24),
            row![
                cell(
                    labeled(
                        "Delay starting the recording by (minutes)",
                        text_input("", &d.intro_minutes)
                            .on_input(move |v| Msg::Streamer(StreamerMsg::StreamerEdit(id, StreamerField::IntroMinutes(v))))
                            .padding(5)
                            .size(13)
                            .style(skin::input_required(s, d.intro_invalid()))
                            .into()
                    ),
                    Length::FillPortion(1)
                ),
                cell(Space::new().into(), Length::FillPortion(2)),
            ]
            .spacing(8),
        ]
        .spacing(6);

        let schedule = self.schedule_block(s, id, &d);

        let dirty = d.differs_from(st);
        let valid = !d.invalid();
        let can_skip = self.board.statuses.get(&id).is_some_and(|x| x.live) && !self.board.skipping.contains(&id);
        let mut actions: Row<'a, Msg> = row![
            toggle("Pause checking", d.pause_checking, StreamerField::PauseChecking),
            button(btn_label(&s, "Skip this stream").size(13))
                .on_press_maybe(can_skip.then_some(Msg::Streamer(StreamerMsg::SkipStream(id))))
                .padding([5.0, 12.0])
                .style(skin::btn(s, BtnKind::Ghost)),
            Space::new().width(Length::Fill)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        if dirty {
            actions = actions.push(chip(s, "unsaved changes", s.warn));
        }
        actions = actions
            .push(
                button(btn_label(&s, "Save changes").size(13))
                    .on_press_maybe((dirty && valid).then_some(Msg::Streamer(StreamerMsg::SaveStreamer(id))))
                    .padding([5.0, 12.0])
                    .style(skin::btn(s, BtnKind::Primary)),
            )
            .push(
                button(t(&s, "Revert").size(13))
                    .on_press_maybe(dirty.then_some(Msg::Streamer(StreamerMsg::RevertStreamer(id))))
                    .padding([5.0, 12.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            )
            .push(
                button(t(&s, "Defaults").size(13))
                    .on_press(Msg::Streamer(StreamerMsg::DefaultsStreamer(id)))
                    .padding([5.0, 12.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            );

        column![
            name_row,
            top,
            paths,
            splitting,
            intro_delay,
            schedule,
            inherit_row,
            recorder_row,
            actions,
        ]
        .spacing(6)
        .into()
    }

    /// The Schedule block of a streamer's settings panel.
    pub(super) fn schedule_block<'a>(&self, s: Skin, id: StreamerId, d: &StreamerDraft) -> Element<'a, Msg> {
        let sc = &d.schedule;
        let issue = d.schedule_issue();
        let incomplete = issue == Some(ScheduleIssue::Incomplete);
        let is_open = |t: PickerTarget| self.streamer_form.schedule_picker == Some((id, t));
        let field_btn = |label: String, target: PickerTarget, bad: bool| {
            button(btn_label(&s, label).size(13))
                .on_press(Msg::Streamer(StreamerMsg::OpenSchedulePicker(id, target)))
                .padding([5.0, 10.0])
                .style(skin::btn(s, if bad { BtnKind::Danger } else { BtnKind::Ghost }))
        };
        let date_field = |target: PickerTarget,
                          cur: Option<NaiveDateTime>,
                          make: fn(NaiveDate) -> StreamerField,
                          bad: bool|
         -> Element<'a, Msg> {
            let label = cur.map_or_else(|| "Pick date".to_string(), |c| c.format("%Y-%m-%d").to_string());
            let shown = cur.map_or_else(|| Local::now().date_naive(), |c| c.date());
            DatePicker::new(
                is_open(target),
                Date::from(shown),
                field_btn(label, target, bad),
                Msg::Streamer(StreamerMsg::CloseSchedulePicker),
                move |picked: Date| Msg::Streamer(StreamerMsg::SchedulePicked(id, make(NaiveDate::from(picked)))),
            )
            .into()
        };
        let spin_btn = |label: &'static str, msg: Msg| {
            button(btn_label(&s, label).size(13))
                .on_press(msg)
                .padding([2.0, 8.0])
                .style(skin::btn(s, BtnKind::Ghost))
        };
        let spin = |value: String, bad: bool, dec: Msg, inc: Msg, width: f32| -> Element<'a, Msg> {
            let color = if bad { s.danger } else { s.text };
            row![
                spin_btn("-", dec),
                container(iced::widget::text(value).font(s.font).size(13).color(color)).center_x(Length::Fixed(width)),
                spin_btn("+", inc),
            ]
            .spacing(3)
            .align_y(Alignment::Center)
            .into()
        };
        let time_field = |cur: Option<NaiveTime>, make: fn(NaiveTime) -> StreamerField, bad: bool| -> Element<'a, Msg> {
            let (pm, h12) = cur.unwrap_or(NaiveTime::MIN).hour12();
            let minute = cur.map_or(0, |c| c.minute());
            let set = move |h12: u32, minute: u32, pm: bool| {
                let time = NaiveTime::from_hms_opt(h12 % 12 + if pm { 12 } else { 0 }, minute, 0).unwrap_or(NaiveTime::MIN);
                Msg::Streamer(StreamerMsg::StreamerEdit(id, make(time)))
            };
            let blank = cur.is_none();
            let hour_text = if blank { "--".to_string() } else { h12.to_string() };
            let minute_text = if blank { "--".to_string() } else { format!("{minute:02}") };
            let period_text = if blank { "--" } else if pm { "PM" } else { "AM" };
            row![
                spin(hour_text, bad, set((h12 + 10) % 12 + 1, minute, pm), set(h12 % 12 + 1, minute, pm), 22.0),
                spin(minute_text, bad, set(h12, (minute + 59) % 60, pm), set(h12, (minute + 1) % 60, pm), 22.0),
                spin(period_text.to_string(), bad, set(h12, minute, !pm), set(h12, minute, !pm), 26.0),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
        };
        let label = |text: &'static str| container(muted(&s, text)).width(44);

        let header = row![
            toggler(sc.enabled)
                .label("Schedule")
                .on_toggle(move |v| Msg::Streamer(StreamerMsg::StreamerEdit(id, StreamerField::ScheduleEnabled(v))))
                .text_size(12),
            pick_list(ScheduleMode::ALL, Some(sc.mode), move |m: ScheduleMode| {
                Msg::Streamer(StreamerMsg::StreamerEdit(id, StreamerField::ScheduleMode(m)))
            })
            .padding(5)
            .text_size(13),
        ]
        .spacing(24)
        .align_y(Alignment::Center);

        let body: Element<'a, Msg> = match sc.mode {
            ScheduleMode::OneOff => {
                let start_bad = incomplete && sc.one_off_start.is_none();
                let end_bad = (incomplete && sc.one_off_end.is_none()) || issue == Some(ScheduleIssue::EndNotAfterStart);
                column![
                    row![
                        label("Start"),
                        date_field(PickerTarget::OneOffStartDate, sc.one_off_start, StreamerField::OneOffStartDate, start_bad),
                        time_field(sc.one_off_start.map(|c| c.time()), StreamerField::OneOffStartTime, start_bad),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    row![
                        label("End"),
                        date_field(PickerTarget::OneOffEndDate, sc.one_off_end, StreamerField::OneOffEndDate, end_bad),
                        time_field(sc.one_off_end.map(|c| c.time()), StreamerField::OneOffEndTime, end_bad),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(6)
                .into()
            }
            ScheduleMode::Recurring => {
                let same = issue == Some(ScheduleIssue::SameTime);
                let start_bad = (incomplete && sc.start_time.is_none()) || same;
                let end_bad = (incomplete && sc.end_time.is_none()) || same;
                let mut days: Row<'a, Msg> = Row::new().spacing(4).align_y(Alignment::Center);
                for (i, name) in DAY_NAMES.into_iter().enumerate() {
                    let on = sc.days[i];
                    days = days.push(
                        button(btn_label(&s, name).size(12))
                            .on_press(Msg::Streamer(StreamerMsg::StreamerEdit(id, StreamerField::ScheduleDay(i, !on))))
                            .padding([4.0, 8.0])
                            .style(skin::btn(s, if on { BtnKind::TabActive } else { BtnKind::Ghost })),
                    );
                }
                column![
                    days,
                    row![
                        label("From"),
                        time_field(sc.start_time, StreamerField::RecurringStart, start_bad),
                        label("To"),
                        time_field(sc.end_time, StreamerField::RecurringEnd, end_bad),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(6)
                .into()
            }
        };

        let mut block: Column<'a, Msg> = column![header, body].spacing(6);
        if let Some(issue) = issue {
            block = block.push(iced::widget::text(issue.text()).font(s.font).size(12).color(s.danger));
        }
        block.into()
    }
}
