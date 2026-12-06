//! View of the experimental Rates settings tab.

use super::rates::{PacingDraft, RatesMsg};
use super::skin::{self, BtnKind, Skin};
use super::view::{btn_label, card_box, chip, muted, t, warn_text};
use super::{App, Msg};
use crate::rates::advice::{self, Row, Status};
use crate::rates::args::Tool;
use crate::rates::cost::{self, Purpose, Sev};
use crate::rates::store::{self, Area};
use iced::widget::{Column, Space, button, column, container, pick_list, row, scrollable, text_input, toggler};
use iced::{Alignment, Color, Element, Length};

const W_SITE: f32 = 150.0;
const W_CHECK: f32 = 150.0;
const W_REQ: f32 = 64.0;
const W_MEAS: f32 = 92.0;
const W_ACT: f32 = 64.0;
const W_WAIT: f32 = 96.0;
const W_HOUR: f32 = 104.0;
const W_TIME: f32 = 80.0;
/// Runs in a row above the baseline that can be chosen as the alert point.
const CREEP_CHOICES: [u32; 6] = [3, 5, 8, 10, 15, 20];
/// Runs in 24 hours that can be chosen as the limit for reading page scripts.
const SCRIPT_CHOICES: [u32; 5] = [1, 2, 3, 5, 8];
/// Lines of a calibration shown in the detail panel.
const SHOWN_LINES: usize = 14;

fn send(m: RatesMsg) -> Msg {
    Msg::Rates(m)
}

fn sev_color(s: &Skin, sev: Sev) -> Color {
    match sev {
        Sev::High => s.danger,
        Sev::Warn => s.warn,
        Sev::Info => s.accent2,
    }
}

fn status_color(s: &Skin, st: Status) -> Color {
    match st {
        Status::Ok => s.live,
        Status::Idle | Status::Learning(_) => s.muted,
        Status::Slow | Status::Failing => s.warn,
        Status::Large | Status::TooMany | Status::Timeout => s.danger,
    }
}

fn ago(at: u64) -> String {
    let d = crate::api::now_secs().saturating_sub(at);
    if d < 60 {
        format!("{d}s ago")
    } else if d < 3600 {
        format!("{}m ago", d / 60)
    } else {
        format!("{}h ago", d / 3600)
    }
}

fn num_range(lo: f64, hi: f64, open: bool) -> String {
    let plus = if open { "+" } else { "" };
    if (hi - lo).abs() < 0.5 { format!("{lo:.0}{plus}") } else { format!("{lo:.0}-{hi:.0}{plus}") }
}

fn wait_text(r: &Row) -> String {
    let c = &r.cost;
    if c.sleep_hi <= 0.0 {
        return "none".into();
    }
    let base = if (c.sleep_hi - c.sleep_lo).abs() < 0.05 { format!("{} s", c.sleep_hi) } else { format!("{}-{} s", c.sleep_lo, c.sleep_hi) };
    if c.sleep_source.starts_with("built") { format!("{base} (built in)") } else { base }
}

fn kv<'a>(s: &Skin, k: &str, v: String) -> Element<'a, Msg> {
    row![muted(s, k.to_string()).width(230), t(s, v).size(12)].spacing(8).into()
}

fn small_button<'a>(s: Skin, label: &str, kind: BtnKind, msg: Option<Msg>) -> Element<'a, Msg> {
    button(btn_label(&s, label.to_string()).size(12)).on_press_maybe(msg).padding([5.0, 12.0]).style(skin::btn(s, kind)).into()
}

