//! The Livestreams site editor.

use super::*;
use iced::widget::column;
use crate::gui::SiteMsg;

impl App {
    pub(super) fn site_editor<'a>(&'a self, s: Skin, id: SiteId, saved: Option<&Site>, d: &'a SiteDraft) -> Element<'a, Msg> {
        let labeled = |label: &'static str, input: Element<'a, Msg>| -> Element<'a, Msg> {
            column![muted(&s, label), input].spacing(2).into()
        };
        let field = |placeholder: &str,
                     value: &'a str,
                     f: fn(String) -> DraftField|
         -> Element<'a, Msg> {
            text_input(placeholder, value)
                .on_input(move |v| Msg::Site(SiteMsg::Draft(id, f(v))))
                .padding(5)
                .size(13)
                .style(skin::input(s))
                .into()
        };
        let with_copy = |label: &'static str, input: Element<'a, Msg>, value: &str, default: &str| -> Element<'a, Msg> {
            let text = if value.is_empty() { default.to_string() } else { value.to_string() };
            labeled(
                label,
                row![
                    input,
                    button(btn_label(&s, "Copy").size(13))
                        .on_press(Msg::CopyText(text))
                        .padding([5.0, 12.0])
                        .style(skin::btn(s, BtnKind::Ghost)),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
            )
        };
        let required_field = |label: &'static str, value: &'a str, f: fn(String) -> DraftField| -> Element<'a, Msg> {
            let input = text_input("", value)
                .on_input(move |v| Msg::Site(SiteMsg::Draft(id, f(v))))
                .padding(5)
                .size(13)
                .style(skin::input_required(s, value.trim().is_empty()));
            column![muted(&s, label), input].spacing(2).into()
        };
        let cell = |e: Element<'a, Msg>, w: Length| -> Element<'a, Msg> { container(e).width(w).into() };
        let dirty = saved.is_none_or(|site| *d != SiteDraft::from_site(site));
        let valid = d.to_site(&self.settings.notifications.ntfy_topic, self.parsing_overridden()).is_some();

        // Labelled with the intervals as typed, so the dropdown follows the fields below it.
        let new_choices = priority_choices(|p| d.check_every[p.rank()].trim().parse().unwrap_or(LIVE_INTERVAL_DEFAULTS[p.rank()]).max(MIN_LIVE_INTERVAL_SECS));
        let new_selected = new_choices.iter().find(|c| c.priority == d.new_priority).cloned();

        let identity = row![
            cell(
                required_field("Site name (example: Twitch)", &d.name, DraftField::Name),
                Length::FillPortion(1)
            ),
            cell(
                labeled("Path to yt-dlp executable", field(DEFAULT_EXE, &d.exe, DraftField::Exe)),
                Length::FillPortion(1)
            ),
            cell(
                labeled(
                    "Default Check Frequency",
                    pick_list(new_choices, new_selected, move |c: PriorityChoice| Msg::Site(SiteMsg::Draft(id, DraftField::NewPriority(c.priority))))
                        .padding(5)
                        .text_size(13)
                        .width(Length::Fill)
                        .into(),
                ),
                Length::Fixed(220.0)
            ),
        ]
        .spacing(8);

        let interval_cell = |p: CheckPriority| -> Element<'a, Msg> {
            let hint = LIVE_INTERVAL_DEFAULTS[p.rank()].to_string();
            let input = text_input(&hint, &d.check_every[p.rank()])
                .on_input(move |v| Msg::Site(SiteMsg::Draft(id, DraftField::CheckEvery(p, v))))
                .padding(5)
                .size(13)
                .style(skin::input_required(s, d.check_every_invalid(p)));
            container(column![muted(&s, format!("Check every, {p} (seconds)")), input].spacing(2)).width(Length::FillPortion(1)).into()
        };
        let live_interval_cell: Element<'a, Msg> = {
            let input = text_input("Default", &d.check_every_live)
                .on_input(move |v| Msg::Site(SiteMsg::Draft(id, DraftField::CheckEveryLive(v))))
                .padding(5)
                .size(13)
                .style(skin::input_required(s, d.check_every_live_invalid()));
            container(column![muted(&s, "Check every, while live (seconds)"), input].spacing(2)).width(Length::FillPortion(1)).into()
        };
        let intervals = Row::with_children(CheckPriority::ALL.map(interval_cell).into_iter().chain(std::iter::once(live_interval_cell))).spacing(8);

        let base = layout::base_dir(&d.output, &self.settings.default_output_dir);
        let effective = layout::preview(base, d.folder_layout, &d.name, None).to_string();
        let global = &self.settings.default_output_dir;
        let global_hint = std::path::absolute(global.trim()).map_or_else(|_| global.clone(), |p| p.display().to_string());
        let output_row = row![
            cell(labeled("Output folder", field(&global_hint, &d.output, DraftField::Output)), Length::FillPortion(1)),
            cell(
                column![
                    muted(&s, " "),
                    row![
                        button(btn_label(&s, "Browse").size(12))
                            .on_press(Msg::Site(SiteMsg::BrowseSiteOutput(id)))
                            .padding([6.0, 12.0])
                            .style(skin::btn(s, BtnKind::Ghost)),
                        button(btn_label(&s, "Open").size(12))
                            .on_press(Msg::Site(SiteMsg::OpenSiteOutput(id)))
                            .padding([6.0, 12.0])
                            .style(skin::btn(s, BtnKind::Ghost)),
                    ]
                    .spacing(6),
                ]
                .spacing(2)
                .into(),
                Length::Shrink
            ),
            cell(
                labeled(
                    "Subfolders",
                    pick_list(FolderLayout::ALL, Some(d.folder_layout), move |l| Msg::Site(SiteMsg::Draft(
                        id,
                        DraftField::FolderLayout(l)
                    )))
                    .padding(5)
                    .text_size(13)
                    .width(Length::Fill)
                    .into(),
                ),
                Length::Fixed(200.0)
            ),
            cell(
                labeled(
                    "Effective path",
                    container(muted(&s, effective)).padding([5.0, 0.0]).into()
                ),
                Length::FillPortion(1)
            ),
        ]
        .spacing(8);

        let (video_hint, image_hint) = (crate::gui::player_hint(&self.settings.players.video), crate::gui::player_hint(&self.settings.players.image));
        let player_row = row![
            cell(labeled(crate::gui::VIDEO_PLAYER_LABEL, field(&video_hint, &d.video_player, DraftField::VideoPlayer)), Length::FillPortion(1)),
            cell(labeled(crate::gui::IMAGE_PLAYER_LABEL, field(&image_hint, &d.image_player, DraftField::ImagePlayer)), Length::FillPortion(1)),
        ]
        .spacing(8);

        let timing = row![
            cell(
                labeled(
                    "Consider a stream ended after (minutes)",
                    field(&DEFAULT_END_AFTER_MINUTES.to_string(), &d.end_after, DraftField::EndAfter)
                ),
                Length::FillPortion(1)
            ),
            container(
                toggler(d.auto_suffix)
                    .label("Name restarted recordings _partN")
                    .on_toggle(move |v| Msg::Site(SiteMsg::Draft(id, DraftField::AutoSuffix(v))))
                    .text_size(12)
            )
            .width(Length::FillPortion(2)),
        ]
        .spacing(8)
        .align_y(Alignment::End);

        let split_input = text_input("", &d.split_minutes)
            .on_input(move |v| Msg::Site(SiteMsg::Draft(id, DraftField::SplitMinutes(v))))
            .padding(5)
            .size(13)
            .style(skin::input_required(s, d.split_invalid()));
        let splitting = row![
            container(
                toggler(d.split_enabled)
                    .label("Split recordings")
                    .on_toggle(move |v| Msg::Site(SiteMsg::Draft(id, DraftField::SplitEnabled(v))))
                    .text_size(12)
            )
            .width(Length::Shrink),
            cell(labeled("Split the recording after (minutes)", split_input.into()), Length::Fixed(260.0)),
        ]
        .spacing(24)
        .align_y(Alignment::End);

        let upgrade_quality = toggler(d.upgrade_quality)
            .label("Upgrade quality when available")
            .on_toggle(move |v| Msg::Site(SiteMsg::Draft(id, DraftField::UpgradeQuality(v))))
            .text_size(12);

        let restart_stalled = toggler(d.restart_stalled)
            .label("Restart stalled recordings")
            .on_toggle(move |v| Msg::Site(SiteMsg::Draft(id, DraftField::RestartStalled(v))))
            .text_size(12);

        let quick_check = row![
            container(
                toggler(d.quick_check)
                    .label("Quick check ended streams")
                    .on_toggle(move |v| Msg::Site(SiteMsg::Draft(id, DraftField::QuickCheck(v))))
                    .text_size(12)
            )
            .width(Length::Shrink),
            cell(
                labeled(
                    "Quick check after (seconds)",
                    field(&DEFAULT_QUICK_CHECK_SECS.to_string(), &d.quick_check_secs, DraftField::QuickCheckSecs)
                ),
                Length::Fixed(260.0)
            ),
        ]
        .spacing(24)
        .align_y(Alignment::End);

        let swatch = if d.use_theme_color { s.accent2 } else { skin::parse_hex(&d.color).unwrap_or(s.muted) };
        let mut color_row: Row<'a, Msg> = row![
            muted(&s, "Site color"),
            container(Space::new().width(22).height(22)).style(skin::dot(swatch, 0.0)),
            text_input("#RRGGBB", &d.color)
                .on_input_maybe(
                    (!d.use_theme_color).then(|| move |v: String| Msg::Site(SiteMsg::Draft(id, DraftField::Color(v))))
                )
                .padding(5)
                .size(13)
                .width(100)
                .style(skin::input_required(s, !d.color_ok())),
            toggler(d.use_theme_color)
                .label("Use theme color")
                .on_toggle(move |v| Msg::Site(SiteMsg::Draft(id, DraftField::UseThemeColor(v))))
                .text_size(12),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        for hex in SITE_SWATCHES {
            let c = skin::parse_hex(hex).unwrap_or(s.muted);
            let selected = !d.use_theme_color && skin::parse_hex(&d.color) == Some(c);
            color_row = color_row.push(
                button(Space::new().width(16).height(16))
                    .on_press(Msg::Site(SiteMsg::Draft(id, DraftField::PickColor(hex.to_string()))))
                    .padding(0)
                    .style(skin::swatch(s, c, selected)),
            );
        }
        if !d.color_ok() {
            color_row = color_row.push(muted(&s, "Use a hex color such as #9146FF."));
        }

        let url_row = required_field(
            "URL template (example: https://twitch.tv/{username})",
            &d.url_template,
            DraftField::UrlTemplate,
        );

        let gallery_on = d.gallery_on();
        let gallery_input = |placeholder: &str, value: &str, f: fn(String) -> DraftField, invalid: bool| -> Element<'a, Msg> {
            text_input(if gallery_on { placeholder } else { "" }, if gallery_on { value } else { "" })
                .on_input_maybe(gallery_on.then(|| move |v: String| Msg::Site(SiteMsg::Draft(id, f(v)))))
                .padding(5)
                .size(13)
                .style(skin::input_required(s, invalid && gallery_on))
                .into()
        };
        let stream_pick = pick_list(StreamChecker::ALL, Some(d.stream_checker), move |c| Msg::Site(SiteMsg::Draft(id, DraftField::StreamChecker(c))))
            .padding(5)
            .text_size(13)
            .width(Length::Fill);
        let mut stream_col = column![
            row![
                cell(labeled("Stream checker", stream_pick.into()), Length::Fixed(200.0)),
                cell(
                    labeled(
                        "Path to gallery-dl executable",
                        gallery_input(DEFAULT_GALLERY_DL_EXE, &d.gallery_exe, DraftField::GalleryExe, false)
                    ),
                    Length::FillPortion(1)
                ),
            ]
            .spacing(8),
            row![
                cell(
                    with_copy(
                        "yt-dlp checker arguments ( {urls} = list of streamer's URL, {yt_dlp_dir} = yt-dlp folder )",
                        field(DEFAULT_CHECKER_ARGS, &d.checker, DraftField::Checker),
                        &d.checker,
                        DEFAULT_CHECKER_ARGS,
                    ),
                    Length::FillPortion(1)
                ),
                cell(
                    with_copy(
                        "gallery-dl checker arguments ( {url} = streamer's profile URL )",
                        gallery_input("", &d.gallery_args, DraftField::GalleryArgs, d.gallery_args_missing()),
                        if gallery_on { d.gallery_args.as_str() } else { "" },
                        "",
                    ),
                    Length::FillPortion(1)
                ),
            ]
            .spacing(8),
        ]
        .spacing(2);
        if !d.checker.trim().is_empty() && CheckOutput::detect(&d.checker).is_none() {
            stream_col = stream_col.push(warn_text(&s, CHECKER_FLAG_WARNING));
        }

        let mut recorder_col = column![with_copy(
            "yt-dlp recorder arguments ( {url} = the streamer's URL, {yt_dlp_dir} = yt-dlp folder )",
            field(DEFAULT_RECORDER_ARGS, &d.recorder, DraftField::Recorder),
            &d.recorder,
            DEFAULT_RECORDER_ARGS,
        )]
        .spacing(2);
        if !d.recorder.trim().is_empty() && !has_no_part(&d.recorder) {
            recorder_col = recorder_col.push(
                iced::widget::text("Add --no-part: otherwise the recording file can't be verified, so Open and STALLED checks stay off.")
                    .font(s.font)
                    .size(12)
                    .color(s.warn),
            );
        }

        let count = self
            .settings
            .streamers
            .iter()
            .filter(|x| x.site_id == id)
            .count();
        let log = |label: &'static str, on: bool, f: fn(bool) -> DraftField| {
            toggler(on)
                .label(label)
                .on_toggle(move |v| Msg::Site(SiteMsg::Draft(id, f(v))))
                .text_size(12)
        };
        let mut actions: Row<'a, Msg> = row![
            log("Pause checking", d.paused, DraftField::Paused),
            Space::new().width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        if saved.is_some() {
            actions = actions
                .push(if dirty {
                    chip(s, "unsaved changes", s.warn)
                } else {
                    Space::new().into()
                })
                .push(muted(&s, format!("{count} streamer(s)")))
                .push(
                    button(btn_label(&s, "Save changes").size(13))
                        .on_press_maybe((dirty && valid).then_some(Msg::Site(SiteMsg::SaveSite(id))))
                        .padding([5.0, 12.0])
                        .style(skin::btn(s, BtnKind::Primary)),
                )
                .push(
                    button(t(&s, "Revert").size(13))
                        .on_press_maybe(dirty.then_some(Msg::Site(SiteMsg::RevertSite(id))))
                        .padding([5.0, 12.0])
                        .style(skin::btn(s, BtnKind::Ghost)),
                )
                .push(
                    button(t(&s, "Defaults").size(13))
                        .on_press(Msg::Site(SiteMsg::DefaultsSite(id)))
                        .padding([5.0, 12.0])
                        .style(skin::btn(s, BtnKind::Ghost)),
                );
        } else {
            actions = actions
                .push(
                    button(btn_label(&s, "Add site").size(13))
                        .on_press_maybe(valid.then_some(Msg::Site(SiteMsg::SaveSite(id))))
                        .padding([5.0, 12.0])
                        .style(skin::btn(s, BtnKind::Primary)),
                )
                .push(
                    button(t(&s, "Discard").size(13))
                        .on_press(Msg::Site(SiteMsg::DiscardSite))
                        .padding([5.0, 12.0])
                        .style(skin::btn(s, BtnKind::Ghost)),
                );
        }

        let mut form = Column::new().spacing(6).push(identity).push(intervals).push(output_row).push(player_row);
        if d.folder_layout != FolderLayout::Flat && layout::has_absolute_template(&d.recorder) {
            form = form.push(warn_text(&s, ABSOLUTE_TEMPLATE_WARNING));
        }
        let form = form
            .push(timing)
            .push(splitting)
            .push(upgrade_quality)
            .push(restart_stalled)
            .push(quick_check)
            .push(color_row)
            .push(url_row)
            .push(stream_col)
            .push(recorder_col)
            .push(actions);
        let form = match saved.filter(|site| site.key().is_none()) {
            Some(_) => {
                let confirming = self.site_form.confirm_remove_site == Some(id);
                let mut remove: Row<'a, Msg> = row![Space::new().width(Length::Fill)].spacing(10).align_y(Alignment::Center);
                if confirming {
                    let noun = if count == 1 { "streamer" } else { "streamers" };
                    remove = remove
                        .push(warn_text(&s, format!("Really delete this site and {count} {noun}?")).size(13))
                        .push(
                            button(btn_label(&s, "Yes, delete").size(13))
                                .on_press(Msg::Site(SiteMsg::RemoveSite(id)))
                                .padding([5.0, 12.0])
                                .style(skin::btn(s, BtnKind::Danger)),
                        )
                        .push(
                            button(t(&s, "Cancel").size(13))
                                .on_press(Msg::Site(SiteMsg::AskRemoveSite(None)))
                                .padding([5.0, 12.0])
                                .style(skin::btn(s, BtnKind::Ghost)),
                        );
                } else {
                    remove = remove.push(
                        button(btn_label(&s, "Remove site").size(13))
                            .on_press(Msg::Site(SiteMsg::AskRemoveSite(Some(id))))
                            .padding([5.0, 12.0])
                            .style(skin::btn(s, BtnKind::Danger)),
                    );
                }
                form.push(remove)
            }
            None => form,
        };
        container(form)
            .padding(10)
            .width(Length::Fill)
            .style(skin::card(s, None))
            .into()
    }
}
