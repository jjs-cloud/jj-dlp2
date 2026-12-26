//! The Settings tab.

use super::*;
use crate::gui::update_panel::UpdaterMsg;
use crate::gui::log_panel::LogMsg;
use iced::widget::column;

impl App {
    pub(super) fn settings_tab(&self, s: Skin) -> Element<'_, Msg> {
        let switch = |label: &'static str, which: SettingsTab| {
            let on = self.settings_tab == which;
            let kind = if on { BtnKind::TabActive } else { BtnKind::TabIdle };
            button(t(&s, label).size(13).color(if on { s.bg } else { s.muted }))
                .on_press(Msg::SetSettingsTab(which))
                .padding([6.0, 16.0])
                .style(skin::btn(s, kind))
        };
        let switcher = row![
            switch("Livestreams", SettingsTab::Sites),
            switch("Posts", SettingsTab::Posts),
            switch("Check Frequency", SettingsTab::Frequency),
            switch("Recording Priority", SettingsTab::Priority),
            switch("Rates", SettingsTab::Rates),
            switch("Notifications", SettingsTab::Notifications),
            switch("Web UI", SettingsTab::WebUi),
            switch("General", SettingsTab::General),
            Space::new().width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let switcher = switcher
            .push(
            button(t(&s, "Open settings folder").size(13))
                .on_press(Msg::OpenConfigDir)
                .padding([6.0, 14.0])
                .style(skin::btn(s, BtnKind::Ghost)),
            );
        let body = match self.settings_tab {
            SettingsTab::Sites => self.settings_sites(s),
            SettingsTab::Posts => self.posts_settings(s),
            SettingsTab::Frequency => self.frequency_settings(s),
            SettingsTab::Priority => self.priority_settings(s),
            SettingsTab::Rates => self.rates_settings(s),
            SettingsTab::Notifications => self.notifications_settings(s),
            SettingsTab::General => self.settings_general(s),
            SettingsTab::WebUi => self.web_settings(s),
        };
        column![switcher, body].spacing(12).height(Length::Fill).into()
    }

    pub(super) fn settings_sites(&self, s: Skin) -> Element<'_, Msg> {
        let options = self.settings_site_options();
        let selected = self.settings_site_choice(&options);
        let target = selected.as_ref().map(|o| o.target);
        let picker = pick_list(options, selected, |o: SiteSelOption| Msg::PickSettingsSite(o.target))
            .placeholder("Site")
            .padding(8)
            .text_size(13)
            .width(240);
        let mut col = Column::new().spacing(10).padding(iced::Padding {
            right: 8.0,
            ..Default::default()
        });
        col = col.push(picker);
        match target {
            Some(SiteSel::New) => {
                if let Some(d) = self.drafts.get(&NEW_SITE_ID) {
                    col = col.push(self.site_editor(s, NEW_SITE_ID, None, d));
                }
            }
            Some(SiteSel::Site(id)) => {
                if let (Some(site), Some(d)) = (self.settings.sites.iter().find(|x| x.id == id), self.drafts.get(&id)) {
                    col = col.push(self.site_editor(s, id, Some(site), d));
                }
            }
            _ => {}
        }
        scrollable(col).id(crate::gui::sites_scroll_id()).height(Length::Fill).into()
    }

    /// The Settings > General card (half width, above DISPLAY) with an on/off switch for every built-in site.
    pub(super) fn sites_card(&self, s: Skin) -> Element<'_, Msg> {
        let mut live = column![t(&s, "Livestreams").size(13)].spacing(6);
        for preset in crate::sites::Preset::NAMED {
            let Some(key) = preset.site_key() else { continue };
            live = live.push(
                toggler(!crate::disabled::live(key))
                    .label(crate::sites::new_site(preset).name)
                    .on_toggle(move |on| Msg::SetLiveSiteOff(key, !on))
                    .text_size(12),
            );
        }
        let mut posts = column![t(&s, "Posts").size(13)].spacing(6);
        for preset in crate::posts::Preset::NAMED {
            let Some(key) = preset.site_key() else { continue };
            let switch = toggler(!crate::disabled::posts(key))
                .label(preset.label())
                .on_toggle(move |on| Msg::SetPostsSiteOff(key, !on))
                .text_size(12);
            if matches!(preset, crate::posts::Preset::Instagram) {
                posts = posts.push(
                    row![switch, muted(&s, "(Disabled due to the service banning accounts)")]
                        .spacing(6)
                        .align_y(Alignment::Center),
                );
            } else {
                posts = posts.push(switch);
            }
        }
        let col = column![
            self.section_title(s, "ENABLE/DISABLE SITES"),
            muted(&s, "A switched-off site is hidden everywhere and nothing is checked, recorded or downloaded for it; switching off a Livestreams site stops its recordings. Its saved sites, streamers, accounts and library are kept."),
            row![live.width(Length::FillPortion(1)), posts.width(Length::FillPortion(1))].spacing(24),
        ]
        .spacing(8);
        card_box(s, col)
    }

    pub(super) fn settings_general(&self, s: Skin) -> Element<'_, Msg> {
        let mut col = Column::new().spacing(12).padding(iced::Padding {
            right: 8.0,
            ..Default::default()
        });

        let folders = column![
            self.section_title(s, "FOLDERS"),
            muted(&s, "Global output folder, used by any site that has no output folder of its own."),
            row![
                text_input(&self.default_out, &self.global_drafts.out)
                    .on_input(Msg::GlobalOutEdit)
                    .on_submit(Msg::GlobalOutSave)
                    .padding(8)
                    .style(skin::input(s)),
                button(btn_label(&s, "Browse").size(13))
                    .on_press(Msg::BrowseGlobalOut)
                    .padding([8.0, 16.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
                button(btn_label(&s, "Open").size(13))
                    .on_press(Msg::OpenGlobalOut)
                    .padding([8.0, 16.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
                button(btn_label(&s, "Save").size(13))
                    .on_press_maybe(
                        (self.global_drafts.out.trim() != self.settings.default_output_dir)
                            .then_some(Msg::GlobalOutSave)
                    )
                    .padding([8.0, 16.0])
                    .style(skin::btn(s, BtnKind::Primary)),
            ]
            .spacing(8),
        ]
        .spacing(8);
        col = col.push(card_box(s, folders));
        col = col.push(self.drives_card(s));

        let players_dirty = self.global_drafts.video_player.trim() != self.settings.players.video
            || self.global_drafts.image_player.trim() != self.settings.players.image;
        let players = column![
            self.section_title(s, "PLAYERS"),
            t(&s, "Video player").size(13),
            muted(&s, crate::gui::VIDEO_PLAYER_NOTE),
            text_input(&crate::gui::player_hint(""), &self.global_drafts.video_player)
                .on_input(Msg::GlobalVideoPlayerEdit)
                .on_submit(Msg::GlobalPlayersSave)
                .padding(8)
                .style(skin::input(s)),
            t(&s, "Image viewer").size(13),
            muted(&s, crate::gui::IMAGE_PLAYER_NOTE),
            row![
                text_input(&crate::gui::player_hint(""), &self.global_drafts.image_player)
                    .on_input(Msg::GlobalImagePlayerEdit)
                    .on_submit(Msg::GlobalPlayersSave)
                    .padding(8)
                    .style(skin::input(s)),
                button(btn_label(&s, "Save").size(13))
                    .on_press_maybe(players_dirty.then_some(Msg::GlobalPlayersSave))
                    .padding([8.0, 16.0])
                    .style(skin::btn(s, BtnKind::Primary)),
            ]
            .spacing(8),
        ]
        .spacing(8);
        col = col.push(card_box(s, players));

        let row_size = |label: &'static str, value: f32, on_change: fn(f32) -> Msg| {
            row![
                t(&s, label).size(13).width(150),
                slider(
                    prefs::ROW_MIN_LIMIT..=prefs::ROW_MAX_LIMIT,
                    value,
                    on_change
                )
                .step(1.0_f32)
                .on_release(Msg::SaveRowRange)
                .width(Length::Fill),
                muted(&s, format!("{value:.0} px")).width(90),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
        };
        let compact_col = row![
            t(&s, "Column Width Min").size(13).width(150),
            slider(
                prefs::COL_W_MIN_LIMIT..=prefs::COL_W_MAX_LIMIT,
                self.appearance.compact_col_w,
                Msg::SetCompactColWidth
            )
            .step(10.0_f32)
            .on_release(Msg::SaveCompactColWidth)
            .width(Length::Fill),
            muted(&s, format!("{:.0} px", self.appearance.compact_col_w)).width(90),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        let name_clip = row![
            t(&s, "Name Length").size(13).width(150),
            slider(
                prefs::NAME_CLIP_MIN_LIMIT..=prefs::NAME_CLIP_MAX_LIMIT,
                self.name_clip,
                Msg::SetNameClip
            )
            .step(1.0_f32)
            .on_release(Msg::SaveNameClip)
            .width(Length::Fill),
            muted(&s, format!("{:.0} chars", self.name_clip)).width(90),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        let log_lines = row![
            t(&s, "Buffer Length").size(13).width(150),
            slider(prefs::LOG_LINES_MIN_LIMIT..=prefs::LOG_LINES_MAX_LIMIT, self.log_panel.lines, Msg::SetLogLines)
                .step(100.0_f32)
                .on_release(Msg::SaveLogLines)
                .width(Length::Fill),
            muted(&s, format!("{:.0} lines", self.log_panel.lines)).width(90),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        let full_col = row![
            t(&s, "Column Width Min").size(13).width(150),
            slider(
                prefs::COL_W_MIN_LIMIT..=prefs::COL_W_MAX_LIMIT,
                self.appearance.full_col_w,
                Msg::SetFullColWidth
            )
            .step(10.0_f32)
            .on_release(Msg::SaveFullColWidth)
            .width(Length::Fill),
            muted(&s, format!("{:.0} px", self.appearance.full_col_w)).width(90),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        let compact = column![
            row![
                self.section_title(s, "FULL VIEW"),
                Space::new().width(Length::Fill),
                button(t(&s, "Reset").size(12))
                    .on_press(Msg::ResetFullView)
                    .padding([5.0, 10.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            ]
            .align_y(Alignment::Center),
            full_col,
            Space::new().height(8),
            row![
                self.section_title(s, "COMPACT VIEW"),
                Space::new().width(Length::Fill),
                button(t(&s, "Reset").size(12))
                    .on_press(Msg::ResetRowRange)
                    .padding([5.0, 10.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            ]
            .align_y(Alignment::Center),
            row_size("Row Size Max", self.appearance.row_max, Msg::SetRowMax),
            row_size("Row Size Min", self.appearance.row_min, Msg::SetRowMin),
            compact_col,
            name_clip,
        ]
        .spacing(8);

        let updates = column![
            row![
                self.section_title(s, "UPDATES"),
                Space::new().width(Length::Fill),
                button(t(&s, "What's new").size(12))
                    .on_press(Msg::Updater(UpdaterMsg::ShowChangelog))
                    .padding([5.0, 10.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
                button(t(&s, "Check now").size(12))
                    .on_press(Msg::Updater(UpdaterMsg::CheckNow))
                    .padding([5.0, 10.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            toggler(self.updates.config.enabled)
                .label("Check for updates automatically")
                .on_toggle(|on| Msg::Updater(UpdaterMsg::SetChecks(on)))
                .text_size(12),
            toggler(self.updates.config.include_rc)
                .label("Include release candidates")
                .on_toggle(|on| Msg::Updater(UpdaterMsg::SetIncludeRc(on)))
                .text_size(12),
            muted(&s, format!("Running v{}. Automatic checks run every 6 hours.", crate::policy::update::CURRENT)),
        ]
        .spacing(8);

        let log_card = column![
            row![
                self.section_title(s, "LOG"),
                Space::new().width(Length::Fill),
                button(t(&s, "Reset colors").size(12))
                    .on_press(Msg::LogPanel(LogMsg::ResetWords))
                    .padding([5.0, 10.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            ]
            .align_y(Alignment::Center),
            muted(&s, "Lines shown in the Log tab. Recent history is saved to ui.log.txt and reloaded at startup."),
            log_lines,
            Space::new().height(4),
            muted(&s, "Engine log messages containing a word are colored, unless they also contain one of that color's not words. Words are not case sensitive; red wins over amber, and amber over green."),
            self.log_word_row(s, "Red words", s.danger, WordList::Error),
            self.log_word_row(s, "Red not words", s.danger, WordList::ErrorNot),
            self.log_word_row(s, "Amber words", s.warn, WordList::Warn),
            self.log_word_row(s, "Amber not words", s.warn, WordList::WarnNot),
            self.log_word_row(s, "Green words", s.live, WordList::Good),
            self.log_word_row(s, "Green not words", s.live, WordList::GoodNot),
        ]
        .spacing(8);

        let window = column![
            row![
                self.section_title(s, "WINDOW"),
                Space::new().width(Length::Fill),
                button(t(&s, "Reset").size(12))
                    .on_press(Msg::ResetWindowSize)
                    .padding([5.0, 10.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            ]
            .align_y(Alignment::Center),
            toggler(self.display_prefs.remember_size)
                .label("Remember window size")
                .on_toggle(Msg::SetRememberSize)
                .text_size(12),
            muted(&s, "Reopens at the size the window had when the app last closed. Reset restores the default size now."),
        ]
        .spacing(8);

        let outline = column![
            self.section_title(s, "CHECKING OUTLINE"),
            toggler(self.appearance.outline_streamers)
                .label("Outline the streamer being checked")
                .on_toggle(Msg::SetOutlineStreamers)
                .text_size(12),
            toggler(self.appearance.outline_posts)
                .label("Outline the account being checked on Posts")
                .on_toggle(Msg::SetOutlinePosts)
                .text_size(12),
            muted(&s, "Pulses a border around the streamer or account the checker is on right now."),
        ]
        .spacing(8);

        let graphics = column![
            self.section_title(s, "GRAPHICS"),
            toggler(self.display_prefs.animations)
                .label("Enable animations")
                .on_toggle(Msg::SetAnimations)
                .text_size(12),
            toggler(self.display_prefs.vsync)
                .label("Enable vsync")
                .on_toggle(Msg::SetVsync)
                .text_size(12),
            toggler(self.display_prefs.antialiasing)
                .label("Enable antialiasing")
                .on_toggle(Msg::SetAntialiasing)
                .text_size(12),
            muted(&s, "Restart jj-dlp to apply vsync and antialiasing."),
        ]
        .spacing(8);

        let startup = column![
            self.section_title(s, "STARTUP"),
            toggler(self.settings.startup_delay.live)
                .label("Delay checking livestreams on startup")
                .on_toggle(Msg::SetDelayLive)
                .text_size(12),
            toggler(self.settings.startup_delay.posts)
                .label("Delay checking posts on startup")
                .on_toggle(Msg::SetDelayPosts)
                .text_size(12),
            muted(&s, "Waits half of the check interval, then checks at a random time in the other half. Applies the next time jj-dlp starts."),
        ]
        .spacing(8);

        let ui_scale_row: Element<'_, Msg> = if self.appearance.ui_scale_auto {
            muted(&s, format!("Using {:.0}% for this monitor.", self.appearance.auto_scale * 100.0)).into()
        } else {
            row![
                t(&s, "Scale").size(13).width(150),
                slider(prefs::UI_SCALE_MIN..=prefs::UI_SCALE_MAX, self.appearance.ui_scale_draft, Msg::SetUiScale)
                    .step(0.05_f32)
                    .on_release(Msg::ApplyUiScale)
                    .width(Length::Fill),
                muted(&s, format!("{:.0}%", self.appearance.ui_scale_draft * 100.0)).width(90),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        };
        let display = column![
            row![
                self.section_title(s, "DISPLAY"),
                Space::new().width(Length::Fill),
                button(t(&s, "Reset").size(12))
                    .on_press(Msg::ResetUiScale)
                    .padding([5.0, 10.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            ]
            .align_y(Alignment::Center),
            toggler(self.appearance.ui_scale_auto)
                .label("Automatic UI scale")
                .on_toggle(Msg::SetUiScaleAuto)
                .text_size(12),
            ui_scale_row,
            muted(&s, "Scales the whole window. Automatic sizes it for the monitor the window opens on."),
        ]
        .spacing(8);

        let compact = card_box(s, compact);
        let display = card_box(s, display);
        let sites = self.sites_card(s);
        let updates = card_box(s, updates);
        let startup = card_box(s, startup);
        let window = card_box(s, window);
        let outline = card_box(s, outline);
        let graphics = card_box(s, graphics);
        let log_card = card_box(s, log_card);
        if self.display_prefs.win_w >= 1000.0 {
            let left = column![compact, log_card, graphics].spacing(12).width(Length::Fill);
            let right = column![sites, display, updates, startup, window, outline].spacing(12).width(Length::Fill);
            col = col.push(row![left, right].spacing(12));
        } else {
            col = col.push(compact).push(sites).push(display).push(updates).push(startup).push(window).push(outline).push(graphics).push(log_card);
        }
        scrollable(col).height(Length::Fill).into()
    }
}