impl App {
    pub(super) fn rates_settings(&self, s: Skin) -> Element<'_, Msg> {
        let rows = self.rates_rows();
        let snap = store::snapshot();
        let mut body: Column<'_, Msg> = Column::new().spacing(12).padding(iced::Padding { right: 8.0, ..Default::default() });
        body = body.push(card_box(s, self.rates_header(s, &rows, snap.alerts.len())));
        if !snap.alerts.is_empty() {
            body = body.push(card_box(s, rates_alerts(s, &snap.alerts)));
        }
        body = body.push(card_box(s, self.rates_table(s, &rows)));
        if let Some(r) = self.rates.selected.and_then(|k| rows.iter().find(|r| r.key == k)) {
            body = body.push(card_box(s, self.rates_detail(s, r)));
        }
        if !snap.downloads.is_empty() {
            body = body.push(card_box(s, rates_downloads(s, &snap)));
        }
        body = body.push(card_box(s, rates_counting(s, &snap.settings)));
        body = body.push(card_box(s, self.rates_calculator(s)));
        scrollable(body).height(Length::Fill).into()
    }

    fn rates_header(&self, s: Skin, rows: &[Row], alerts: usize) -> Element<'_, Msg> {
        let total: f64 = rows.iter().map(|r| (r.req_per_hour.0 + r.req_per_hour.1) / 2.0).sum();
        let learning = rows.iter().filter(|r| matches!(r.stats.status, Status::Learning(_) | Status::Idle)).count();
        let bad = rows.iter().filter(|r| r.stats.status.is_bad()).count();
        let summary = format!("{} checks · about {:.0} requests per hour in total (estimated from your options) · {} learning · {} need attention · {} alerts", rows.len(), total, learning, bad, alerts);
        let top = row![
            self.section_title(s, "REQUEST RATES (EXPERIMENTAL)"),
            Space::new().width(Length::Fill),
            small_button(s, "Run all baselines", BtnKind::Ghost, Some(send(RatesMsg::CalibrateAll))),
            small_button(s, "Clear alerts", BtnKind::Ghost, (alerts > 0).then(|| send(RatesMsg::ClearAlerts))),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let mut c: Column<'_, Msg> = column![
            top,
            muted(&s, "Requests per check are estimated from the yt-dlp 2026.11.23 and gallery-dl 1.32.21 extractors and the options in each site's command."),
            muted(&s, "Baseline: Run baseline runs a check's exact command once with --verbose and counts its real requests. Every later run is counted too, and an alert is raised when runs make more requests than the baseline."),
            muted(&s, "Without a baseline, the app learns one from the first 10 counted runs. It also flags runs whose time, output size or entry count is far above the usual."),
            t(&s, summary).size(13),
        ]
        .spacing(6);
        if !self.rates.status.is_empty() {
            c = c.push(warn_text(&s, self.rates.status.clone()));
        }
        c.into()
    }

    fn rates_table(&self, s: Skin, rows: &[Row]) -> Element<'_, Msg> {
        let mut col: Column<'_, Msg> = column![
            self.section_title(s, "WHAT EACH CHECK REQUESTS"),
            muted(&s, "One line per configured check, using its current options. Requests are per streamer or per account. Select a line for the breakdown, recommendations and fixes."),
        ]
        .spacing(6);
        if rows.is_empty() {
            return col.push(muted(&s, "No sites with streamers or accounts yet.")).into();
        }
        let head = row![
            muted(&s, "Site").width(W_SITE),
            muted(&s, "Check").width(W_CHECK),
            muted(&s, "Requests").width(W_REQ),
            muted(&s, "Last / baseline").width(W_MEAS),
            muted(&s, "Extra live").width(W_ACT),
            muted(&s, "Waits").width(W_WAIT),
            muted(&s, "Per hour").width(W_HOUR),
            muted(&s, "Avg time").width(W_TIME),
            muted(&s, "Status"),
        ]
        .spacing(8)
        .padding([0.0, 10.0]);
        col = col.push(head);
        let mut last = String::new();
        for r in rows {
            if r.platform != last {
                last = r.platform.clone();
                let sum: f64 = rows.iter().filter(|x| x.platform == r.platform).map(|x| (x.req_per_hour.0 + x.req_per_hour.1) / 2.0).sum();
                col = col.push(row![t(&s, r.platform_label.clone()).size(13).color(s.accent2), muted(&s, format!("about {sum:.0} requests per hour combined"))].spacing(10).align_y(Alignment::Center));
            }
            col = col.push(self.rates_line(s, r));
        }
        col.into()
    }

    fn rates_line(&self, s: Skin, r: &Row) -> Element<'_, Msg> {
        let selected = self.rates.selected == Some(r.key);
        let hour = num_range(r.req_per_hour.0, r.req_per_hour.1, r.cost.unbounded);
        let time = r.stats.avg_secs.map_or("-".to_string(), store::fmt_secs);
        let mut cells = row![
            btn_label(&s, r.site.clone()).size(12).width(W_SITE),
            btn_label(&s, r.check.clone()).size(12).width(W_CHECK),
            btn_label(&s, r.cost.range_text()).size(12).width(W_REQ),
            btn_label(&s, measured_text(r)).size(12).width(W_MEAS),
            btn_label(&s, r.cost.active_text()).size(12).width(W_ACT),
            btn_label(&s, wait_text(r)).size(12).width(W_WAIT),
            btn_label(&s, hour).size(12).width(W_HOUR),
            btn_label(&s, time).size(12).width(W_TIME),
            chip(s, r.stats.status.label(), status_color(&s, r.stats.status)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if r.stats.streak > 0 {
            cells = cells.push(chip(s, format!("{} over baseline in a row", r.stats.streak), s.warn));
        }
        if r.stats.scripts_day > r.stats.scripts_limit {
            cells = cells.push(chip(s, format!("{} script reads a day", r.stats.scripts_day), s.warn));
        }
        if let Some(worst) = r.worst().filter(|w| *w >= Sev::Warn) {
            cells = cells.push(chip(s, format!("{} finding(s)", r.findings.len()), sev_color(&s, worst)));
        }
        let kind = if selected { BtnKind::TabActive } else { BtnKind::Ghost };
        button(cells).on_press(send(RatesMsg::Select(r.key))).width(Length::Fill).padding([6.0, 10.0]).style(skin::btn(s, kind)).into()
    }

    fn rates_detail(&self, s: Skin, r: &Row) -> Element<'_, Msg> {
        let mut c: Column<'_, Msg> = Column::new().spacing(10);
        c = c.push(self.section_title(s, "DETAILS"));
        c = c.push(t(&s, format!("{} · {} · {}", r.platform_label, r.site, r.check)).size(14));
        c = c.push(muted(&s, format!("Command: {} {}", r.tool.label(), r.args)));
        c = c.push(muted(&s, format!("Sample target: {}", r.sample_url)));
        for run in &r.running {
            c = c.push(warn_text(&s, format!("Running now: {} for {}", if run.subject.is_empty() { "batch".to_string() } else { run.subject.clone() }, store::fmt_secs(run.secs))));
        }

        c = c.push(self.section_title(s, "REQUESTS"));
        let per = r.per;
        c = c.push(kv(&s, &format!("Per {per}"), format!("{} requests when idle, {} extra when live or new", r.cost.range_text(), r.cost.active_text())));
        if !r.cost.known {
            c = c.push(warn_text(&s, "No extractor model for this site: these numbers are assumptions."));
        }
        for l in &r.cost.lines {
            c = c.push(row![muted(&s, num_range(l.lo as f64, l.hi as f64, false)).width(60), t(&s, l.what.clone()).size(12)].spacing(8));
        }
        for l in &r.cost.active_lines {
            c = c.push(row![muted(&s, format!("+{}", num_range(l.lo as f64, l.hi as f64, false))).width(60), t(&s, l.what.clone()).size(12)].spacing(8));
        }
        c = c.push(kv(&s, &format!("Per run ({} {per}s)", r.items), format!("{} requests", num_range(r.req_per_run.0, r.req_per_run.1, r.cost.unbounded))));
        c = c.push(kv(&s, "Waits between requests", if r.cost.sleep_hi > 0.0 { format!("{} ({})", wait_text(r), r.cost.sleep_source) } else { "none".into() }));

        c = c.push(self.section_title(s, "TIME AND RATE"));
        let measured = r.calib.as_ref().is_some_and(|k| k.error.is_none() && k.requests > 0 && r.calib_fresh);
        c = c.push(kv(&s, "Time per request", format!("{} ({})", store::fmt_secs(r.per_request_secs), if measured { "measured by calibration" } else { "assumed until calibrated" })));
        c = c.push(kv(&s, &format!("Time per {per}"), format!("{} ({})", store::fmt_secs(r.per_item_secs), if r.stats.avg_secs.is_some() { "average of your runs" } else { "modelled" })));
        c = c.push(kv(&s, "One round", store::fmt_secs(r.run_secs)));
        c = c.push(kv(&s, "Time between rounds", format!("interval {} + round {} = {}", store::fmt_secs(r.interval_secs as f64), store::fmt_secs(r.run_secs), store::fmt_secs(r.period_secs))));
        c = c.push(kv(&s, "Projected requests per hour", num_range(r.req_per_hour.0, r.req_per_hour.1, r.cost.unbounded)));
        if let Some(o) = r.observed_per_hour {
            c = c.push(kv(&s, "Requests in the last hour (counted when possible)", format!("{o:.0}")));
        }

        c = c.push(self.section_title(s, "MEASURED REQUESTS"));
        c = c.push(rates_measured(&s, r));

        c = c.push(self.section_title(s, "LEARNED BASELINE"));
        c = c.push(rates_baseline(&s, r));

        c = c.push(self.section_title(s, "OPTIONS"));
        for o in &r.opts {
            let mut line: Column<'_, Msg> = column![t(&s, o.text.clone()).size(12).color(s.accent2), muted(&s, o.meaning.clone())].spacing(1);
            if let Some(e) = &o.effect {
                line = line.push(t(&s, format!("Here: {e}")).size(12));
            }
            c = c.push(line);
        }

        c = c.push(self.rates_pacing(s, r));
        c = c.push(self.rates_calibration(s, r));

        c = c.push(self.section_title(s, "RECOMMENDATIONS"));
        if r.findings.is_empty() {
            c = c.push(muted(&s, "Nothing to recommend for this check."));
        }
        for f in &r.findings {
            let mut line: Column<'_, Msg> = column![row![chip(s, f.sev.label(), sev_color(&s, f.sev)), t(&s, f.title.clone()).size(13)].spacing(8).align_y(Alignment::Center), muted(&s, f.detail.clone())].spacing(3);
            if let Some((label, fix)) = &f.fix {
                line = line.push(small_button(s, label, BtnKind::Primary, Some(send(RatesMsg::Apply(fix.clone())))));
            }
            c = c.push(line);
        }
        c = c.push(row![small_button(s, "Forget learned history", BtnKind::Ghost, Some(send(RatesMsg::ClearHistory(r.key)))), small_button(s, "Close", BtnKind::Ghost, Some(send(RatesMsg::Select(r.key))))].spacing(8));
        c.into()
    }

    fn rates_pacing(&self, s: Skin, r: &Row) -> Element<'_, Msg> {
        let (area, id) = (r.key.area, r.key.site_id);
        let d = self.rates.drafts.get(&(area, id)).cloned().unwrap_or_else(|| PacingDraft::from_pacing(&r.pacing));
        let dirty = d.to_pacing(&r.pacing) != r.pacing;
        let field = |label: &'static str, hint: &'static str, value: String, make: fn(Area, u64, String) -> RatesMsg| {
            row![
                muted(&s, label).width(230),
                text_input(hint, &value).on_input(move |v| send(make(area, id, v))).padding(6).width(100).style(skin::input(s)),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        };
        let mut c: Column<'_, Msg> = column![
            self.section_title(s, "WAITS APPLIED BY THE APP"),
            muted(&s, "Added to this site's commands when they have none of their own. Leave empty for none. Applies only while --experimental is on."),
            field("yt-dlp: seconds between requests", "none", d.ytdlp.clone(), RatesMsg::DraftYtdlp),
            field("gallery-dl: seconds between requests", "none", d.gallery.clone(), RatesMsg::DraftGallery),
        ]
        .spacing(6);
        if area == Area::Posts {
            c = c.push(field("Seconds between accounts", "none", d.gap.clone(), RatesMsg::DraftGap));
            c = c.push(toggler(r.pacing.auto_gap).label("Spread the accounts evenly over the interval").on_toggle(move |v| send(RatesMsg::AutoGap(area, id, v))).text_size(12));
        }
        c = c.push(row![small_button(s, "Save waits", BtnKind::Primary, dirty.then(|| send(RatesMsg::SavePacing(area, id)))), small_button(s, "Clear waits", BtnKind::Ghost, (!r.pacing.is_default()).then(|| send(RatesMsg::ClearPacing(area, id))))].spacing(8));
        c.into()
    }

    fn rates_calibration(&self, s: Skin, r: &Row) -> Element<'_, Msg> {
        let busy = self.rates.probing.contains(&r.key);
        let mut c: Column<'_, Msg> = column![self.section_title(s, "BASELINE (RUNS THE EXACT COMMAND)"), muted(&s, "Runs this command once with --verbose and counts the real requests; later runs are compared with that count. It sends real requests and is refused for commands that would download files.")].spacing(6);
        let label = if busy { "Running..." } else if r.calib.is_some() { "Run baseline again" } else { "Run baseline" };
        c = c.push(small_button(s, label, BtnKind::Ghost, (!busy && r.probe.is_some()).then(|| send(RatesMsg::Calibrate(r.key)))));
        if let Some(k) = &r.calib {
            match &k.error {
                Some(e) => c = c.push(warn_text(&s, format!("Failed {}: {e}", ago(k.at)))),
                None => {
                    let stale = if r.calib_fresh { "" } else { " (options changed since)" };
                    c = c.push(t(&s, format!("{}: {} requests in {} (waits {}), {} entries, {} output; the model expects {}{stale}", ago(k.at), k.requests, store::fmt_secs(k.secs), store::fmt_secs(k.sleep_secs), k.entries, store::fmt_bytes(k.bytes), r.cost.range_text())).size(12));
                    if k.scripts > 0 {
                        c = c.push(muted(&s, format!("This run also read the page scripts, {} more request(s) that are not in the count.", k.scripts)));
                    }
                    for l in k.lines.iter().take(SHOWN_LINES) {
                        c = c.push(muted(&s, l.clone()));
                    }
                    if k.lines.len() > SHOWN_LINES {
                        c = c.push(muted(&s, format!("... and {} more lines", k.lines.len() - SHOWN_LINES)));
                    }
                }
            }
        }
        c.into()
    }

    fn rates_calculator(&self, s: Skin) -> Element<'_, Msg> {
        let st = &self.rates;
        let tool_btn = |label: &'static str, tool: Tool| {
            let kind = if st.calc_tool == tool { BtnKind::TabActive } else { BtnKind::TabIdle };
            button(btn_label(&s, label).size(12)).on_press(send(RatesMsg::CalcTool(tool))).padding([5.0, 12.0]).style(skin::btn(s, kind))
        };
        let purpose_btn = |label: &'static str, live: bool| {
            let kind = if st.calc_live == live { BtnKind::TabActive } else { BtnKind::TabIdle };
            button(btn_label(&s, label).size(12)).on_press(send(RatesMsg::CalcLive(live))).padding([5.0, 12.0]).style(skin::btn(s, kind))
        };
        let (platform, label) = cost::platform_of(&st.calc_url, "");
        let purpose = if st.calc_live { Purpose::LiveCheck } else { Purpose::Listing };
        let (c, notes) = advice::calculate(st.calc_tool, &platform, &st.calc_url, &st.calc_args, purpose);
        let mut col: Column<'_, Msg> = column![
            self.section_title(s, "TRY OPTIONS"),
            muted(&s, "Type a command's options and a target to see what it would request, before putting it in a site. {url} stands for the target."),
            row![tool_btn("gallery-dl", Tool::GalleryDl), tool_btn("yt-dlp", Tool::YtDlp), Space::new().width(16), purpose_btn("Listing posts", false), purpose_btn("Checking a live stream", true)].spacing(8),
            text_input("Target URL", &st.calc_url).on_input(|v| send(RatesMsg::CalcUrl(v))).padding(8).style(skin::input(s)),
            text_input("Options", &st.calc_args).on_input(|v| send(RatesMsg::CalcArgs(v))).padding(8).style(skin::input(s)),
        ]
        .spacing(8);
        col = col.push(t(&s, format!("{label}: {} request(s) per {}{}", c.range_text(), if st.calc_live { "streamer" } else { "run" }, if c.active_hi > 0 { format!(", {} more when live", c.active_text()) } else { String::new() })).size(14));
        if !c.known {
            col = col.push(warn_text(&s, "No extractor model for this site: the count is a guess."));
        }
        if c.sleep_hi > 0.0 {
            col = col.push(muted(&s, format!("Waits {} s between requests ({}), about {} per run.", c.sleep_hi, c.sleep_source, store::fmt_secs(c.est_secs(0.8)))));
        }
        for l in &c.lines {
            col = col.push(row![muted(&s, num_range(l.lo as f64, l.hi as f64, false)).width(60), t(&s, l.what.clone()).size(12)].spacing(8));
        }
        if let Some(m) = c.max_files.or(c.max_posts).or(c.max_entries) {
            col = col.push(muted(&s, format!("Output should hold at most about {m} entries.")));
        } else {
            col = col.push(warn_text(&s, "Nothing limits how much this prints."));
        }
        for n in &notes {
            let mut line: Column<'_, Msg> = column![t(&s, n.text.clone()).size(12).color(s.accent2), muted(&s, n.meaning.clone())].spacing(1);
            if let Some(e) = &n.effect {
                line = line.push(t(&s, format!("Here: {e}")).size(12));
            }
            col = col.push(line);
        }
        for risk in &c.risks {
            col = col.push(row![chip(s, risk.sev.label(), sev_color(&s, risk.sev)), t(&s, risk.text.clone()).size(12)].spacing(8).align_y(Alignment::Center));
        }
        col.into()
    }
}

