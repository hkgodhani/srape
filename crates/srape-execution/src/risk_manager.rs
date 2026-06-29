use srape_core::{Intent, OrderSide, Position};
use thiserror::Error;
use uuid::Uuid;

#[derive(Error, Debug, Clone)]
pub enum RiskRejection {
    #[error("max exposure exceeded")]
    MaxExposure,
    #[error("max daily loss reached")]
    MaxDailyLoss,
    #[error("max positions reached")]
    MaxPositions { current: usize, max: usize },
    #[error("position not found: {0}")]
    PositionNotFound(Uuid),
    #[error("same side already open")]
    SameSideOpen { side: OrderSide },
}

pub trait RiskManager {
    fn validate_intent(&self, intent: &Intent, positions: &[Position], balance: f64) -> Result<Intent, RiskRejection>;
    fn validate_close(&self, position_id: Uuid, positions: &[Position]) -> Result<(), RiskRejection>;
    fn name(&self) -> &str;
}

pub struct NoRiskManager;

impl RiskManager for NoRiskManager {
    fn validate_intent(&self, intent: &Intent, _positions: &[Position], _balance: f64) -> Result<Intent, RiskRejection> {
        Ok(intent.clone())
    }

    fn validate_close(&self, _position_id: Uuid, _positions: &[Position]) -> Result<(), RiskRejection> {
        Ok(())
    }

    fn name(&self) -> &str {
        "none"
    }
}
