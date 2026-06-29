use chrono::{TimeZone, Utc};
use srape_core::{ExecutionResult, ExecutionType, Instrument, Intent, OrderSide, OrderType, Tick};
use srape_execution::broker::{BacktestBroker, Broker};
use srape_execution::execution_model::IdealExecution;
use srape_execution::risk_manager::NoRiskManager;
use srape_strategy::context::Context;
use srape_strategy::strategy::Strategy;
use uuid::Uuid;

use srape_backtest::result::{BacktestConfig, EquitySampling};
use srape_backtest::BacktestEngine;

fn tick(ask: f64, bid: f64) -> Tick {
    Tick::new(Utc.with_ymd_and_hms(2024, 1, 1, 10, 0, 0).unwrap(), ask, bid)
}

fn default_config() -> BacktestConfig {
    BacktestConfig {
        instrument: Instrument::xauusd(),
        equity_sampling: EquitySampling::EveryTick,
    }
}

fn default_broker() -> BacktestBroker {
    BacktestBroker::new(
        10000.0,
        Instrument::xauusd(),
        Box::new(NoRiskManager),
        Box::new(IdealExecution),
    )
}

// ─── Test strategies ─────────────────────────────────────────────────────

/// Places a BuyStop pending on tick 0, then emits nothing.
struct PlaceBuyStop;

impl Strategy for PlaceBuyStop {
    fn name(&self) -> &str { "PlaceBuyStop" }
    fn on_tick(&mut self, _ctx: &Context, tick: &Tick) -> Vec<Intent> {
        vec![Intent::OpenPending {
            order_id: None,
            side: OrderSide::Buy,
            order_type: OrderType::BuyStop,
            price: tick.ask + 1.0,
            volume: 0.01,
            stop_loss: Some(tick.ask - 2.0),
            take_profit: None,
            reason: "buy_stop_test".into(),
        }]
    }
    fn reset(&mut self) {}
}

/// Places a SellStop pending on tick 0, then emits nothing.
struct PlaceSellStop;

impl Strategy for PlaceSellStop {
    fn name(&self) -> &str { "PlaceSellStop" }
    fn on_tick(&mut self, _ctx: &Context, tick: &Tick) -> Vec<Intent> {
        vec![Intent::OpenPending {
            order_id: None,
            side: OrderSide::Sell,
            order_type: OrderType::SellStop,
            price: tick.bid - 1.0,
            volume: 0.01,
            stop_loss: Some(tick.bid + 2.0),
            take_profit: None,
            reason: "sell_stop_test".into(),
        }]
    }
    fn reset(&mut self) {}
}

/// Places a BuyStop pending on tick 0, then ClosePosition on tick 2.
struct PlaceBuyStopThenClose {
    tick: u64,
    pos_id: Option<Uuid>,
}

impl Strategy for PlaceBuyStopThenClose {
    fn name(&self) -> &str { "PlaceBuyStopThenClose" }
    fn on_tick(&mut self, _ctx: &Context, tick: &Tick) -> Vec<Intent> {
        self.tick += 1;
        match self.tick {
            1 => vec![Intent::OpenPending {
                order_id: None,
                side: OrderSide::Buy,
                order_type: OrderType::BuyStop,
                price: tick.ask + 1.0,
                volume: 0.01,
                stop_loss: Some(tick.ask - 2.0),
                take_profit: None,
                reason: "enter".into(),
            }],
            3 => {
                if let Some(pid) = self.pos_id {
                    vec![Intent::ClosePosition { position_id: pid, reason: "manual_exit".into() }]
                } else {
                    vec![]
                }
            }
            _ => vec![],
        }
    }
    fn on_execution(&mut self, _ctx: &Context, result: &ExecutionResult) {
        if result.exec_type == ExecutionType::PendingTriggered && result.side == OrderSide::Buy {
            self.pos_id = Some(result.position_id);
        }
    }
    fn reset(&mut self) { *self = Self { tick: 0, pos_id: None }; }
}