fn rates_alerts<'a>(s: Skin, alerts: &[store::Alert]) -> Element<'a, Msg> {
    let mut c: Column<'a, Msg> = column![iced::widget::text("UNUSUAL RUNS").font(s.font).size(13).color(s.accent2)].spacing(6);
    for a in alerts.iter().rev().take(8) {
        let who = if a.subject.is_empty() { a.site.clone() } else { format!("{} @{}", a.site, a.subject) };
        c = c.push(container(row![chip(s, a.sev.label(), sev_color(&s, a.sev)), t(&s, format!("{who}: {}", a.text)).size(12).width(Length::Fill), muted(&s, ago(a.at))].spacing(8).align_y(Alignment::Center)).width(Length::Fill));
    }
    c.into()
}

/// The newest measured requests per item next to the baseline, or a dash.
fn measured_text(r: &Row) -> String {
    match (r.stats.meas_last, r.stats.meas_base) {
        (Some(last), Some((base, _))) => format!("{last:.0} / {base:.0}"),
        (Some(last), None) => format!("{last:.0} / -"),
        (None, Some((base, _))) => format!("- / {base:.0}"),
        (None, None) => "-".to_string(),
    }
}

fn rates_measured<'a>(s: &Skin, r: &Row) -> Element<'a, Msg> {
    let st = &r.stats;
    let mut c: Column<'a, Msg> = Column::new().spacing(4);
    match st.meas_base {
        Some((base, source)) => c = c.push(kv(s, "Baseline", format!("{base:.0} request(s) per {} ({source})", r.per))),
        None => c = c.push(muted(s, "No baseline yet: run the baseline, or it is learned from the first 10 counted runs.")),
    }
    match st.meas_last {
        Some(last) => c = c.push(kv(s, "Last counted run", format!("{last:.1} request(s) per {}", r.per))),
        None => c = c.push(muted(s, "No counted run yet. Runs are counted while --experimental is on.")),
    }
    if st.streak > 0 {
        c = c.push(warn_text(s, format!("The last {} counted run(s) in a row made more requests than the baseline.", st.streak)));
    }
    if st.scripts_last > 0 {
        c = c.push(kv(s, "Page scripts", format!("{} request(s) in the newest run that read them, not in the count above; {} run(s) in the last 24 hours", st.scripts_last, st.scripts_day)));
        c = c.push(muted(s, "gallery-dl reads Instagram's page scripts about once a day and caches the result. More runs than that point to a cache that is off, not writable or cleared."));
    }
    c.into()
}

