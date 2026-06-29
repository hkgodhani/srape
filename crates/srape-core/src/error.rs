use thiserror::Error;

#[derive(Error, Debug)]
pub enum CoreError {
    #[error("Invalid price: {0}")]
    InvalidPrice(String),
    #[error("Invalid volume: {0}")]
    InvalidVolume(String),
    #[error("Invalid side: {0}")]
    InvalidSide(String),
    #[error("Invalid state: {0}")]
    InvalidState(String),
    #[error("Order not found: {0}")]
    OrderNotFound(String),
    #[error("Position not found: {0}")]
    PositionNotFound(String),
}
