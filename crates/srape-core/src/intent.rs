use uuid::Uuid;

use crate::order::{OrderSide, OrderType};

#[derive(Debug, Clone)]
pub enum Intent {
    OpenMarket {
        side: OrderSide,
        volume: f64,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
        reason: String,
    },
    OpenPending {
        order_id: Option<Uuid>,
        side: OrderSide,
        order_type: OrderType,
        price: f64,
        volume: f64,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
        reason: String,
    },
    ClosePosition {
        position_id: Uuid,
        reason: String,
    },
    ModifyPosition {
        position_id: Uuid,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
    },
    CancelPending {
        order_id: Uuid,
        reason: String,
    },
    None,
}

impl Intent {
    pub fn reason(&self) -> &str {
        match self {
            Intent::OpenMarket { reason, .. }
            | Intent::OpenPending { reason, .. }
            | Intent::ClosePosition { reason, .. }
            | Intent::CancelPending { reason, .. } => reason,
            Intent::ModifyPosition { .. } => "modify_position",
            Intent::None => "none",
        }
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Intent::None)
    }

    pub fn side(&self) -> Option<OrderSide> {
        match self {
            Intent::OpenMarket { side, .. } | Intent::OpenPending { side, .. } => Some(*side),
            _ => None,
        }
    }

    pub fn volume(&self) -> f64 {
        match self {
            Intent::OpenMarket { volume, .. } | Intent::OpenPending { volume, .. } => *volume,
            _ => 0.0,
        }
    }

    pub fn price(&self) -> Option<f64> {
        match self {
            Intent::OpenPending { price, .. } => Some(*price),
            Intent::OpenMarket { .. } => None,
            _ => None,
        }
    }

    pub fn order_id(&self) -> Option<Uuid> {
        match self {
            Intent::OpenPending { order_id, .. } => *order_id,
            Intent::CancelPending { order_id, .. } => Some(*order_id),
            _ => None,
        }
    }
}