/// Downloads per hour of each paced site, and the requests of its gallery-dl and yt-dlp download runs.
fn rates_downloads<'a>(s: Skin, snap: &store::Snapshot) -> Element<'a, Msg> {
    let mut c: Column<'a, Msg> = column![
        iced::widget::text("DOWNLOADS PER HOUR").font(s.font).size(13).color(s.accent2),
        muted(&s, "Files downloaded from each site, against what its wait between downloads allows. Counted while --experimental is on."),
    ]
    .spacing(6);
    for d in &snap.downloads {
        let allowed = if d.max_hour == 0 { "no wait set".to_string() } else { format!("up to about {} an hour allowed", d.max_hour) };
        let over = d.max_hour > 0 && d.last_hour > d.max_hour + 2;
        let line = t(&s, format!("{}: {} in the last hour, {} in 24 hours ({allowed})", d.site, d.last_hour, d.last_day)).size(12);
        c = c.push(if over { line.color(s.warn) } else { line });
        let now = crate::api::now_secs();
        let (mut script_runs, mut script_last) = (0usize, 0u32);
        for op in [store::Op::PostsFast, store::Op::PostsFull] {
            let key = store::RowKey { area: Area::Posts, site_id: d.site_id, op };
            if let Some(series) = snap.series.get(&key.id()) {
                script_runs += series.scripts_in_day(now);
                script_last = script_last.max(series.scripts_last);
            }
        }
        if script_last > 0 {
            c = c.push(muted(&s, format!("    page scripts: {script_runs} run(s) read them in the last 24 hours, {script_last} request(s) in the newest (expected about once a day)")));
        }
        for op in [store::Op::PostsDownGallery, store::Op::PostsDownYtdlp] {
            let key = store::RowKey { area: Area::Posts, site_id: d.site_id, op };
            let Some(series) = snap.series.get(&key.id()) else { continue };
            let base = store::req_baseline(series, snap.calib.get(&key.id())).map_or("no baseline yet".to_string(), |(b, src)| format!("baseline {b:.0}, {src}"));
            let last = series.last_measured().map_or("-".to_string(), |l| format!("{l:.0}"));
            c = c.push(muted(&s, format!("    {} runs: {} counted, last made {last} request(s), {base}", op.label(), series.total_runs)));
        }
    }
    c.into()
}

