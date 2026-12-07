//! One check at a time per website: live and posts checkers take a turn here before they run.

use crate::api::CheckPriority;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

/// The key of the website in `url_template` (its last two host labels); `own` when the host cannot be read.
pub fn key_for(url_template: &str, own: &str) -> String {
    host_of(url_template).unwrap_or_else(|| own.to_string())
}

fn host_of(template: &str) -> Option<String> {
    let t = template.trim();
    let rest = t.split_once("://").map_or(t, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?.split(':').next()?.to_ascii_lowercase();
    if host.contains('{') || host.contains('}') {
        return None;
    }
    let labels: Vec<&str> = host.split('.').filter(|l| !l.is_empty()).collect();
    let keep = &labels[labels.len().saturating_sub(2)..];
    (!keep.is_empty()).then(|| keep.join("."))
}

/// What decides a waiter's place in line.
#[derive(Debug, Clone, Copy)]
struct Ticket {
    priority: CheckPriority,
    interval: Duration,
    since: Instant,
}

/// A waiter counts one level higher once it has waited longer than its own interval.
fn effective_rank(t: &Ticket, now: Instant) -> usize {
    if now.saturating_duration_since(t.since) >= t.interval { t.priority.raised().rank() } else { t.priority.rank() }
}

/// The index of the ticket that goes next: best level first, then longest waiting.
fn next_index(tickets: &[Ticket], now: Instant) -> Option<usize> {
    tickets.iter().enumerate().min_by_key(|(_, t)| (effective_rank(t, now), t.since)).map(|(i, _)| i)
}

struct Waiter {
    id: u64,
    ticket: Ticket,
    wake: oneshot::Sender<()>,
}

#[derive(Default)]
struct Lane {
    busy: bool,
    waiters: Vec<Waiter>,
}

impl Lane {
    /// Hands the lane to the best waiter, or frees it when nobody waits.
    fn grant_next(&mut self) {
        let tickets: Vec<Ticket> = self.waiters.iter().map(|w| w.ticket).collect();
        match next_index(&tickets, Instant::now()) {
            Some(i) => {
                let _ = self.waiters.remove(i).wake.send(());
            }
            None => self.busy = false,
        }
    }
}

static LANES: LazyLock<Mutex<HashMap<String, Lane>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Holds a website's turn until dropped.
pub struct Turn {
    key: String,
}

impl Drop for Turn {
    fn drop(&mut self) {
        release(&self.key);
    }
}

/// Passes the lane on and forgets it once it is idle.
fn release(key: &str) {
    let mut lanes = LANES.lock().unwrap();
    let Some(lane) = lanes.get_mut(key) else { return };
    lane.grant_next();
    if !lane.busy && lane.waiters.is_empty() {
        lanes.remove(key);
    }
}

/// Removes a waiter that gave up; passes the lane on when it had already been granted.
fn cancel(key: &str, id: u64) {
    let mut lanes = LANES.lock().unwrap();
    let Some(lane) = lanes.get_mut(key) else { return };
    match lane.waiters.iter().position(|w| w.id == id) {
        Some(i) => {
            lane.waiters.remove(i);
        }
        None => lane.grant_next(),
    }
    if !lane.busy && lane.waiters.is_empty() {
        lanes.remove(key);
    }
}

/// Takes the lane at once (`None`), or joins the line and returns its id and wake-up.
fn enter(key: &str, ticket: Ticket) -> Option<(u64, oneshot::Receiver<()>)> {
    let mut lanes = LANES.lock().unwrap();
    let lane = lanes.entry(key.to_string()).or_default();
    if !lane.busy {
        lane.busy = true;
        return None;
    }
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (wake, rx) = oneshot::channel();
    lane.waiters.push(Waiter { id, ticket, wake });
    Some((id, rx))
}

/// Cleans up after a waiter whose future was dropped before its turn came.
struct Waiting<'a> {
    key: &'a str,
    id: u64,
    done: bool,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        if !self.done {
            cancel(self.key, self.id);
        }
    }
}

