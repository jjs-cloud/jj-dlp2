//! The list of running recorder processes and their output.

use super::*;
use iced::widget::column;

impl App {
    pub(super) fn processes(&self, s: Skin) -> Element<'_, Msg> {
        let mut col = Column::new().spacing(6).padding(iced::Padding {
            right: 8.0,
            ..Default::default()
        });
        col = col.push(self.section_title(s, "PROCESSES"));
        if self.processes.is_empty() {
            col = col.push(
                container(muted(
                    &s,
                    "No active recordings. Streams are recorded automatically when they go live.",
                ))
                .padding(16)
                .width(Length::Fill)
                .style(skin::card(s, None)),
            );
        } else {
            col = col.push(self.proc_summary(s));
            col = col.push(self.proc_header(s));
            for p in self.processes.values() {
                col = col.push(self.proc_line(s, p));
                if self.expanded_procs.contains(&p.id) {
                    col = col.push(self.proc_detail(s, p));
                }
            }
        }
        scrollable(col).height(Length::Fill).into()
    }

    pub(super) fn proc_summary(&self, s: Skin) -> Element<'_, Msg> {
        let (cpu, mem) = self.processes.values().fold((0.0_f32, 0_u64), |(c, m), p| {
            let (pc, pm) = proc_totals(p);
            (c + pc, m + pm)
        });
        container(
            row![
                t(&s, format!("{} recording(s)", self.processes.len())).size(13),
                muted(&s, format!("CPU {cpu:.1}% total")),
                muted(&s, format!("MEM {} total", fmt_mem(mem))),
                Space::new().width(Length::Fill),
                muted(&s, "Click a row for PIDs and the full command line."),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .padding([8.0, 14.0])
        .width(Length::Fill)
        .style(skin::inset(s))
        .into()
    }

    pub(super) fn proc_header(&self, s: Skin) -> Element<'_, Msg> {
        let h = |label: &'static str| -> Text<'static> {
            iced::widget::text(label)
                .font(s.font)
                .size(11)
                .color(s.muted)
        };
        container(
            row![
                Space::new().width(10),
                container(h("STREAMER")).width(Length::FillPortion(3)),
                container(h("SITE")).width(PW_SITE),
                container(h("STATE")).width(PW_STATE),
                container(h("UPTIME")).width(PW_UP),
                container(h("YT-DLP CPU · MEM")).width(PW_YT),
                container(h("FFMPEG CPU · MEM")).width(PW_FF),
                container(h("LAST OUTPUT")).width(Length::FillPortion(4)),
                Space::new().width(PW_OPEN),
            ]
            .spacing(8),
        )
        .padding([0.0, 12.0])
        .into()
    }

    pub(super) fn proc_row<'a>(
        &self,
        s: Skin,
        label: &'a str,
        color: Color,
        p: &ProcSample,
    ) -> Element<'a, Msg> {
        row![
            container(iced::widget::text(label).font(s.font).size(12).color(color)).width(88),
            iced::widget::text(format!("PID {}", p.pid))
                .font(s.font)
                .size(12)
                .color(s.text)
                .width(96),
            iced::widget::text(format!("CPU {:.1}%", p.cpu_percent))
                .font(s.font)
                .size(12)
                .color(s.text)
                .width(96),
            iced::widget::text(format!("MEM {}", fmt_mem(p.mem_bytes)))
                .font(s.font)
                .size(12)
                .color(s.text),
        ]
        .spacing(8)
        .into()
    }

    pub(super) fn proc_line<'a>(&'a self, s: Skin, p: &'a ProcessInfo) -> Element<'a, Msg> {
        let ph = self.pulse();
        let (state_label, state_color) = match p.state {
            RecorderState::Starting => ("STARTING".to_string(), s.warn),
            RecorderState::Running => ("RUNNING".to_string(), s.accent),
            RecorderState::Stopping => ("STOPPING".to_string(), s.warn),
            RecorderState::Exited(code) => (
                format!("EXITED {}", code.map_or("?".into(), |c| c.to_string())),
                s.muted,
            ),
        };
        let glow = match p.state {
            RecorderState::Exited(_) => 0.0,
            _ => 0.4 + 0.6 * ph,
        };
        let stalled = self.recording_stalled(p.id);
        let tint = if stalled { s.danger } else { state_color };
        let mut state_chips: Row<'a, Msg> =
            Row::new().spacing(6).align_y(Alignment::Center).push(chip(s, state_label, state_color));
        if stalled {
            let label = format!("STALLED {}×", self.stall_count(p.streamer_id));
            state_chips = state_chips.push(warn_chip(s, label, s.danger, 11.0, [3.0, 10.0], p.streamer_id, WarningChip::Stalled));
        }
        let yt = p.ytdlp.as_ref().or(p.root.as_ref());
        let yt_text = yt.map_or("—".to_string(), |y| {
            format!("{:.1}% · {}", y.cpu_percent, fmt_mem(y.mem_bytes))
        });
        let ff_text = if p.ffmpeg.is_empty() {
            "—".to_string()
        } else {
            let cpu: f32 = p.ffmpeg.iter().map(|f| f.cpu_percent).sum();
            let mem: u64 = p.ffmpeg.iter().map(|f| f.mem_bytes).sum();
            format!("{cpu:.1}% · {}", fmt_mem(mem))
        };
        let cell = |v: String, w: u32| -> iced::widget::Container<'a, Msg> {
            container(
                iced::widget::text(v)
                    .font(s.font)
                    .size(12)
                    .color(s.text)
                    .wrapping(Wrapping::None),
            )
            .width(w)
            .clip(true)
        };
        let site_color = self
            .settings
            .streamers
            .iter()
            .find(|x| x.id == p.streamer_id)
            .and_then(|st| self.settings.sites.iter().find(|x| x.id == st.site_id))
            .map_or(s.accent2, |site| s.site_color(site.color.as_deref()));
        let line = row![
            dot(s, tint, glow),
            container(
                iced::widget::text(clip(&p.streamer_name, 28))
                    .font(s.font)
                    .size(13)
                    .color(s.text)
                    .wrapping(Wrapping::None)
            )
            .width(Length::FillPortion(3))
            .clip(true),
            container(chip(s, clip(&p.site_name, 12), site_color))
                .width(PW_SITE)
                .clip(true),
            container(state_chips).width(PW_STATE),
            cell(fmt_dur(p.uptime_secs), PW_UP),
            cell(yt_text, PW_YT),
            cell(ff_text, PW_FF),
            container(
                iced::widget::text(p.last_line.as_str())
                    .font(s.font)
                    .size(12)
                    .color(s.muted)
                    .wrapping(Wrapping::None)
            )
            .width(Length::FillPortion(4))
            .clip(true),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let open = self.expanded_procs.contains(&p.id);
        let tile = button(line)
            .on_press(Msg::ToggleProc(p.id))
            .padding([6.0, 12.0])
            .width(Length::Fill)
            .style(skin::tile(
                s,
                if matches!(p.state, RecorderState::Exited(_)) {
                    s.muted
                } else {
                    tint
                },
                open,
            ));
        let open_file = button(container(btn_label(&s, "Open").size(12)).center_x(Length::Fill))
            .on_press_maybe(self.recording_openable(p.id).then_some(Msg::OpenRecording(p.id)))
            .padding([6.0, 0.0])
            .width(PW_OPEN)
            .style(skin::btn(s, BtnKind::Ghost));
        row![tile, open_file].spacing(8).align_y(Alignment::Center).into()
    }

    pub(super) fn proc_detail<'a>(&'a self, s: Skin, p: &'a ProcessInfo) -> Element<'a, Msg> {
        let mut body = Column::new().spacing(5);
        if p.has_bootloader {
            if let Some(root) = &p.root {
                body = body.push(self.proc_row(s, "bootloader", s.muted, root));
            }
        }
        match p.ytdlp.as_ref().or(p.root.as_ref()) {
            Some(y) => body = body.push(self.proc_row(s, "yt-dlp", s.accent, y)),
            None => body = body.push(muted(&s, "yt-dlp: resolving process…")),
        }
        for f in &p.ffmpeg {
            body = body.push(self.proc_row(s, "ffmpeg", s.accent2, f));
        }
        if p.ffmpeg.is_empty() && matches!(p.state, RecorderState::Running) {
            body = body.push(muted(&s, "ffmpeg: not running"));
        }
        for o in &p.other {
            body = body.push(self.proc_row(s, "other", s.muted, o));
        }
        if matches!(p.state, RecorderState::Exited(_)) {
            body = body.push(muted(
                &s,
                "Root process exited; confirming every child process is gone.",
            ));
        }
        let output = self.output.get(&p.id).filter(|l| !l.text.is_empty());
        if let Some(log) = output {
            body = body.push(self.output_panel(s, p.id, log));
        }
        if !p.last_line.is_empty() {
            let line = iced::widget::text(p.last_line.as_str()).font(s.font).size(12).color(s.text);
            let inner: Element<'a, Msg> = if output.is_some() {
                column![muted(&s, "Last line"), line].spacing(4).into()
            } else {
                line.into()
            };
            body = body.push(container(inner).padding([6.0, 10.0]).width(Length::Fill).style(skin::inset(s)));
        }
        body = body.push(muted(&s, p.cmdline.as_str()));
        container(body)
            .padding([8.0, 14.0])
            .width(Length::Fill)
            .style(skin::inset(s))
            .into()
    }

    /// The scrollable command output of a recording, with wrap and copy controls.
    pub(super) fn output_panel<'a>(&'a self, s: Skin, id: RecorderId, log: &'a OutputLog) -> Element<'a, Msg> {
        let wrap = self.wrap_output;
        let lines = iced::widget::text(log.text.as_str()).font(s.font).size(12).color(s.text).wrapping(if wrap {
            Wrapping::WordOrGlyph
        } else {
            Wrapping::None
        });
        let pad = iced::Padding { right: 12.0, bottom: if wrap { 0.0 } else { 12.0 }, ..iced::Padding::ZERO };
        let scroll = scrollable(container(lines).padding(pad)).width(Length::Fill).anchor_bottom();
        let scroll = if wrap {
            scroll
        } else {
            scroll.direction(scrollable::Direction::Both {
                vertical: scrollable::Scrollbar::default(),
                horizontal: scrollable::Scrollbar::default(),
            })
            .anchor_bottom()
        };
        let header = row![
            muted(&s, "Output"),
            Space::new().width(Length::Fill),
            toggler(wrap).label("Wrap").on_toggle(Msg::SetWrapOutput).text_size(12),
            button(btn_label(&s, "Copy").size(12))
                .on_press(Msg::CopyOutput(id))
                .padding([3.0, 10.0])
                .style(skin::btn(s, BtnKind::Ghost)),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        container(column![header, container(scroll).max_height(300.0)].spacing(6))
            .padding([6.0, 10.0])
            .width(Length::Fill)
            .style(skin::inset(s))
            .into()
    }
}