/// The settings of the request counting.
fn rates_counting<'a>(s: Skin, settings: &store::RatesSettings) -> Element<'a, Msg> {
    let current = settings.clone();
    column![
        iced::widget::text("REQUEST COUNTING").font(s.font).size(13).color(s.accent2),
        muted(&s, "While --experimental is on, every yt-dlp and gallery-dl run of a tracked check is started with --verbose so its requests can be counted. The verbose lines are removed before the logs; the Log tab can keep them."),
        row![
            muted(&s, "Alert when more than this many runs in a row make extra requests:").width(400),
            pick_list(CREEP_CHOICES, Some(settings.creep_runs), |n| send(RatesMsg::SetCreepRuns(n))).padding(5).text_size(13),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        row![
            muted(&s, "Alert when more than this many runs a day read Instagram's page scripts:").width(400),
            pick_list(SCRIPT_CHOICES, Some(settings.script_runs_limit), |n| send(RatesMsg::SetScriptRuns(n))).padding(5).text_size(13),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        row![
            muted(&s, "yt-dlp requests are counted from:").width(400),
            pick_list(store::YtCount::ALL, Some(current.ytdlp_count), |m| send(RatesMsg::SetYtCount(m))).padding(5).text_size(13),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        muted(&s, "\"Downloading ...\" notes are approximate. --print-traffic is exact but makes yt-dlp print its HTTP headers, cookies included; the app only reads the count from them and the Log tab's unfiltered option would write them to the logs."),
    ]
    .spacing(6)
    .into()
}

fn rates_baseline<'a>(s: &Skin, r: &Row) -> Element<'a, Msg> {
    let st = &r.stats;
    if st.runs == 0 {
        return muted(s, "No runs recorded yet. The baseline is learned from the checks this app runs.").into();
    }
    let mut c: Column<'a, Msg> = Column::new().spacing(4);
    c = c.push(kv(s, "Runs", format!("{} kept of {} total ({} failed, {} timed out)", st.runs, st.total, st.failed, st.timeouts)));
    let per = r.per;
    if st.secs.ready() {
        c = c.push(kv(s, &format!("Time per {per}"), format!("usual {}, flagged above {}", store::fmt_secs(st.secs.median), store::fmt_secs(st.secs.limit))));
        c = c.push(kv(s, &format!("Output size per {per}"), format!("usual {}, flagged above {}", store::fmt_bytes(st.bytes.median as u64), store::fmt_bytes(st.bytes.limit as u64))));
        c = c.push(kv(s, &format!("Entries per {per}"), format!("usual {:.1}, flagged above {:.1}", st.entries.median, st.entries.limit)));
    } else {
        c = c.push(muted(s, format!("Learning: {} of {} successful runs needed before runs are judged against it.", st.secs.n, crate::rates::stats::MIN_SAMPLES)));
    }
    if let Some(last) = &st.last {
        c = c.push(kv(s, "Last run", format!("{} took {}, printed {}, {} entries{}", ago(last.at), store::fmt_secs(last.secs as f64), store::fmt_bytes(last.bytes), last.entries, if last.subject.is_empty() { String::new() } else { format!(" (@{})", last.subject) })));
    }
    if let Some(x) = st.slowing {
        c = c.push(kv(s, "Trend", format!("recent runs take {x:.1}x the older baseline")));
    }
    c.into()
}
