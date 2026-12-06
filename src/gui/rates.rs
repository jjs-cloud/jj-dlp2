//! Experimental Rates tab: state, input gathering and fix handling.

use super::{App, Msg};
use crate::api::StreamChecker;
use crate::policy::posts::{PostLister, PostsCommand, SiteId};
use crate::policy::PolicyCommand;
use crate::rates::advice::{AcctIn, ArgTarget, Fix, Inputs, ListerKind, LiveSiteIn, PostsSiteIn, Row};
use crate::rates::calibrate::{self, ProbeSpec};
use crate::rates::cost::RiskKind;
use crate::rates::store::{self, Area, Calibration, Pacing, RowKey};
use crate::rates::Tool;
use iced::Task;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Unsaved wait settings of one site.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PacingDraft {
    pub ytdlp: String,
    pub gallery: String,
    pub gap: String,
}

impl PacingDraft {
    pub fn from_pacing(p: &Pacing) -> Self {
        Self {
            ytdlp: p.ytdlp_sleep.map(|v| v.to_string()).unwrap_or_default(),
            gallery: p.gallery_sleep.map(|v| v.to_string()).unwrap_or_default(),
            gap: p.account_gap_secs.map(|v| v.to_string()).unwrap_or_default(),
        }
    }

    fn secs(text: &str) -> Option<f64> {
        text.trim().replace(',', ".").parse::<f64>().ok().filter(|v| *v > 0.0 && *v <= 3600.0)
    }

    /// The pacing these fields describe, keeping the auto-gap flag of `base`.
    pub fn to_pacing(&self, base: &Pacing) -> Pacing {
        Pacing {
            ytdlp_sleep: Self::secs(&self.ytdlp),
            gallery_sleep: Self::secs(&self.gallery),
            account_gap_secs: Self::secs(&self.gap).map(|v| v.round() as u64).filter(|v| *v > 0),
            auto_gap: base.auto_gap,
        }
    }
}

pub struct RatesState {
    pub selected: Option<RowKey>,
    pub drafts: HashMap<(Area, SiteId), PacingDraft>,
    pub probing: HashSet<RowKey>,
    pub status: String,
    pub calc_tool: Tool,
    pub calc_live: bool,
    pub calc_url: String,
    pub calc_args: String,
}

