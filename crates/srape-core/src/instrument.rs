use serde::{Deserialize, Serialize};

use crate::order::OrderSide;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Instrument {
    pub symbol: String,
    pub contract_size: f64,
    pub tick_size: f64,
    pub digits: u32,
    pub point: f64,
    pub min_lot: f64,
    pub max_lot: f64,
    pub lot_step: f64,
    pub quote_currency: String,
}

impl Instrument {
    pub fn pnl(&self, side: OrderSide, entry: f64, exit: f64, lots: f64) -> f64 {
        let diff = match side {
            OrderSide::Buy => exit - entry,
            OrderSide::Sell => entry - exit,
        };
        diff * self.contract_size * lots
    }

    pub fn xauusd() -> Self {
        Self {
            symbol: "XAUUSD".into(),
            contract_size: 100.0,
            tick_size: 0.01,
            digits: 2,
            point: 0.01,
            min_lot: 0.01,
            max_lot: 100.0,
            lot_step: 0.01,
            quote_currency: "USD".into(),
        }
    }
}

impl Default for Instrument {
    fn default() -> Self {
        Self::xauusd()
    }
}
