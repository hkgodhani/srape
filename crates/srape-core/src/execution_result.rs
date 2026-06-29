use uuid::Uuid;

use crate::order::OrderSide;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionType {
    PendingTriggered,
    StopLoss,
    TakeProfit,
    ManualClose,
    IntentFilled,
}

#[derive(Debug, Clone)]
pub struct ExecutionResult {
    pub order_id: Uuid,
    pub position_id: Uuid,
    pub exec_type: ExecutionType,
    pub intent_reason: String,
    pub fill_price: f64,
    pub fill_volume: f64,
    pub side: OrderSide,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
    pub commission: f64,
    pub spread_paid: f64,
}