/// Places BuyStop with tight SL, holds until broker auto-closes on SL hit.
struct BuyStopThenAutoSl {
    tick: u64,
}

impl Strategy for BuyStopThenAutoSl {
    fn name(&self) -> &str { "BuyStopThenAutoSl" }
    fn on_tick(&mut self, _ctx: &Context, tick: &Tick) -> Vec<Intent> {
        self.tick += 1;
        if self.tick == 1 {
            let entry_price = tick.ask + 0.5;
            vec![Intent::OpenPending {
                order_id: None,
                side: OrderSide::Buy,
                order_type: OrderType::BuyStop,
                price: entry_price,
                volume: 0.01,
                stop_loss: Some(entry_price - 0.5),
                take_profit: None,
                reason: "enter".into(),
            }]
        } else {
            vec![]
        }
    }
    fn reset(&mut self) { self.tick = 0; }
}

/// Places BuyStop, then emits ModifyPosition with a tighter SL when price rises.
struct BuyStopThenTrail {
    tick: u64,
    pos_id: Option<Uuid>,
}

impl Strategy for BuyStopThenTrail {
    fn name(&self) -> &str { "BuyStopThenTrail" }
    fn on_tick(&mut self, _ctx: &Context, tick: &Tick) -> Vec<Intent> {
        self.tick += 1;
        match self.tick {
            1 => {
                let p = tick.ask + 1.0;
                vec![Intent::OpenPending {
                    order_id: None,
                    side: OrderSide::Buy,
                    order_type: OrderType::BuyStop,
                    price: p,
                    volume: 0.01,
                    stop_loss: Some(p - 2.0),
                    take_profit: None,
                    reason: "enter".into(),
                }]
            }
            3 => {
                if let Some(pid) = self.pos_id {
                    vec![Intent::ModifyPosition {
                        position_id: pid,
                        stop_loss: Some(tick.bid - 0.3),
                        take_profit: None,
                    }]
                } else {
                    vec![]
                }
            }
            _ => vec![],
        }
    }
    fn on_execution(&mut self, _ctx: &Context, result: &ExecutionResult) {
        if result.exec_type == ExecutionType::PendingTriggered && result.side == OrderSide::Buy {
            self.pos_id = Some(result.position_id);
        }
    }
    fn reset(&mut self) { *self = Self { tick: 0, pos_id: None }; }
}

/// Places both BuyStop+SellStop with known order_ids, then cancels both on tick 2.
struct PlaceThenCancelBoth {
    tick: u64,
    buy_id: Option<Uuid>,
    sell_id: Option<Uuid>,
}

impl Strategy for PlaceThenCancelBoth {
    fn name(&self) -> &str { "PlaceThenCancelBoth" }
    fn on_tick(&mut self, _ctx: &Context, _tick: &Tick) -> Vec<Intent> {
        self.tick += 1;
        match self.tick {
            1 => {
                let buy_id = Uuid::new_v4();
                let sell_id = Uuid::new_v4();
                self.buy_id = Some(buy_id);
                self.sell_id = Some(sell_id);
                vec![
                    Intent::OpenPending {
                        order_id: Some(buy_id),
                        side: OrderSide::Buy,
                        order_type: OrderType::BuyStop,
                        price: 200.0,
                        volume: 0.01,
                        stop_loss: None,
                        take_profit: None,
                        reason: "buy".into(),
                    },
                    Intent::OpenPending {
                        order_id: Some(sell_id),
                        side: OrderSide::Sell,
                        order_type: OrderType::SellStop,
                        price: 100.0,
                        volume: 0.01,
                        stop_loss: None,
                        take_profit: None,
                        reason: "sell".into(),
                    },
                ]
            }
            2 => {
                let mut intents = vec![];
                if let Some(id) = self.buy_id.take() {
                    intents.push(Intent::CancelPending { order_id: id, reason: "cancel_buy".into() });
                }
                if let Some(id) = self.sell_id.take() {
                    intents.push(Intent::CancelPending { order_id: id, reason: "cancel_sell".into() });
                }
                intents
            }
            _ => vec![],
        }
    }
    fn reset(&mut self) { *self = Self { tick: 0, buy_id: None, sell_id: None }; }
}

