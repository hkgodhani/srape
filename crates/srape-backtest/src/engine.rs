use chrono::Timelike;
use std::mem;

use srape_core::Tick;
use srape_execution::broker::{Broker, BrokerExecutionReport};
use srape_execution::event::Event;
use srape_execution::{EventSink, NullEventSink};
use srape_strategy::context::Context;
use srape_strategy::strategy::Strategy;

use crate::result::{BacktestConfig, BacktestResult, EquitySampling};

pub struct BacktestEngine<S: Strategy, B: Broker> {
    pub strategy: S,
    pub broker: B,
    pub config: BacktestConfig,
    pub event_sink: Box<dyn EventSink>,
    tick_count: u64,
    prev_minute: Option<u32>,
    prev_hour: Option<u32>,
    trades: Vec<srape_core::Trade>,
    equity_curve: Vec<srape_core::AccountSnapshot>,
}

impl<S: Strategy, B: Broker> BacktestEngine<S, B> {
    pub fn new(strategy: S, broker: B, config: BacktestConfig) -> Self {
        Self {
            strategy, broker, config,
            event_sink: Box::new(NullEventSink),
            tick_count: 0,
            prev_minute: None, prev_hour: None,
            trades: Vec::new(),
            equity_curve: Vec::new(),
        }
    }

    pub fn with_event_sink(mut self, sink: Box<dyn EventSink>) -> Self {
        self.event_sink = sink;
        self
    }

    pub fn run<I: Iterator<Item = Tick>>(&mut self, ticks: I) -> BacktestResult {
        self.strategy.reset();
        self.broker.reset();
        self.event_sink.begin_backtest();
        for tick in ticks {
            self.tick(tick);
        }
        self.finalize()
    }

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

        // 1. Tick event with spread + avg_spread
        let avg_spread = self.strategy.avg_spread();
        self.event_sink.record(Event::Tick {
            tick: self.tick_count,
            time: tick.time,
            ask: tick.ask,
            bid: tick.bid,
            spread: tick.spread(),
            avg_spread,
        });

        // 2. Broker processes tick checks SL/TP + pending triggers
        let report: BrokerExecutionReport = self.broker.on_tick(&tick);

        // 3. Auto-close events (SL/TP hit)
        for result in &report.auto_closes {
            let event = match &result.exec_type {
                srape_core::ExecutionType::StopLoss => Event::StopLossHit {
                    tick: self.tick_count, time: tick.time,
                    position_id: result.position_id,
                    exit_price: result.fill_price, pnl: 0.0,
                },
                srape_core::ExecutionType::TakeProfit => Event::TakeProfitHit {
                    tick: self.tick_count, time: tick.time,
                    position_id: result.position_id,
                    exit_price: result.fill_price, pnl: 0.0,
                },
                _ => Event::PositionClosed {
                    tick: self.tick_count, time: tick.time,
                    position_id: result.position_id,
                    exit_price: result.fill_price, pnl: 0.0,
                    reason: result.intent_reason.clone(),
                },
            };
            self.event_sink.record(event);
            self.strategy.on_execution(&ctx, result);
        }

        // 4. Pending trigger events
        for result in &report.triggered_pendings {
            self.event_sink.record(Event::PendingTriggered {
                tick: self.tick_count,
                time: tick.time,
                order_id: result.order_id,
                position_id: result.position_id,
                fill_price: result.fill_price,
                side: result.side,
                volume: result.fill_volume,
                stop_loss: result.stop_loss,
            });
            self.strategy.on_execution(&ctx, result);
        }

        // 5. Strategy runs -> returns intents
        let intents = self.strategy.on_tick(&ctx, &tick);

        // 6. Pending order lifecycle events from intents
        for intent in &intents {
            self.event_sink.record(Event::StrategyIntent {
                tick: self.tick_count,
                time: tick.time,
                intent_type: intent.reason().to_string(),
                side: intent.side(),
                price: intent.price(),
                reason: intent.reason().to_string(),
            });
            match intent {
                srape_core::Intent::OpenPending { order_id, side, order_type, price, volume, stop_loss, take_profit, reason: _ } => {
                    self.event_sink.record(Event::PendingPlaced {
                        tick: self.tick_count,
                        time: tick.time,
                        order_id: order_id.unwrap_or_default(),
                        side: *side,
                        order_type: *order_type,
                        price: *price,
                        volume: *volume,
                        stop_loss: *stop_loss,
                        take_profit: *take_profit,
                    });
                }
                srape_core::Intent::CancelPending { order_id, reason } => {
                    self.event_sink.record(Event::PendingCancelled {
                        tick: self.tick_count,
                        time: tick.time,
                        order_id: *order_id,
                        reason: reason.clone(),
                    });
                }
                _ => {}
            }
        }

        // 7. Broker processes intents
        let fill_results = self.broker.place_intents(&intents);

        // 8. Fill events from intent processing
        for result in &fill_results {
            if result.exec_type == srape_core::ExecutionType::PendingTriggered {
                self.event_sink.record(Event::PendingTriggered {
                    tick: self.tick_count,
                    time: tick.time,
                    order_id: result.order_id,
                    position_id: result.position_id,
                    fill_price: result.fill_price,
                    side: result.side,
                    volume: result.fill_volume,
                    stop_loss: result.stop_loss,
                });
            }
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

    pub fn finalize(&mut self) -> BacktestResult {
        let trades = mem::take(&mut self.trades);
        let equity = mem::take(&mut self.equity_curve);
        let metrics = crate::result::BacktestMetrics::compute(&trades, &equity);

        let diagnostics = crate::result::Diagnostics {
            total_ticks: self.tick_count,
            ..Default::default()
        };

        self.event_sink.end_backtest();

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
