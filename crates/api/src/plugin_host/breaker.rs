use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const LIMIT: usize = 30;
const WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Window {
    hits: VecDeque<Instant>,
    rejected: Option<Instant>,
}

#[derive(Default)]
pub struct AppBreaker {
    apps: Mutex<HashMap<String, Window>>,
}

impl AppBreaker {
    pub fn admit(&self, app: &str) -> Result<(), Duration> {
        self.admit_at(app, Instant::now())
    }

    pub fn throttled(&self, app: &str) -> bool {
        self.throttled_at(app, Instant::now())
    }

    fn admit_at(&self, app: &str, now: Instant) -> Result<(), Duration> {
        let mut apps = self
            .apps
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let window = apps.entry(app.to_string()).or_default();
        while window
            .hits
            .front()
            .is_some_and(|hit| now.saturating_duration_since(*hit) >= WINDOW)
        {
            window.hits.pop_front();
        }
        if window.hits.len() >= LIMIT {
            window.rejected = Some(now);
            let oldest = window.hits.front().copied().unwrap_or(now);
            return Err(WINDOW.saturating_sub(now.saturating_duration_since(oldest)));
        }
        window.hits.push_back(now);
        Ok(())
    }

    fn throttled_at(&self, app: &str, now: Instant) -> bool {
        let apps = self
            .apps
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        apps.get(app)
            .and_then(|window| window.rejected)
            .is_some_and(|at| now.saturating_duration_since(at) < WINDOW)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thirty_per_minute_pass_and_the_next_is_rejected_until_the_window_slides() {
        let breaker = AppBreaker::default();
        let start = Instant::now();
        for _ in 0..LIMIT {
            assert!(breaker.admit_at("notes", start).is_ok());
        }
        assert!(!breaker.throttled_at("notes", start));
        let wait = breaker
            .admit_at("notes", start + Duration::from_secs(10))
            .unwrap_err();
        assert_eq!(wait, Duration::from_secs(50));
        assert!(breaker.throttled_at("notes", start + Duration::from_secs(11)));
        assert!(breaker.admit_at("other", start).is_ok());
        assert!(breaker.admit_at("notes", start + WINDOW).is_ok());
        assert!(!breaker.throttled_at("notes", start + WINDOW + Duration::from_secs(11)));
    }
}
