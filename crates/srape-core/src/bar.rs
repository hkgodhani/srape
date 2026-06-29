use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BarSize {
    M1,
    M5,
    M15,
    M30,
    H1,
    H4,
    D1,
}

impl BarSize {
    pub fn minutes(&self) -> i64 {
        match self {
            BarSize::M1 => 1,
            BarSize::M5 => 5,
            BarSize::M15 => 15,
            BarSize::M30 => 30,
            BarSize::H1 => 60,
            BarSize::H4 => 240,
            BarSize::D1 => 1440,
        }
    }
}

impl fmt::Display for BarSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BarSize::M1 => write!(f, "1m"),
            BarSize::M5 => write!(f, "5m"),
            BarSize::M15 => write!(f, "15m"),
            BarSize::M30 => write!(f, "30m"),
            BarSize::H1 => write!(f, "1h"),
            BarSize::H4 => write!(f, "4h"),
            BarSize::D1 => write!(f, "1d"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bar {
    pub time: DateTime<Utc>,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: u64,
    pub size: BarSize,
}

impl Bar {
    pub fn new(time: DateTime<Utc>, open: f64, high: f64, low: f64, close: f64, volume: u64, size: BarSize) -> Self {
        Self { time, open, high, low, close, volume, size }
    }

    pub fn range(&self) -> f64 {
        self.high - self.low
    }

    pub fn body(&self) -> f64 {
        (self.close - self.open).abs()
    }

    pub fn is_bullish(&self) -> bool {
        self.close >= self.open
    }

    pub fn typ_price(&self) -> f64 {
        (self.high + self.low + self.close) / 3.0
    }
}
