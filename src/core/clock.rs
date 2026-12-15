//! Compatibility with Three's Clock. New code can use Timer for explicit updates.
use crate::utils::now_ms;

/// Legacy clock whose reads consume elapsed time. Units match Three.js.
#[derive(Clone, Debug)]
pub struct Clock {
    /// Start on the first read. Stopping the clock turns this off.
    pub auto_start: bool,
    /// Timestamp at the last start in milliseconds.
    pub start_time: f64,
    /// Timestamp at the previous read in milliseconds.
    pub old_time: f64,
    /// Accumulated time in seconds.
    pub elapsed_time: f64,
    /// Whether reads currently advance the clock.
    pub running: bool,
}

impl Default for Clock {
    fn default() -> Self {
        Self::new(true)
    }
}

impl Clock {
    /// Create a stopped clock with optional automatic start.
    pub fn new(auto_start: bool) -> Self {
        Self {
            auto_start,
            start_time: 0.0,
            old_time: 0.0,
            elapsed_time: 0.0,
            running: false,
        }
    }

    /// Reset the accumulated time and begin measuring.
    pub fn start(&mut self) {
        self.start_time = now_ms();
        self.old_time = self.start_time;
        self.elapsed_time = 0.0;
        self.running = true;
    }

    /// Include the final interval and require an explicit restart.
    pub fn stop(&mut self) {
        self.get_delta();
        self.running = false;
        self.auto_start = false;
    }

    /// Accumulate a delta, then return elapsed seconds.
    pub fn get_elapsed_time(&mut self) -> f64 {
        self.get_delta();
        self.elapsed_time
    }

    /// Seconds since the previous read, zero on automatic start.
    pub fn get_delta(&mut self) -> f64 {
        if !self.running {
            if self.auto_start {
                self.start();
            }
            return 0.0;
        }
        let time = now_ms();
        let delta = (time - self.old_time) / 1000.0;
        self.old_time = time;
        self.elapsed_time += delta;
        delta
    }
}
