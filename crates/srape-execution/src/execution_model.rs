use srape_core::{Instrument, Intent, Tick};

#[derive(Debug, Clone)]
pub struct FillPrice {
    pub price: f64,
    pub spread_paid: f64,
    pub slippage: f64,
}

pub trait ExecutionModel {
    fn fill_price(&mut self, intent: &Intent, tick: &Tick, instrument: &Instrument) -> FillPrice;
    fn name(&self) -> &str;
}

pub struct IdealExecution;

impl ExecutionModel for IdealExecution {
    fn fill_price(&mut self, intent: &Intent, tick: &Tick, _instrument: &Instrument) -> FillPrice {
        let price = intent.price().unwrap_or_else(|| tick.mid());
        FillPrice {
            price,
            spread_paid: tick.spread(),
            slippage: 0.0,
        }
    }

    fn name(&self) -> &str {
        "ideal"
    }
}
