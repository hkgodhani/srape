use chrono::{DateTime, Utc};
use srape_core::{OrderSide, OrderType};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SerializableEvent {
    pub tick: u64,
    pub time: String,
    pub event_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_price: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_price: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_loss: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_sl: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_sl: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_price: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ask: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bid: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spread: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avg_spread: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pnl: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trail_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intent_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Event {
    Tick {
        tick: u64,
        time: DateTime<Utc>,
        ask: f64,
        bid: f64,
        spread: f64,
        avg_spread: f64,
    },
    PendingPlaced {
        tick: u64,
        time: DateTime<Utc>,
        order_id: Uuid,
        side: OrderSide,
        order_type: OrderType,
        price: f64,
        volume: f64,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
    },
    PendingModified {
        tick: u64,
        time: DateTime<Utc>,
        order_id: Uuid,
        side: OrderSide,
        old_price: f64,
        new_price: f64,
        old_sl: Option<f64>,
        new_sl: Option<f64>,
        reason: String,
    },
    PendingCancelled {
        tick: u64,
        time: DateTime<Utc>,
        order_id: Uuid,
        reason: String,
    },
    PendingTriggered {
        tick: u64,
        time: DateTime<Utc>,
        order_id: Uuid,
        position_id: Uuid,
        fill_price: f64,
        side: OrderSide,
        volume: f64,
        stop_loss: Option<f64>,
    },
    PositionOpened {
        tick: u64,
        time: DateTime<Utc>,
        position_id: Uuid,
        side: OrderSide,
        price: f64,
        volume: f64,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
    },
    PositionModified {
        tick: u64,
        time: DateTime<Utc>,
        position_id: Uuid,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
    },
    TrailingAdjusted {
        tick: u64,
        time: DateTime<Utc>,
        position_id: Uuid,
        side: OrderSide,
        old_sl: Option<f64>,
        new_sl: f64,
        trail_type: String,
    },
    StopLossHit {
        tick: u64,
        time: DateTime<Utc>,
        position_id: Uuid,
        exit_price: f64,
        pnl: f64,
    },
    TakeProfitHit {
        tick: u64,
        time: DateTime<Utc>,
        position_id: Uuid,
        exit_price: f64,
        pnl: f64,
    },
    PositionClosed {
        tick: u64,
        time: DateTime<Utc>,
        position_id: Uuid,
        exit_price: f64,
        pnl: f64,
        reason: String,
    },
    StrategyIntent {
        tick: u64,
        time: DateTime<Utc>,
        intent_type: String,
        side: Option<OrderSide>,
        price: Option<f64>,
        reason: String,
    },
}

impl Event {
    pub fn tick(&self) -> u64 {
        match self {
            Event::Tick { tick, .. } => *tick,
            Event::PendingPlaced { tick, .. } => *tick,
            Event::PendingModified { tick, .. } => *tick,
            Event::PendingCancelled { tick, .. } => *tick,
            Event::PendingTriggered { tick, .. } => *tick,
            Event::PositionOpened { tick, .. } => *tick,
            Event::PositionModified { tick, .. } => *tick,
            Event::TrailingAdjusted { tick, .. } => *tick,
            Event::StopLossHit { tick, .. } => *tick,
            Event::TakeProfitHit { tick, .. } => *tick,
            Event::PositionClosed { tick, .. } => *tick,
            Event::StrategyIntent { tick, .. } => *tick,
        }
    }

    pub fn to_serializable(&self) -> SerializableEvent {
        let fmt = |dt: &DateTime<Utc>| dt.format("%Y-%m-%d %H:%M:%S%.3f").to_string();
        let side_str = |s: &Option<OrderSide>| s.as_ref().map(|s| format!("{:?}", s));

        match self {
            Event::Tick { tick, time, ask, bid, spread, avg_spread } => SerializableEvent {
                tick: *tick, time: fmt(time), event_type: "Tick".into(),
                ask: Some(*ask), bid: Some(*bid), spread: Some(*spread), avg_spread: Some(*avg_spread),
                ..Default::default()
            },
            Event::PendingPlaced { tick, time, order_id, side, order_type: _, price, volume, stop_loss, take_profit: _ } => SerializableEvent {
                tick: *tick, time: fmt(time), event_type: "PendingCreated".into(),
                order_id: Some(order_id.to_string()), side: side_str(&Some(*side)),
                price: Some(*price), volume: Some(*volume), stop_loss: *stop_loss,
                ..Default::default()
            },
            Event::PendingModified { tick, time, order_id, side, old_price, new_price, old_sl, new_sl, reason } => SerializableEvent {
                tick: *tick, time: fmt(time), event_type: "PendingModified".into(),
                order_id: Some(order_id.to_string()), side: side_str(&Some(*side)),
                old_price: Some(*old_price), new_price: Some(*new_price),
                old_sl: *old_sl, new_sl: *new_sl,
                reason: Some(reason.clone()),
                ..Default::default()
            },
            Event::PendingCancelled { tick, time, order_id, reason } => SerializableEvent {
                tick: *tick, time: fmt(time), event_type: "PendingCancelled".into(),
                order_id: Some(order_id.to_string()), reason: Some(reason.clone()),
                ..Default::default()
            },
            Event::PendingTriggered { tick, time, order_id, position_id, fill_price, side, volume, stop_loss } => SerializableEvent {
                tick: *tick, time: fmt(time), event_type: "PendingFilled".into(),
                order_id: Some(order_id.to_string()), position_id: Some(position_id.to_string()),
                side: side_str(&Some(*side)), fill_price: Some(*fill_price), volume: Some(*volume),
                stop_loss: *stop_loss,
                ..Default::default()
            },
            Event::PositionOpened { tick, time, position_id, side, price, volume, stop_loss, take_profit: _ } => SerializableEvent {
                tick: *tick, time: fmt(time), event_type: "PositionOpened".into(),
                position_id: Some(position_id.to_string()), side: side_str(&Some(*side)),
                price: Some(*price), volume: Some(*volume), stop_loss: *stop_loss,
                ..Default::default()
            },
            Event::PositionModified { tick, time, position_id, stop_loss, take_profit: _ } => SerializableEvent {
                tick: *tick, time: fmt(time), event_type: "PositionModified".into(),
                position_id: Some(position_id.to_string()), stop_loss: *stop_loss,
                ..Default::default()
            },
            Event::TrailingAdjusted { tick, time, position_id, side, old_sl, new_sl, trail_type } => SerializableEvent {
                tick: *tick, time: fmt(time), event_type: "TrailingAdjusted".into(),
                position_id: Some(position_id.to_string()), side: side_str(&Some(*side)),
                old_sl: *old_sl, new_sl: Some(*new_sl), trail_type: Some(trail_type.clone()),
                ..Default::default()
            },
            Event::StopLossHit { tick, time, position_id, exit_price, pnl } => SerializableEvent {
                tick: *tick, time: fmt(time), event_type: "StopLossHit".into(),
                position_id: Some(position_id.to_string()), fill_price: Some(*exit_price),
                pnl: Some(*pnl),
                ..Default::default()
            },
            Event::TakeProfitHit { tick, time, position_id, exit_price, pnl } => SerializableEvent {
                tick: *tick, time: fmt(time), event_type: "TakeProfitHit".into(),
                position_id: Some(position_id.to_string()), fill_price: Some(*exit_price),
                pnl: Some(*pnl),
                ..Default::default()
            },
            Event::PositionClosed { tick, time, position_id, exit_price, pnl, reason } => SerializableEvent {
                tick: *tick, time: fmt(time), event_type: "PositionClosed".into(),
                position_id: Some(position_id.to_string()), fill_price: Some(*exit_price),
                pnl: Some(*pnl), reason: Some(reason.clone()),
                ..Default::default()
            },
            Event::StrategyIntent { tick, time, intent_type, side, price, reason } => SerializableEvent {
                tick: *tick, time: fmt(time), event_type: "StrategyIntent".into(),
                side: side_str(side), price: *price, reason: Some(intent_type.clone()),
                intent_reason: Some(reason.clone()),
                ..Default::default()
            },
        }
    }
}

impl std::default::Default for SerializableEvent {
    fn default() -> Self {
        Self {
            tick: 0, time: String::new(), event_type: String::new(),
            order_id: None, position_id: None, side: None,
            price: None, old_price: None, new_price: None,
            stop_loss: None, old_sl: None, new_sl: None,
            fill_price: None, volume: None,
            ask: None, bid: None, spread: None, avg_spread: None,
            pnl: None, reason: None, trail_type: None,
            intent_reason: None,
        }
    }
}
