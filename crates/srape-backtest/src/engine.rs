use chrono::Timelike;
use std::mem;

use srape_core::Tick;
use srape_execution::broker::{Broker, BrokerExecutionReport};
use srape_strategy::context::Context;
use srape_strategy::strategy::Strategy;

use crate::result::{BacktestConfig, BacktestResult, EquitySampling};

pub struct BacktestEngine<S: Strategy, B: Broker> {
    pub strategy: S,
    pub broker: B,
    pub config: BacktestConfig,
    tick_count: u64,
    prev_minute: Option<u32>,
    prev_hour: Option<u32>,
    trades: Vec<srape_core::Trade>,
    equity_curve: Vec<srape_core::AccountSnapshot>,
}

impl<S: Strategy, B: Broker> BacktestEngine<S, B> {
    pub fn new(strategy: S, broker: B, config: BacktestConfig) -> Self {
        Self { strategy, broker, config, tick_count: 0, prev_minute: None, prev_hour: None, trades: Vec::new(), equity_curve: Vec::new() }
    }

    pub fn run<I: Iterator<Item = Tick>>(&mut self, ticks: I) -> BacktestResult {
        self.strategy.reset();
        self.broker.reset();

        for tick in ticks {
            self.tick(tick);
        }

        self.finalize()
    }

    /// Process a single tick (streaming-friendly).
    pub fn tick(&mut self, tick: Tick) {
        self.tick_count += 1;

        let ctx = Context {
            time: tick.time,
            spread: tick.spread(),
            bars_1s: Vec::new(),
            bars_5s: Vec::new(),
            bars_15s: Vec::new(),
            bars_1m: Vec::new(),
            bars_5m: Vec::new(),
            bars_15m: Vec::new(),
            bars_1h: Vec::new(),
        };

        let report: BrokerExecutionReport = self.broker.on_tick(&tick);

        for result in &report.auto_closes {
            self.strategy.on_execution(&ctx, result);
        }
        for result in &report.triggered_pendings {
            self.strategy.on_execution(&ctx, result);
        }

        let intents = self.strategy.on_tick(&ctx, &tick);

        let fill_results = self.broker.place_intents(&intents);

        for result in &fill_results {
            self.strategy.on_execution(&ctx, result);
        }

        self.trades.extend(self.broker.collect_trades());

        let record = match self.config.equity_sampling {
            EquitySampling::EveryTick => true,
            EquitySampling::EveryNTicks(n) => self.tick_count % n == 0,
            EquitySampling::EveryMinute => {
                let m = tick.time.minute();
                let should = self.prev_minute.map_or(true, |pm| m != pm);
                if should { self.prev_minute = Some(m); }
                should
            }
            EquitySampling::EveryHour => {
                let h = tick.time.hour();
                let should = self.prev_hour.map_or(true, |ph| h != ph);
                if should { self.prev_hour = Some(h); }
                should
            }
        };

        if record {
            let snap = self.broker.account().snapshot(tick.time);
            self.equity_curve.push(snap);
        }
    }

    /// Finalize and return the BacktestResult, resetting internal state.
    pub fn finalize(&mut self) -> BacktestResult {
        let trades = mem::take(&mut self.trades);
        let equity = mem::take(&mut self.equity_curve);
        let metrics = crate::result::BacktestMetrics::compute(&trades, &equity);

        let diagnostics = crate::result::Diagnostics {
            total_ticks: self.tick_count,
            ..Default::default()
        };

        BacktestResult {
            trades,
            equity,
            metrics,
            events: None,
            diagnostics,
        }
    }

    pub fn reset(&mut self) {
        self.strategy.reset();
        self.broker.reset();
        self.tick_count = 0;
        self.prev_minute = None;
        self.prev_hour = None;
        self.trades.clear();
        self.equity_curve.clear();
    }
}
