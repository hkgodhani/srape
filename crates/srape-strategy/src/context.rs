use chrono::{DateTime, Datelike, Timelike, Utc};

use srape_core::Bar;

#[derive(Debug, Clone)]
pub struct Context {
    pub time: DateTime<Utc>,
    pub spread: f64,
    pub bars_1s: Vec<Bar>,
    pub bars_5s: Vec<Bar>,
    pub bars_15s: Vec<Bar>,
    pub bars_1m: Vec<Bar>,
    pub bars_5m: Vec<Bar>,
    pub bars_15m: Vec<Bar>,
    pub bars_1h: Vec<Bar>,
}

impl Context {
    pub fn new(time: DateTime<Utc>) -> Self {
        Self {
            time,
            spread: 0.0,
            bars_1s: Vec::new(),
            bars_5s: Vec::new(),
            bars_15s: Vec::new(),
            bars_1m: Vec::new(),
            bars_5m: Vec::new(),
            bars_15m: Vec::new(),
            bars_1h: Vec::new(),
        }
    }

    pub fn current_bar(&self) -> Option<&Bar> {
        self.bars_1m.last()
    }

    pub fn hour(&self) -> u32 {
        self.time.hour()
    }

    pub fn minute(&self) -> u32 {
        self.time.minute()
    }

    pub fn weekday(&self) -> chrono::Weekday {
        self.time.weekday()
    }
}
