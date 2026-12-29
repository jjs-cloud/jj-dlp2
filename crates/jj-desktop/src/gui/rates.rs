//! Rows of the Rates tab: the checks the configured sites make.

use super::App;
use crate::api::StreamChecker;
use crate::posts::PostLister;
use crate::engine::rates::{self as store, Area, Check, Key, Tool};

/// One row of the Rates table.
pub struct RateRow {
    pub key: Key,
    pub site: String,
}

impl App {
    /// The checks of every site that has enabled streamers or accounts, livestreams first.
    pub(super) fn rates_rows(&self) -> Vec<RateRow> {
        let mut rows = Vec::new();
        for site in &self.settings.sites {
            if !self.settings.streamers.iter().any(|s| s.site_id == site.id && s.enabled && !s.options.pause_checking) {
                continue;
            }
            let tools: &[Tool] = if site.tools.stream_checker == StreamChecker::GalleryDl { &[Tool::GalleryDl, Tool::YtDlp] } else { &[Tool::YtDlp] };
            for check in [Check::Normal, Check::Quick] {
                for &tool in tools {
                    let key = Key { area: Area::Live, site_id: site.id, check, tool };
                    if check == Check::Normal || site.checking.quick_check || store::stats(&key).is_some() {
                        rows.push(RateRow { key, site: site.name.clone() });
                    }
                }
            }
        }
        for site in &self.posts.board.cfg.sites {
            if !site.accounts.iter().any(|a| a.enabled) {
                continue;
            }
            let checks: Vec<(Check, Tool)> = match site.post_lister {
                PostLister::Off => vec![(Check::Normal, Tool::YtDlp)],
                PostLister::GalleryDl if site.gallery_dl_fast && !site.gallery_dl_fast_args.trim().is_empty() => {
                    vec![(Check::FastListing, Tool::GalleryDl), (Check::Full, Tool::GalleryDl)]
                }
                PostLister::GalleryDl => vec![(Check::Full, Tool::GalleryDl)],
                PostLister::BasicHtml => Vec::new(),
            };
            for (check, tool) in checks {
                rows.push(RateRow { key: Key { area: Area::Posts, site_id: site.id, check, tool }, site: site.name.clone() });
            }
        }
        rows.sort_by(|a, b| (a.key.area, &a.site, a.key.check, a.key.tool).cmp(&(b.key.area, &b.site, b.key.check, b.key.tool)));
        rows
    }
}