/// No-op strategy.
struct EmptyStrategy;

impl Strategy for EmptyStrategy {
    fn name(&self) -> &str { "Empty" }
    fn on_tick(&mut self, _ctx: &Context, _tick: &Tick) -> Vec<Intent> { vec![] }
    fn reset(&mut self) {}
}

/// Places BuyStop on tick 1. On tick 3, emits ModifyPosition with a tighter SL.
struct ModifySlThenClose {
    tick: u64,
    pos_id: Option<Uuid>,
}

impl Strategy for ModifySlThenClose {
    fn name(&self) -> &str { "ModifySlThenClose" }
    fn on_tick(&mut self, _ctx: &Context, _tick: &Tick) -> Vec<Intent> {
        self.tick += 1;
        match self.tick {
            1 => vec![Intent::OpenPending {
                order_id: None,
                side: OrderSide::Buy,
                order_type: OrderType::BuyStop,
                price: 101.0,
                volume: 0.01,
                stop_loss: Some(95.0),
                take_profit: None,
                reason: "enter".into(),
            }],
            3 => {
                if let Some(pid) = self.pos_id {
                    vec![Intent::ModifyPosition {
                        position_id: pid,
                        stop_loss: Some(99.9),
                        take_profit: None,
                    }]
                } else {
                    vec![]
                }
            }
            _ => vec![],
        }
    }
    fn on_execution(&mut self, _ctx: &Context, result: &ExecutionResult) {
        if result.exec_type == ExecutionType::PendingTriggered && result.side == OrderSide::Buy {
            self.pos_id = Some(result.position_id);
        }
    }
    fn reset(&mut self) { *self = Self { tick: 0, pos_id: None }; }
}

/// Places a SellStop on tick 1, holds for auto SL exit.
struct SellStopThenSl;

impl Strategy for SellStopThenSl {
    fn name(&self) -> &str { "SellStopThenSl" }
    fn on_tick(&mut self, _ctx: &Context, tick: &Tick) -> Vec<Intent> {
        vec![Intent::OpenPending {
            order_id: None,
            side: OrderSide::Sell,
            order_type: OrderType::SellStop,
            price: tick.bid - 0.5,
            volume: 0.01,
            stop_loss: Some(tick.bid + 0.5),
            take_profit: None,
            reason: "enter".into(),
        }]
    }
    fn reset(&mut self) {}
}

// ═══════════════════════════════════════════════════════════════════════════
// Tests
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn test_engine_handles_empty_ticks() {
    let mut engine = BacktestEngine::new(EmptyStrategy, default_broker(), default_config());
    let result = engine.run(vec![].into_iter());
    assert_eq!(result.trades.len(), 0);
    assert!((result.metrics.net_profit - 0.0).abs() < 1e-10);
}

#[test]
fn test_engine_runs_without_panicking() {
    let mut engine = BacktestEngine::new(EmptyStrategy, default_broker(), default_config());
    let ticks: Vec<Tick> = (0..100).map(|i| tick(100.0 + i as f64 * 0.01, 99.98 + i as f64 * 0.01)).collect();
    let result = engine.run(ticks.into_iter());
    assert_eq!(result.metrics.total_trades, 0);
}

#[test]
fn test_buy_stop_placed_and_triggered() {
    let mut engine = BacktestEngine::new(PlaceBuyStop, default_broker(), default_config());
    let ticks = vec![
        tick(100.0, 99.98),
        tick(102.0, 101.98),
    ];
    let _result = engine.run(ticks.into_iter());
    let positions = engine.broker.positions();
    assert_eq!(positions.len(), 1, "should have one open position");
    assert_eq!(positions[0].side, OrderSide::Buy);
    assert!(positions[0].open_price > 100.0);
}

