//! Whether a notification is due, where it goes and what it says.

use super::{notify, Decision, Gate, Kind, LiveStatus, Message, Site, Streamer, Targets};

/// Per-streamer notification state.
#[derive(Default)]
pub(super) struct Notifier {
    pub(super) gate: Gate,
}

/// How to handle the notification that a streamer went live.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum LivePlan {
    /// Say now that it is not being recorded; `defer` means a second notice follows once it is.
    NotRecording { status: LiveStatus, defer: bool },
    /// Hold the notification until the recording file is confirmed growing.
    AwaitGrowth,
    /// Say now that a recording is starting.
    Recording,
}

/// `confirm` is the site's "notify once the recording is confirmed" switch.
pub(super) fn live_plan(decision: Decision, confirm: bool) -> LivePlan {
    match decision {
        Decision::NotRecording(reason) => LivePlan::NotRecording { status: LiveStatus::NotRecording(reason), defer: reason.defers_notice() },
        Decision::Record if confirm => LivePlan::AwaitGrowth,
        Decision::Record => LivePlan::Recording,
    }
}

/// Whether notifications of `kind` are on for the streamer, going by its own switch and its site's.
pub(super) fn wanted(streamer: &Streamer, site: &Site, kind: Kind) -> bool {
    let kind_on = match kind {
        Kind::Live => site.alerts.notify_live,
        Kind::Stalled => site.alerts.notify_stalled,
        Kind::Restarted => site.alerts.notify_restarted,
        Kind::Interrupt => site.alerts.notify_interrupts,
        Kind::Error => site.alerts.notify_errors,
    };
    streamer.options.notify.unwrap_or(site.alerts.notify) && kind_on
}

/// Where the site's notifications go; `global_topic` is the ntfy topic for sites without their own.
pub(super) fn targets(site: &Site, global_topic: &str) -> Targets {
    Targets {
        desktop_timeout_secs: site.alerts.notify_desktop.then(|| site.notify_timeout_or_default()),
        ntfy_topic: if site.alerts.notify_ntfy { notify::effective_topic(&site.alerts.ntfy_topic, global_topic) } else { None },
    }
}

/// The text of one notification. `live` and `evicted` only matter for a live one, `restarts` for a restart.
pub(super) fn message(
    kind: Kind,
    streamer: &Streamer,
    site: &Site,
    restarts: u32,
    live: LiveStatus,
    evicted: &[String],
) -> Message {
    let (name, site_name) = (&streamer.name, &site.name);
    let (title, body) = match kind {
        Kind::Live => (format!("{name} is live"), notify::live_body(live, site_name, evicted)),
        Kind::Stalled => (
            format!("{name}: recording stalled"),
            format!("{site_name}: the recording file is missing or has stopped growing"),
        ),
        Kind::Restarted => (format!("{name}: recording restarted"), format!("{site_name}: restarted {restarts} time(s)")),
        Kind::Interrupt => (
            format!("{name}: recording interrupted"),
            format!("{site_name}: the recorder output matched an interrupt pattern"),
        ),
        Kind::Error => (
            format!("{name}: recording error"),
            format!("{site_name}: the recorder output matched an error pattern"),
        ),
    };
    Message { title, body, click: Some(streamer.url.clone()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::tests::site;

    fn streamer(notify: Option<bool>) -> Streamer {
        let mut st = Streamer {
            id: 1,
            site_id: 1,
            name: "amy".into(),
            url: "https://x.test/amy".into(),
            enabled: true,
            options: Default::default(),
            schedule_runs: Default::default(),
        };
        st.options.notify = notify;
        st
    }

    #[test]
    fn the_streamer_switch_overrides_the_site_but_not_the_kind() {
        let mut site = site(1, "");
        site.alerts.notify = false;
        site.alerts.notify_live = true;
        site.alerts.notify_errors = false;
        assert!(!wanted(&streamer(None), &site, Kind::Live));
        assert!(wanted(&streamer(Some(true)), &site, Kind::Live));
        assert!(!wanted(&streamer(Some(true)), &site, Kind::Error));
    }

    #[test]
    fn a_live_notice_waits_only_for_a_recording_that_needs_confirming() {
        use crate::notify::NotRecordingReason;
        assert_eq!(live_plan(Decision::Record, true), LivePlan::AwaitGrowth);
        assert_eq!(live_plan(Decision::Record, false), LivePlan::Recording);
        let reason = NotRecordingReason::LowerPriority;
        assert_eq!(
            live_plan(Decision::NotRecording(reason), true),
            LivePlan::NotRecording { status: LiveStatus::NotRecording(reason), defer: true }
        );
    }

    #[test]
    fn only_the_chosen_targets_are_filled() {
        let mut site = site(1, "");
        site.alerts.notify_desktop = false;
        site.alerts.notify_ntfy = false;
        assert!(targets(&site, "topic").is_empty());
        site.alerts.notify_ntfy = true;
        assert_eq!(targets(&site, "topic").ntfy_topic.as_deref(), Some("topic"));
        assert_eq!(targets(&site, "topic").desktop_timeout_secs, None);
    }

    #[test]
    fn a_message_names_the_streamer_and_opens_its_page() {
        let msg = message(Kind::Restarted, &streamer(None), &site(1, ""), 3, LiveStatus::Unconfirmed, &[]);
        assert_eq!(msg.title, "amy: recording restarted");
        assert_eq!(msg.body, "s: restarted 3 time(s)");
        assert_eq!(msg.click.as_deref(), Some("https://x.test/amy"));
    }
}
