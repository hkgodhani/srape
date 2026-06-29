use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::order::OrderSide;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trade {
    pub id: Uuid,
    pub position_id: Uuid,
    pub side: OrderSide,
    pub open_time: DateTime<Utc>,
    pub close_time: DateTime<Utc>,
    pub open_price: f64,
    pub close_price: f64,
    pub volume: f64,
    pub gross_profit: f64,
    pub net_profit: f64,
    pub commission: f64,
    pub swap: f64,
    pub pips: f64,
    pub mfe_pips: f64,
    pub mae_pips: f64,
    pub duration_secs: i64,
    pub spread_avg: f64,
    pub exit_reason: String,
    pub magic_number: u32,
    pub comment: Option<String>,
}

impl Trade {
    pub fn win(&self) -> bool {
        self.net_profit > 0.0
    }

    pub fn loss(&self) -> bool {
        self.net_profit <= 0.0
    }

    pub fn r_multiple(&self) -> f64 {
        if self.mae_pips > 0.0 {
            self.pips / self.mae_pips
        } else {
            self.pips.signum()
        }
    }
}
