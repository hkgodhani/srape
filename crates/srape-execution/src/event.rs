use chrono::{DateTime, Utc};
use srape_core::{OrderSide, OrderType};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub enum Event {
    Tick {
        time: DateTime<Utc>,
        ask: f64,
        bid: f64,
    },
    IntentCreated {
        time: DateTime<Utc>,
        intent_type: &'static str,
        reason: String,
    },
    PendingPlaced {
        time: DateTime<Utc>,
        order_id: Uuid,
        side: OrderSide,
        order_type: OrderType,
        price: f64,
        volume: f64,
    },
    PendingCancelled {
        time: DateTime<Utc>,
        order_id: Uuid,
        reason: String,
    },
    PendingTriggered {
        time: DateTime<Utc>,
        order_id: Uuid,
        position_id: Uuid,
        fill_price: f64,
        side: OrderSide,
    },
    PositionOpened {
        time: DateTime<Utc>,
        position_id: Uuid,
        side: OrderSide,
        price: f64,
        volume: f64,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
    },
    PositionModified {
        time: DateTime<Utc>,
        position_id: Uuid,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
    },
    StopLossHit {
        time: DateTime<Utc>,
        position_id: Uuid,
        exit_price: f64,
        pnl: f64,
    },
    TakeProfitHit {
        time: DateTime<Utc>,
        position_id: Uuid,
        exit_price: f64,
        pnl: f64,
    },
    PositionClosed {
        time: DateTime<Utc>,
        position_id: Uuid,
        exit_price: f64,
        pnl: f64,
        reason: String,
    },
}
