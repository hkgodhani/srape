use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderSide {
    Buy,
    Sell,
}

impl OrderSide {
    pub fn opposite(&self) -> Self {
        match self {
            OrderSide::Buy => OrderSide::Sell,
            OrderSide::Sell => OrderSide::Buy,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderType {
    Market,
    Limit,
    Stop,
    BuyStop,
    SellStop,
    BuyLimit,
    SellLimit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderStatus {
    Pending,
    Placed,
    Filled,
    PartiallyFilled,
    Cancelled,
    Expired,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Order {
    pub id: Uuid,
    pub time: DateTime<Utc>,
    pub side: OrderSide,
    pub order_type: OrderType,
    pub price: f64,
    pub volume: f64,
    pub filled_volume: f64,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
    pub trailing_stop_distance: Option<f64>,
    pub comment: Option<String>,
    pub magic_number: u32,
    pub status: OrderStatus,
}

impl Order {
    pub fn new(side: OrderSide, order_type: OrderType, price: f64, volume: f64) -> Self {
        Self {
            id: Uuid::new_v4(),
            time: Utc::now(),
            side,
            order_type,
            price,
            volume,
            filled_volume: 0.0,
            stop_loss: None,
            take_profit: None,
            trailing_stop_distance: None,
            comment: None,
            magic_number: 0,
            status: OrderStatus::Pending,
        }
    }

    pub fn is_filled(&self) -> bool {
        self.filled_volume >= self.volume
    }

    pub fn remaining_volume(&self) -> f64 {
        (self.volume - self.filled_volume).max(0.0)
    }
}
