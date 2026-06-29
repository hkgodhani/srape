use srape_core::{ExecutionResult, Intent, Tick};

use crate::context::Context;

pub trait Strategy {
    fn name(&self) -> &str;

    fn on_tick(&mut self, ctx: &Context, tick: &Tick) -> Vec<Intent>;

    fn on_execution(&mut self, _ctx: &Context, _result: &ExecutionResult) {}

    fn avg_spread(&self) -> f64 { 0.0 }

    fn reset(&mut self);
}