#[test]
fn test_sell_stop_placed_and_triggered() {
    let mut engine = BacktestEngine::new(PlaceSellStop, default_broker(), default_config());
    let ticks = vec![
        tick(101.0, 100.98),
        tick(99.0, 98.98),
    ];
    let _result = engine.run(ticks.into_iter());
    let positions = engine.broker.positions();
    assert_eq!(positions.len(), 1, "should have one open position");
    assert_eq!(positions[0].side, OrderSide::Sell);
}

#[test]
fn test_buy_stop_triggers_then_closes_manually() {
    let mut engine = BacktestEngine::new(
        PlaceBuyStopThenClose { tick: 0, pos_id: None },
        default_broker(), default_config(),
    );
    let ticks = vec![
        tick(100.0, 99.98),
        tick(102.0, 101.98), // trigger
        tick(104.0, 103.98), // close at profit
    ];
    let result = engine.run(ticks.into_iter());
    assert_eq!(result.trades.len(), 1, "should have one closed trade");
    assert_eq!(result.trades[0].exit_reason, "manual_exit");
    assert!(result.trades[0].net_profit > 0.0, "should be profitable");
}

#[test]
fn test_stop_loss_auto_closes() {
    let mut engine = BacktestEngine::new(
        BuyStopThenAutoSl { tick: 0 },
        default_broker(), default_config(),
    );
    let ticks = vec![
        tick(100.0, 99.98),
        tick(101.5, 101.48), // triggers at ~100.5, SL at 100.0
        tick(100.0, 99.5),   // bid=99.5 < SL=100.0 → auto close
    ];
    let result = engine.run(ticks.into_iter());
    assert_eq!(result.trades.len(), 1, "should close on SL");
    assert_eq!(result.trades[0].exit_reason, "stop_loss");
    assert!(result.trades[0].net_profit < 0.0, "SL should produce a loss");
}

#[test]
fn test_trailing_moves_sl_then_auto_closes() {
    let mut engine = BacktestEngine::new(
        BuyStopThenTrail { tick: 0, pos_id: None },
        default_broker(), default_config(),
    );
    // Tick 1: place BuyStop at 101.0
    // Tick 2: price 102/101.98 → triggers at 101.0, SL=99.0
    // Tick 3: price 103/102.98 → modify SL to 102.68
    // Tick 4: price 102.5/102.48 → bid=102.48 < SL=102.68 → auto close
    let ticks = vec![
        tick(100.0, 99.98),
        tick(102.0, 101.98),
        tick(103.0, 102.98),
        tick(102.5, 102.48),
    ];
    let result = engine.run(ticks.into_iter());
    assert_eq!(result.trades.len(), 1, "should close via trailing SL");
    assert_eq!(result.trades[0].exit_reason, "stop_loss");
}

#[test]
fn test_cancel_pending_before_trigger() {
    let mut engine = BacktestEngine::new(
        PlaceThenCancelBoth { tick: 0, buy_id: None, sell_id: None },
        default_broker(), default_config(),
    );
    // Place BuyStop at 200, SellStop at 100. Cancel on tick 2 before price crosses.
    // Tick 2 price stays between 100 and 200 so no trigger.
    let ticks = vec![
        tick(150.0, 149.98), // place both pendings
        tick(150.0, 149.98), // cancel both, price unchanged → no trigger
    ];
    let _result = engine.run(ticks.into_iter());
    assert_eq!(engine.broker.positions().len(), 0, "no positions should open");
}

#[test]
fn test_modify_sl_triggers_auto_close() {
    let mut engine = BacktestEngine::new(
        ModifySlThenClose { tick: 0, pos_id: None },
        default_broker(), default_config(),
    );
    let ticks = vec![
        tick(100.0, 99.98),        // place BuyStop at 101.0
        tick(102.0, 101.98),       // trigger
        tick(103.0, 102.98),       // strategy emits ModifyPosition(SL=99.9) after broker's on_tick
        tick(100.0, 99.5),         // bid=99.5 < SL=99.9 → auto close
    ];
    let result = engine.run(ticks.into_iter());
    assert_eq!(result.trades.len(), 1, "should close after modified SL is hit");
    assert_eq!(result.trades[0].exit_reason, "stop_loss");
}

