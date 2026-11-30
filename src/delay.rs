//! Random start delay for the first check of each site after the app starts.

use std::time::Duration;

/// Half the interval plus a random 1 to half-interval seconds, so the first check lands in the second half.
pub fn startup_delay(interval_secs: u64) -> Duration {
    delay_for(interval_secs, random_u64())
}

fn delay_for(interval_secs: u64, roll: u64) -> Duration {
    let half = (interval_secs / 2).max(1);
    Duration::from_secs(half + 1 + roll % half)
}

fn random_u64() -> u64 {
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
    fn random_delay_stays_in_the_second_half() {
        for _ in 0..200 {
            let d = startup_delay(300).as_secs();
            assert!((151..=300).contains(&d));
        }
    }
}