/// Waits for the website's turn; `interval_secs` is how long this level normally waits between checks.
pub async fn acquire(key: &str, priority: CheckPriority, interval_secs: u64) -> Turn {
    let ticket = Ticket { priority, interval: Duration::from_secs(interval_secs), since: Instant::now() };
    if let Some((id, rx)) = enter(key, ticket) {
        let mut waiting = Waiting { key, id, done: false };
        let _ = rx.await;
        waiting.done = true;
    }
    Turn { key: key.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn ticket(priority: CheckPriority, waited_secs: u64, interval_secs: u64) -> Ticket {
        let now = Instant::now();
        Ticket { priority, interval: Duration::from_secs(interval_secs), since: now.checked_sub(Duration::from_secs(waited_secs)).unwrap_or(now) }
    }

    #[test]
    fn key_is_the_last_two_host_labels() {
        assert_eq!(key_for("https://twitch.tv/{username}", "x"), "twitch.tv");
        assert_eq!(key_for("https://www.youtube.com/@{username}/live", "x"), "youtube.com");
        assert_eq!(key_for("https://tiktok.com/@{username}/live", "x"), "tiktok.com");
        assert_eq!(key_for("HTTPS://X.com:443/{username}", "x"), "x.com");
        assert_eq!(key_for("kick.com/{username}", "x"), "kick.com");
    }

    #[test]
    fn key_falls_back_to_the_site_when_the_host_is_unknown() {
        assert_eq!(key_for("", "live:3"), "live:3");
        assert_eq!(key_for("https://{username}.example.com/live", "posts:4"), "posts:4");
        assert_eq!(key_for("https:///{username}", "posts:4"), "posts:4");
    }

    #[test]
    fn best_level_goes_first_then_the_longest_waiting() {
        let t = [ticket(CheckPriority::Low, 5, 1000), ticket(CheckPriority::Highest, 1, 1000), ticket(CheckPriority::Highest, 3, 1000)];
        assert_eq!(next_index(&t, Instant::now()), Some(2));
        assert_eq!(next_index(&[], Instant::now()), None);
    }

    #[test]
    fn a_waiter_past_its_interval_moves_up_a_level() {
        let t = [ticket(CheckPriority::Lowest, 500, 100), ticket(CheckPriority::Low, 1, 100)];
        assert_eq!(next_index(&t, Instant::now()), Some(0));
    }

    #[tokio::test]
    async fn turns_are_exclusive_and_the_higher_level_goes_first() {
        let first = acquire("test:order", CheckPriority::Normal, 1000).await;
        let order = Arc::new(Mutex::new(Vec::new()));
        let mut tasks = Vec::new();
        for (name, p) in [("low", CheckPriority::Low), ("highest", CheckPriority::Highest)] {
            let order = order.clone();
            tasks.push(tokio::spawn(async move {
                let _turn = acquire("test:order", p, 1000).await;
                order.lock().unwrap().push(name);
            }));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(order.lock().unwrap().is_empty());
        drop(first);
        for t in tasks {
            t.await.unwrap();
        }
        assert_eq!(*order.lock().unwrap(), vec!["highest", "low"]);
    }

    #[tokio::test]
    async fn a_cancelled_waiter_does_not_block_the_lane() {
        let first = acquire("test:cancel", CheckPriority::Normal, 1000).await;
        let waiter = tokio::spawn(async { acquire("test:cancel", CheckPriority::Highest, 1000).await });
        tokio::time::sleep(Duration::from_millis(20)).await;
        waiter.abort();
        let _ = waiter.await;
        drop(first);
        let next = tokio::time::timeout(Duration::from_secs(2), acquire("test:cancel", CheckPriority::Low, 1000)).await;
        assert!(next.is_ok());
    }

    #[tokio::test]
    async fn different_websites_do_not_wait_for_each_other() {
        let _a = acquire("test:site-a", CheckPriority::Normal, 1000).await;
        let b = tokio::time::timeout(Duration::from_secs(2), acquire("test:site-b", CheckPriority::Normal, 1000)).await;
        assert!(b.is_ok());
    }
}
