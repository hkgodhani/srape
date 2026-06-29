use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::instrument::Instrument;
use crate::order::OrderSide;
use crate::trade::Trade;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub id: Uuid,
    pub side: OrderSide,
    pub open_time: DateTime<Utc>,
    pub open_price: f64,
    pub current_price: f64,
    pub volume: f64,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
    pub trailing_stop_distance: Option<f64>,
    pub highest_price: f64,
    pub lowest_price: f64,
    pub commission: f64,
    pub swap: f64,
}

impl Position {
    pub fn new(side: OrderSide, price: f64, volume: f64, open_time: DateTime<Utc>) -> Self {
        Self {
            id: Uuid::new_v4(),
            side,
            open_time,
            open_price: price,
            current_price: price,
            volume,
            stop_loss: None,
            take_profit: None,
            trailing_stop_distance: None,
            highest_price: price,
            lowest_price: price,
            commission: 0.0,
            swap: 0.0,
        }
    }

    pub fn unrealized_pnl(&self) -> f64 {
        let diff = match self.side {
            OrderSide::Buy => self.current_price - self.open_price,
            OrderSide::Sell => self.open_price - self.current_price,
        };
        diff * 100.0 * self.volume
    }

    pub fn unrealized_pnl_instrument(&self, instrument: &Instrument) -> f64 {
        instrument.pnl(self.side, self.open_price, self.current_price, self.volume)
    }

    pub fn unrealized_pips(&self) -> f64 {
        let diff = match self.side {
            OrderSide::Buy => self.current_price - self.open_price,
            OrderSide::Sell => self.open_price - self.current_price,
        };
        diff * 10000.0
    }

    pub fn update_price(&mut self, price: f64) {
        self.current_price = price;
        if price > self.highest_price {
            self.highest_price = price;
        }
        if price < self.lowest_price {
            self.lowest_price = price;
        }
    }

    pub fn mfe(&self) -> f64 {
        match self.side {
            OrderSide::Buy => (self.highest_price - self.open_price) * 10000.0,
            OrderSide::Sell => (self.open_price - self.lowest_price) * 10000.0,
        }
    }

    pub fn mae(&self) -> f64 {
        match self.side {
            OrderSide::Buy => (self.open_price - self.lowest_price) * 10000.0,
            OrderSide::Sell => (self.highest_price - self.open_price) * 10000.0,
        }
    }

    pub fn duration(&self, now: DateTime<Utc>) -> chrono::TimeDelta {
        now - self.open_time
    }

    pub fn into_trade(self, exit_price: f64, exit_reason: String, exit_time: DateTime<Utc>, instrument: &Instrument) -> Trade {
        let pnl = instrument.pnl(self.side, self.open_price, exit_price, self.volume);
        let pips = match self.side {
            OrderSide::Buy => (exit_price - self.open_price) * 10000.0,
            OrderSide::Sell => (self.open_price - exit_price) * 10000.0,
        };
        let mfe_pips = self.mfe();
        let mae_pips = self.mae();
        Trade {
            id: Uuid::new_v4(),
            position_id: self.id,
            side: self.side,
            open_time: self.open_time,
            close_time: exit_time,
            open_price: self.open_price,
            close_price: exit_price,
            volume: self.volume,
            gross_profit: pnl,
            net_profit: pnl - self.commission - self.swap,
            commission: self.commission,
            swap: self.swap,
            pips,
            mfe_pips,
            mae_pips,
            duration_secs: 0,
            spread_avg: 0.0,
            exit_reason,
            magic_number: 0,
            comment: None,
        }
    }

    pub fn should_take_profit(&self) -> bool {
        self.take_profit
            .map(|tp| match self.side {
                OrderSide::Buy => self.current_price >= tp,
                OrderSide::Sell => self.current_price <= tp,
            })
            .unwrap_or(false)
    }

    pub fn should_stop_loss(&self) -> bool {
        self.stop_loss
            .map(|sl| match self.side {
                OrderSide::Buy => self.current_price <= sl,
                OrderSide::Sell => self.current_price >= sl,
            })
            .unwrap_or(false)
    }
}
