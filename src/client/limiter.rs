//! Request spacing, backoff with jitter, `Retry-After`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::time::Instant;

/// Spaces requests evenly: at most `per_minute` start in any minute, shared by every clone of a
/// client. No bursts, so a window of sixty seconds never sees more than the rate.
#[derive(Debug)]
pub(crate) struct Limiter {
    interval: Duration,
    next: Mutex<Option<Instant>>,
}

impl Limiter {
    pub(crate) fn new(per_minute: u32) -> Self {
        let interval =
            Duration::from_secs(60).checked_div(per_minute.max(1)).unwrap_or(Duration::from_secs(60));
        Limiter { interval, next: Mutex::new(None) }
    }

    /// Wait for this request's slot.
    pub(crate) async fn acquire(&self) {
        let at = {
            let mut next = self.next.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let now = Instant::now();
            let at = next.map_or(now, |n| n.max(now));
            *next = Some(at.checked_add(self.interval).unwrap_or(at));
            at
        };
        tokio::time::sleep_until(at).await;
    }

    /// Push the next slot to at least `until` (a server asked to wait).
    pub(crate) fn hold_until(&self, until: Instant) {
        let mut next = self.next.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *next = Some(next.map_or(until, |n| n.max(until)));
    }
}

/// Full jitter: a random delay in `[0, min(cap, base · 2^attempt)]`.
pub(crate) fn backoff(attempt: u32) -> Duration {
    const BASE_MS: u64 = 1_000;
    const CAP_MS: u64 = 60_000;
    let ceiling = BASE_MS.saturating_mul(1u64 << attempt.min(16)).min(CAP_MS);
    Duration::from_millis(random().checked_rem(ceiling.saturating_add(1)).unwrap_or(0))
}

/// `Retry-After` in seconds; HTTP dates are not used by the platform.
pub(crate) fn retry_after(value: &str) -> Option<Duration> {
    let secs: u64 = value.trim().parse().ok()?;
    Some(Duration::from_secs(secs.min(3_600)))
}

/// A xorshift seeded from the clock and a counter: enough to keep clients apart.
fn random() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos().into());
    let mut x = COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed) ^ nanos;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_stays_under_the_cap() {
        for attempt in 0..40 {
            assert!(backoff(attempt) <= Duration::from_secs(60));
        }
        assert!(backoff(0) <= Duration::from_secs(1));
    }

    #[test]
    fn retry_after_seconds() {
        assert_eq!(retry_after(" 30 "), Some(Duration::from_secs(30)));
        assert_eq!(retry_after("Wed, 21 Oct 2015 07:28:00 GMT"), None);
        assert_eq!(retry_after("999999"), Some(Duration::from_secs(3_600)));
    }

    #[tokio::test(start_paused = true)]
    async fn spacing_never_exceeds_the_rate() {
        let limiter = Limiter::new(300);
        let start = Instant::now();
        for _ in 0..301 {
            limiter.acquire().await;
        }
        // 301 requests at 300 a minute take at least a minute.
        assert!(Instant::now() - start >= Duration::from_secs(60));
    }

    #[tokio::test(start_paused = true)]
    async fn two_clones_issuing_600_concurrently_never_exceed_300_in_any_minute() {
        let limiter = std::sync::Arc::new(Limiter::new(300));
        let times = std::sync::Arc::new(Mutex::new(std::vec::Vec::new()));
        let mut tasks = std::vec::Vec::new();
        for _ in 0..2 {
            for _ in 0..300 {
                let (limiter, times) = (limiter.clone(), times.clone());
                tasks.push(tokio::spawn(async move {
                    limiter.acquire().await;
                    times.lock().unwrap().push(Instant::now());
                }));
            }
        }
        for t in tasks {
            t.await.unwrap();
        }
        let mut times = times.lock().unwrap().clone();
        times.sort();
        assert_eq!(times.len(), 600);
        // Any window [t, t + 60 s) starting at a request holds at most 300 requests.
        for (a, b) in times.iter().zip(times.iter().skip(300)) {
            assert!(*b - *a >= Duration::from_secs(60), "{:?}", *b - *a);
        }
    }
}
