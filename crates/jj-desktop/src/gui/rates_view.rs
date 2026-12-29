//! View of the Rates settings tab: the requests each check makes.

use super::skin::Skin;
use super::view::{card_box, muted, t};
use super::{App, Msg};
use crate::engine::rates as store;
use iced::widget::{Column, column, row, scrollable};
use iced::{Element, Length};

const W_SITE: f32 = 180.0;
const W_TYPE: f32 = 100.0;
const W_CHECK: f32 = 140.0;
const W_TOOL: f32 = 120.0;
const W_LAST: f32 = 130.0;
const W_HOUR: f32 = 90.0;

/// Requests per streamer or account, with one decimal only when it is not a whole number.
fn per_item(v: f64) -> String {
    if (v - v.round()).abs() < 0.05 { format!("{v:.0}") } else { format!("{v:.1}") }
}

impl App {
    pub(super) fn rates_settings(&self, s: Skin) -> Element<'_, Msg> {
        let rows = self.rates_rows();
        let mut table: Column<'_, Msg> = column![
            self.section_title(s, "REQUEST RATES"),
            muted(&s, "Requests counted from the verbose output of each check. Requests (last) is per streamer or account in the last run; Per hour adds up every run in the last hour."),
        ]
        .spacing(6);
        if rows.is_empty() {
            table = table.push(muted(&s, "No sites with streamers or accounts yet."));
        } else {
            table = table.push(
                row![
                    muted(&s, "Site").width(W_SITE),
                    muted(&s, "Type").width(W_TYPE),
                    muted(&s, "Check").width(W_CHECK),
                    muted(&s, "Checker/Lister").width(W_TOOL),
                    muted(&s, "Requests (last)").width(W_LAST),
                    muted(&s, "Per hour").width(W_HOUR),
                ]
                .spacing(8),
            );
            for r in &rows {
                let stats = store::stats(&r.key);
                let last = stats.map_or("-".to_string(), |x| per_item(x.last));
                let hour = stats.map_or("-".to_string(), |x| x.hour.to_string());
                table = table.push(
                    row![
                        t(&s, r.site.clone()).size(12).width(W_SITE),
                        t(&s, r.key.area.label()).size(12).width(W_TYPE),
                        t(&s, r.key.check.label()).size(12).width(W_CHECK),
                        t(&s, r.key.tool.label()).size(12).width(W_TOOL),
                        t(&s, last).size(12).width(W_LAST),
                        t(&s, hour).size(12).width(W_HOUR),
                    ]
                    .spacing(8),
                );
            }
        }
        scrollable(card_box(s, table)).height(Length::Fill).into()
    }
}
