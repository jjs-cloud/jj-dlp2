//! Random start delay for the first check of each site after the app starts.

use std::time::Duration;

/// Half the interval plus a random 1 to half-interval seconds, so the first check lands in the second half.
pub fn startup_delay(interval_secs: u64) -> Duration {
    delay_for(interval_secs, random_u64())
}

/// Longest random wait before the first check when the startup delay is off.
const JITTER_MAX_SECS: u64 = 30;

/// How the first check of a worker or site is timed after the app starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Checks at once; for workers created after startup.
    Now,
    /// Checks after a random 1 to 30 seconds.
    Jitter,
    /// Waits half the interval, then a random time in the other half.
    Delayed,
}

impl Start {
    /// Picks `Delayed` when the startup delay is on, else `Jitter`.
    pub fn at_launch(delay_on: bool) -> Self {
        if delay_on { Start::Delayed } else { Start::Jitter }
    }

    /// The wait before the first check, or `None` to check at once.
    pub fn wait(self, interval_secs: u64) -> Option<Duration> {
        match self {
            Start::Now => None,
            Start::Jitter => Some(Duration::from_secs(1 + random_u64() % JITTER_MAX_SECS)),
            Start::Delayed => Some(startup_delay(interval_secs)),
        }
    }
}

fn delay_for(interval_secs: u64, roll: u64) -> Duration {
    let half = (interval_secs / 2).max(1);
    Duration::from_secs(half + 1 + roll % half)
}

pub fn random_u64() -> u64 {
    let mut buf = [0u8; 8];
    if getrandom::getrandom(&mut buf).is_ok() {
        return u64::from_le_bytes(buf);
    }
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_waits_half_then_up_to_half_more() {
        assert_eq!(delay_for(300, 0), Duration::from_secs(151));
        assert_eq!(delay_for(300, 149), Duration::from_secs(300));
        assert_eq!(delay_for(300, 150), Duration::from_secs(151));
    }

    #[test]
    fn start_modes_pick_their_wait() {
        assert_eq!(Start::Now.wait(300), None);
        for _ in 0..200 {
            assert!((1..=30).contains(&Start::Jitter.wait(300).unwrap().as_secs()));
            assert!((151..=300).contains(&Start::Delayed.wait(300).unwrap().as_secs()));
        }
        assert_eq!(Start::at_launch(true), Start::Delayed);
        assert_eq!(Start::at_launch(false), Start::Jitter);
    }

    #[test]
    fn random_delay_stays_in_the_second_half() {
        for _ in 0..200 {
            let d = startup_delay(300).as_secs();
            assert!((151..=300).contains(&d));
        }
    }
}
