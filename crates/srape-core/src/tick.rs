use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tick {
    pub time: DateTime<Utc>,
    pub ask: f64,
    pub bid: f64,
}

impl Tick {
    pub fn new(time: DateTime<Utc>, ask: f64, bid: f64) -> Self {
        Self { time, ask, bid }
    }

    pub fn mid(&self) -> f64 {
        (self.ask + self.bid) / 2.0
    }

    pub fn spread(&self) -> f64 {
        self.ask - self.bid
    }

    pub fn spread_pips(&self) -> f64 {
        self.spread() * 10000.0
    }
}