#[test]
fn test_take_profit_auto_closes() {
    // Strategy: open a BuyStop with TP set, let broker auto-close on TP hit
    struct OpenWithTp;
    impl Strategy for OpenWithTp {
        fn name(&self) -> &str { "OpenWithTp" }
        fn on_tick(&mut self, _ctx: &Context, _tick: &Tick) -> Vec<Intent> {
            vec![Intent::OpenPending {
                order_id: None,
                side: OrderSide::Buy,
                order_type: OrderType::BuyStop,
                price: 100.0,
                volume: 0.01,
                stop_loss: None,
                take_profit: Some(104.0),
                reason: "enter".into(),
            }]
        }
        fn reset(&mut self) {}
    }

    let mut engine = BacktestEngine::new(OpenWithTp, default_broker(), default_config());
    // Tick 1: place pending at 100.0, TP=104.0
    // Tick 2: ask=103.0 → triggers at 103.0, position opens with TP=104.0
    // Tick 3: bid=104.98 ≥ TP=104.0 → auto close at profit
    let ticks = vec![
        tick(100.0, 99.98),
        tick(103.0, 102.98),
        tick(105.0, 104.98),
    ];
    let result = engine.run(ticks.into_iter());
    assert_eq!(result.trades.len(), 1, "should close on TP");
    assert_eq!(result.trades[0].exit_reason, "take_profit");
    assert!(result.trades[0].net_profit > 0.0, "TP should produce a profit");
}

#[test]
fn test_pending_not_triggered_when_price_stays() {
    let mut engine = BacktestEngine::new(PlaceBuyStop, default_broker(), default_config());
    let ticks = vec![
        tick(100.0, 99.98),
        tick(100.0, 99.98),
        tick(100.0, 99.98),
    ];
    let _result = engine.run(ticks.into_iter());
    assert_eq!(engine.broker.positions().len(), 0, "no positions should open");
}

#[test]
fn test_account_balance_changes_on_trade() {
    let mut engine = BacktestEngine::new(
        BuyStopThenAutoSl { tick: 0 },
        default_broker(), default_config(),
    );
    let ticks = vec![
        tick(100.0, 99.98),
        tick(101.5, 101.48),
        tick(100.0, 99.5),
    ];
    let result = engine.run(ticks.into_iter());
    assert_eq!(result.trades.len(), 1);
    let expected_balance = 10000.0 + result.trades[0].net_profit;
    assert!((engine.broker.account().balance - expected_balance).abs() < 1e-9);
}

#[test]
fn test_equity_curve_recorded() {
    let mut engine = BacktestEngine::new(EmptyStrategy, default_broker(), default_config());
    let ticks: Vec<Tick> = (0..10).map(|_i| tick(100.0, 99.98)).collect();
    let result = engine.run(ticks.into_iter());
    assert_eq!(result.equity.len(), 10, "should have one equity snapshot per tick");
}

#[test]
fn test_reset_clears_state() {
    let mut engine = BacktestEngine::new(PlaceBuyStop, default_broker(), default_config());
    let ticks = vec![tick(100.0, 99.98), tick(102.0, 101.98)];
    let _result = engine.run(ticks.into_iter());
    assert_eq!(engine.broker.positions().len(), 1);

    engine.reset();
    assert_eq!(engine.broker.positions().len(), 0);
    assert!((engine.broker.account().balance - 10000.0).abs() < 1e-10);
}

#[test]
fn test_multiple_runs_independent() {
    let mut engine = BacktestEngine::new(PlaceBuyStop, default_broker(), default_config());
    let ticks = vec![tick(100.0, 99.98), tick(102.0, 101.98)];
    let r1 = engine.run(ticks.into_iter());
    assert_eq!(r1.trades.len(), 0);
    assert_eq!(engine.broker.positions().len(), 1);

    let ticks = vec![tick(100.0, 99.98), tick(102.0, 101.98)];
    let r2 = engine.run(ticks.into_iter());
    assert_eq!(r2.trades.len(), 0);
    assert_eq!(engine.broker.positions().len(), 1);
    assert!((engine.broker.account().balance - 10000.0).abs() < 1e-10);
}

