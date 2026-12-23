use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The time of day; tests set their own.
#[derive(Clone)]
pub struct Clock(Option<Arc<AtomicI64>>);

impl Clock {
    pub fn system() -> Clock {
        Clock(None)
    }

    /// A clock that stands still until it is moved.
    pub fn set_to(seconds: i64) -> Clock {
        Clock(Some(Arc::new(AtomicI64::new(seconds * 1000))))
    }

    /// Moves a clock made by [`Clock::set_to`]; every copy of it moves too.
    pub fn advance(&self, seconds: i64) {
        let time = self.0.as_ref().expect("only a test's clock can be moved");
        time.fetch_add(seconds * 1000, Ordering::SeqCst);
    }

    /// Milliseconds since 1970.
    pub fn millis(&self) -> i64 {
        match &self.0 {
            Some(time) => time.load(Ordering::SeqCst),
            None => SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |time| time.as_millis() as i64),
        }
    }

    /// Seconds since 1970.
    pub fn now(&self) -> i64 {
        self.millis().div_euclid(1000)
    }
}