impl Default for RatesState {
    fn default() -> Self {
        Self {
            selected: None,
            drafts: HashMap::new(),
            probing: HashSet::new(),
            status: String::new(),
            calc_tool: Tool::GalleryDl,
            calc_live: false,
            calc_url: "https://www.instagram.com/someone/".into(),
            calc_args: "--cookies-from-browser firefox --resolve-json --option include=posts --option pinned=false --post-range 1-12 {url}".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum RatesMsg {
    Select(RowKey),
    Apply(Fix),
    Calibrate(RowKey),
    CalibrateAll,
    Calibrated(RowKey, Box<Calibration>),
    ClearAlerts,
    ClearHistory(RowKey),
    DraftYtdlp(Area, SiteId, String),
    DraftGallery(Area, SiteId, String),
    DraftGap(Area, SiteId, String),
    AutoGap(Area, SiteId, bool),
    SavePacing(Area, SiteId),
    ClearPacing(Area, SiteId),
    CalcTool(Tool),
    CalcLive(bool),
    CalcUrl(String),
    CalcArgs(String),
    SetCreepRuns(u32),
    SetScriptRuns(u32),
    SetYtCount(store::YtCount),
}

impl App {
    /// The configured sites as the Rates engine reads them.
    pub(super) fn rates_inputs(&self) -> Inputs {
        let mut inp = Inputs { now: crate::api::now_secs(), ..Default::default() };
        for site in &self.settings.sites {
            let mut batch = 0usize;
            let mut own: BTreeMap<u64, usize> = BTreeMap::new();
            let mut sample = None;
            for st in self.settings.streamers.iter().filter(|s| s.site_id == site.id && s.enabled && !s.options.pause_checking) {
                sample.get_or_insert_with(|| st.url.clone());
                match st.options.interval_secs {
                    Some(secs) => *own.entry(secs).or_default() += 1,
                    None => batch += 1,
                }
            }
            let mut groups = Vec::new();
            if batch > 0 {
                groups.push((site.interval_or_default(), batch));
            }
            groups.extend(own);
            if groups.is_empty() {
                continue;
            }
            inp.live.push(LiveSiteIn {
                id: site.id,
                name: site.name.clone(),
                site_key: site.site_key.clone(),
                url_template: site.url_template.clone(),
                exe: site.exe_or_default().to_string(),
                gallery_exe: site.gallery_dl_exe_or_default().to_string(),
                checker_args: site.checker_or_default().to_string(),
                gallery_args: site.gallery_dl_args.clone(),
                uses_gallery: site.stream_checker == StreamChecker::GalleryDl,
                paused: site.paused,
                groups,
                sample_url: sample,
            });
        }
        let mut last_post: HashMap<(SiteId, &str), u64> = HashMap::new();
        for p in &self.posts.posts {
            let at = p.posted_at.unwrap_or(p.found_at);
            let e = last_post.entry((p.site_id, p.account.as_str())).or_insert(0);
            *e = (*e).max(at);
        }
        for site in &self.posts.cfg.sites {
            let accounts: Vec<_> = site.accounts.iter().filter(|a| a.enabled).collect();
            if accounts.is_empty() {
                continue;
            }
            let lister = match site.post_lister {
                PostLister::Off => ListerKind::YtDlp,
                PostLister::GalleryDl => ListerKind::Gallery,
                PostLister::BasicHtml => ListerKind::Other,
            };
            let first = accounts[0].url.clone();
            inp.posts.push(PostsSiteIn {
                id: site.id,
                name: site.name.clone(),
                site_key: site.site_key.clone(),
                url_template: site.url_template.clone(),
                exe: site.exe_or_default().to_string(),
                gallery_exe: site.gallery_dl_exe_or_default().to_string(),
                interval_secs: site.interval_or_default(),
                lister,
                checker_args: site.checker_or_default().to_string(),
                gallery_args: site.gallery_dl_args_or_default().to_string(),
                gallery_fast_args: site.gallery_dl_fast_args.clone(),
                gallery_fast: site.gallery_dl_fast,
                paused: site.paused,
                accounts: accounts.iter().map(|a| AcctIn { name: a.name.clone(), last_post_at: last_post.get(&(site.id, a.name.as_str())).copied() }).collect(),
                sample_gallery_url: Some(crate::policy::posts::gallerydl::profile_url(&first)),
                sample_url: Some(first),
            });
        }
        inp
    }

    pub(super) fn rates_rows(&self) -> Vec<Row> {
        crate::rates::advice::build_rows(&self.rates_inputs(), &store::snapshot())
    }

    pub(super) fn rates_update(&mut self, m: RatesMsg) -> Task<Msg> {
        match m {
            RatesMsg::Select(k) => {
                self.rates.selected = if self.rates.selected == Some(k) { None } else { Some(k) };
            }
            RatesMsg::Apply(fix) => self.rates_apply(fix),
            RatesMsg::Calibrate(k) => return self.rates_calibrate(vec![k]),
            RatesMsg::CalibrateAll => {
                let keys: Vec<RowKey> = self.rates_rows().iter().map(|r| r.key).collect();
                return self.rates_calibrate(keys);
            }
            RatesMsg::Calibrated(k, c) => {
                self.rates.probing.remove(&k);
                let text = match &c.error {
                    Some(e) => format!("Calibration failed: {e}"),
                    None => format!("Calibrated: {} requests in {}.", c.requests, store::fmt_secs(c.secs)),
                };
                store::set_calibration(&k, *c);
                self.rates.status = text;
            }
            RatesMsg::ClearAlerts => store::clear_alerts(),
            RatesMsg::ClearHistory(k) => store::clear_history(&k),
            RatesMsg::DraftYtdlp(a, id, v) => self.rates_draft(a, id).ytdlp = v,
            RatesMsg::DraftGallery(a, id, v) => self.rates_draft(a, id).gallery = v,
            RatesMsg::DraftGap(a, id, v) => self.rates_draft(a, id).gap = v,
            RatesMsg::AutoGap(a, id, on) => {
                let mut p = store::pacing(a, id);
                p.auto_gap = on;
                store::set_pacing(a, id, p);
            }
            RatesMsg::SavePacing(a, id) => {
                let base = store::pacing(a, id);
                let p = self.rates_draft(a, id).to_pacing(&base);
                store::set_pacing(a, id, p);
                self.rates.drafts.remove(&(a, id));
                self.rates.status = "Wait settings saved.".into();
            }
            RatesMsg::ClearPacing(a, id) => {
                store::set_pacing(a, id, Pacing::default());
                self.rates.drafts.remove(&(a, id));
                self.rates.status = "Wait settings cleared.".into();
            }
            RatesMsg::CalcTool(t) => self.rates.calc_tool = t,
            RatesMsg::CalcLive(on) => self.rates.calc_live = on,
            RatesMsg::CalcUrl(v) => self.rates.calc_url = v,
            RatesMsg::CalcArgs(v) => self.rates.calc_args = v,
            RatesMsg::SetCreepRuns(n) => store::set_settings(store::RatesSettings { creep_runs: n, ..store::settings() }),
            RatesMsg::SetScriptRuns(n) => store::set_settings(store::RatesSettings { script_runs_limit: n, ..store::settings() }),
            RatesMsg::SetYtCount(mode) => store::set_settings(store::RatesSettings { ytdlp_count: mode, ..store::settings() }),
        }
        Task::none()
    }

    /// The unsaved wait settings of a site, started from the saved ones.
    fn rates_draft(&mut self, area: Area, id: SiteId) -> &mut PacingDraft {
        self.rates.drafts.entry((area, id)).or_insert_with(|| PacingDraft::from_pacing(&store::pacing(area, id)))
    }

    fn rates_apply(&mut self, fix: Fix) {
        match fix {
            Fix::SetPacing { area, site_id, pacing } => {
                store::set_pacing(area, site_id, pacing);
                self.rates.drafts.remove(&(area, site_id));
                self.rates.status = "Wait settings applied.".into();
            }
            Fix::YoutubeVideosTab { site_id } => {
                self.client.send(PolicyCommand::Posts(PostsCommand::UseVideosTab(site_id)));
                self.rates.status = "Switched to the Videos tab.".into();
            }
            Fix::SetArgs { target, site_id, value } => {
                match target {
                    ArgTarget::LiveChecker | ArgTarget::LiveGallery => {
                        let Some(mut site) = self.settings.sites.iter().find(|s| s.id == site_id).cloned() else { return };
                        if target == ArgTarget::LiveChecker {
                            site.checker_args = value;
                        } else {
                            site.gallery_dl_args = value;
                        }
                        self.client.send(PolicyCommand::UpdateSite(site));
                    }
                    ArgTarget::PostsChecker | ArgTarget::PostsGallery | ArgTarget::PostsGalleryFast => {
                        let Some(mut site) = self.posts.cfg.sites.iter().find(|s| s.id == site_id).cloned() else { return };
                        match target {
                            ArgTarget::PostsChecker => site.checker_args = value,
                            ArgTarget::PostsGallery => site.gallery_dl_args = value,
                            _ => site.gallery_dl_fast_args = value,
                        }
                        self.client.send(PolicyCommand::Posts(PostsCommand::UpdateSite(site)));
                    }
                }
                self.rates.status = "Options updated.".into();
            }
        }
    }

    /// Starts calibration probes for `keys`, skipping commands that would download.
    fn rates_calibrate(&mut self, keys: Vec<RowKey>) -> Task<Msg> {
        let rows = self.rates_rows();
        let mut tasks = Vec::new();
        let mut skipped = 0;
        for key in keys {
            let Some(row) = rows.iter().find(|r| r.key == key) else { continue };
            let Some(spec): Option<ProbeSpec> = row.probe.clone() else { continue };
            if row.cost.risks.iter().any(|r| r.kind == RiskKind::Downloads) || self.rates.probing.contains(&key) {
                skipped += 1;
                continue;
            }
            self.rates.probing.insert(key);
            tasks.push(Task::perform(calibrate::probe(spec), |(k, c)| Msg::Rates(RatesMsg::Calibrated(k, Box::new(c)))));
        }
        self.rates.status = match (tasks.len(), skipped) {
            (0, 0) => "Nothing to calibrate.".into(),
            (0, _) => "Not calibrated: the command would download files. Fix it first.".into(),
            (n, 0) => format!("Calibrating {n} check(s); this sends real requests."),
            (n, s) => format!("Calibrating {n} check(s); {s} skipped because they would download files or are already running."),
        };
        Task::batch(tasks)
    }
}