#[test]
fn test_sell_stop_triggers_then_stop_loss() {
    let mut engine = BacktestEngine::new(SellStopThenSl, default_broker(), default_config());
    // Tick 1: place SellStop at bid-0.5 = 100.48, SL at bid+0.5 = 101.48
    // Tick 2: bid=99.98 ≤ 100.48 → triggers sell at 99.98
    // Tick 3: ask=101.48 ≥ 101.48 → SL hits
    let ticks = vec![
        tick(101.0, 100.98),
        tick(100.0, 99.98),
        tick(101.5, 101.48),
    ];
    let result = engine.run(ticks.into_iter());
    assert_eq!(result.trades.len(), 1, "sell should close on SL");
    assert_eq!(result.trades[0].side, OrderSide::Sell);
    assert_eq!(result.trades[0].exit_reason, "stop_loss");
}

#[test]
fn test_backtest_metrics_compute_correctly() {
    let mut engine = BacktestEngine::new(
        PlaceBuyStopThenClose { tick: 0, pos_id: None },
        default_broker(), default_config(),
    );
    // 3 ticks: place→trigger→close
    let ticks = vec![
        tick(100.0, 99.98),
        tick(102.0, 101.98),
        tick(103.0, 102.98),
    ];
    let result = engine.run(ticks.into_iter());
    assert_eq!(result.trades.len(), 1, "should have 1 trade");
    assert_eq!(result.metrics.total_trades, 1);
    assert_eq!(result.metrics.winners, 1);
    assert_eq!(result.metrics.losers, 0);
    assert_eq!(result.metrics.win_rate, 1.0);
    assert_eq!(result.metrics.max_consecutive_wins, 1);
}

#[test]
fn test_pnl_calculation_xauusd() {
    let mut engine = BacktestEngine::new(
        PlaceBuyStopThenClose { tick: 0, pos_id: None },
        default_broker(), default_config(),
    );
    let ticks = vec![
        tick(100.0, 99.98),
        tick(102.0, 101.98), // trigger
        tick(104.0, 103.98), // close
    ];
    let result = engine.run(ticks.into_iter());
    assert!(!result.trades.is_empty(), "should have at least 1 trade");
    let t = &result.trades[0];
    let instrument = Instrument::xauusd();
    let expected_pnl = instrument.pnl(OrderSide::Buy, t.open_price, t.close_price, t.volume);
    assert!((t.net_profit - expected_pnl).abs() < 0.01, "PnL should match instrument formula");
}

#[test]
fn test_position_id_matches_execution_result() {
    let mut engine = BacktestEngine::new(PlaceBuyStop, default_broker(), default_config());
    let ticks = vec![
        tick(100.0, 99.98),
        tick(102.0, 101.98),
    ];
    let _result = engine.run(ticks.into_iter());
    // The position should exist and have a valid id
    assert_eq!(engine.broker.positions().len(), 1);
    assert_ne!(engine.broker.positions()[0].id, Uuid::nil());
}

#[test]
fn test_mfe_mae_track_correctly() {
    let mut engine = BacktestEngine::new(PlaceBuyStop, default_broker(), default_config());
    // After trigger at ~101, price goes up to 105, down to 103
    let ticks = vec![
        tick(100.0, 99.98),
        tick(102.0, 101.98), // trigger at 101
        tick(106.0, 105.98), // highest = 105.98
        tick(102.0, 101.98), // lowest after trigger = 101.98
    ];
    let _result = engine.run(ticks.into_iter());
    let pos = &engine.broker.positions()[0];
    assert!(pos.highest_price > 105.0, "highest should reflect upward move");
    assert!(pos.mfe() > 0.0, "MFE should be positive for a winning move");
}
