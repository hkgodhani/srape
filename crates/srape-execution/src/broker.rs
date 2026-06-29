use chrono::{DateTime, Utc};
use srape_core::{AccountState, ExecutionResult, ExecutionType, Intent, Order, Position, Tick, Trade};
use uuid::Uuid;

use crate::execution_model::ExecutionModel;
use crate::matching_engine::{MatchingEngine, PendingOrder};
use crate::risk_manager::RiskManager;

#[derive(Debug, Clone)]
pub struct BrokerExecutionReport {
    pub fill_results: Vec<ExecutionResult>,
    pub auto_closes: Vec<ExecutionResult>,
    pub triggered_pendings: Vec<ExecutionResult>,
    pub rejected_intents: Vec<Intent>,
}

pub trait Broker {
    fn on_tick(&mut self, tick: &Tick) -> BrokerExecutionReport;
    fn place_intents(&mut self, intents: &[Intent]) -> Vec<ExecutionResult>;
    fn modify_position(&mut self, position_id: Uuid, stop_loss: Option<f64>, take_profit: Option<f64>);
    fn close_position(&mut self, position_id: Uuid, price: f64, reason: &str) -> Option<ExecutionResult>;
    fn positions(&self) -> &[Position];
    fn positions_mut(&mut self) -> &mut Vec<Position>;
    fn account(&self) -> &AccountState;
    fn account_mut(&mut self) -> &mut AccountState;
    fn pending_orders(&self) -> Vec<&Order>;
    fn collect_trades(&mut self) -> Vec<Trade> {
        Vec::new()
    }
    fn reset(&mut self);
}

pub struct BacktestBroker {
    pub matching_engine: MatchingEngine,
    pub risk_manager: Box<dyn RiskManager>,
    pub execution_model: Box<dyn ExecutionModel>,
    pub positions: Vec<Position>,
    pub trades: Vec<srape_core::Trade>,
    pub account: AccountState,
    pub instrument: srape_core::Instrument,
    current_time: DateTime<Utc>,
}

impl BacktestBroker {
    pub fn new(
        initial_balance: f64,
        instrument: srape_core::Instrument,
        risk_manager: Box<dyn RiskManager>,
        execution_model: Box<dyn ExecutionModel>,
    ) -> Self {
        Self {
            matching_engine: MatchingEngine::new(),
            risk_manager,
            execution_model,
            positions: Vec::new(),
            trades: Vec::new(),
            account: AccountState::new(initial_balance),
            instrument,
            current_time: DateTime::<Utc>::MIN_UTC,
        }
    }

    fn close_position_at(&mut self, idx: usize, exit_price: f64, exec_type: ExecutionType, reason: String) -> ExecutionResult {
        let pos = self.positions.remove(idx);
        let pnl = self.instrument.pnl(pos.side, pos.open_price, exit_price, pos.volume);
        let side = pos.side;
        let id = pos.id;
        let volume = pos.volume;
        let sl = pos.stop_loss;
        let tp = pos.take_profit;
        let trade = pos.into_trade(exit_price, reason.clone(), self.current_time, &self.instrument);
        self.trades.push(trade);
        self.account.record_trade_result(pnl);
        ExecutionResult {
            order_id: id,
            position_id: id,
            exec_type,
            intent_reason: reason,
            fill_price: exit_price,
            fill_volume: volume,
            side,
            stop_loss: sl,
            take_profit: tp,
            commission: 0.0,
            spread_paid: 0.0,
        }
    }
}

impl Broker for BacktestBroker {
    fn on_tick(&mut self, tick: &Tick) -> BrokerExecutionReport {
        self.current_time = tick.time;
        let mut report = BrokerExecutionReport {
            fill_results: Vec::new(),
            auto_closes: Vec::new(),
            triggered_pendings: Vec::new(),
            rejected_intents: Vec::new(),
        };

        for pos in &mut self.positions {
            pos.update_price(if pos.side == srape_core::OrderSide::Buy { tick.bid } else { tick.ask });
        }

        let mut unrealized = 0.0;
        for pos in &self.positions {
            unrealized += pos.unrealized_pnl();
        }
        self.account.update_equity(unrealized);

        for i in (0..self.positions.len()).rev() {
            if self.positions[i].should_stop_loss() {
                let exit_price = if self.positions[i].side == srape_core::OrderSide::Buy { tick.bid } else { tick.ask };
                let result = self.close_position_at(i, exit_price, ExecutionType::StopLoss, "stop_loss".into());
                report.auto_closes.push(result);
            } else if self.positions[i].should_take_profit() {
                let exit_price = if self.positions[i].side == srape_core::OrderSide::Buy { tick.bid } else { tick.ask };
                let result = self.close_position_at(i, exit_price, ExecutionType::TakeProfit, "take_profit".into());
                report.auto_closes.push(result);
            }
        }

        let triggered = self.matching_engine.check_triggers(tick);
        for t in &triggered {
            let mut pos = srape_core::Position::new(t.side, t.fill_price, t.fill_volume, self.current_time);
            pos.id = t.position_id;
            pos.stop_loss = t.stop_loss;
            pos.take_profit = t.take_profit;
            self.positions.push(pos);
        }
        report.triggered_pendings = triggered;

        report
    }

    fn place_intents(&mut self, intents: &[Intent]) -> Vec<ExecutionResult> {
        let mut results = Vec::new();
        for intent in intents {
            match intent {
                Intent::OpenPending { order_id, side, order_type, price, volume, stop_loss, take_profit, reason } => {
                    let po = PendingOrder {
                        id: order_id.unwrap_or_else(uuid::Uuid::new_v4),
                        side: *side,
                        order_type: *order_type,
                        price: *price,
                        volume: *volume,
                        stop_loss: *stop_loss,
                        take_profit: *take_profit,
                        reason: reason.clone(),
                        created_at: chrono::Utc::now(),
                    };
                    self.matching_engine.place_pending(po);
                }
                Intent::ClosePosition { position_id, reason } => {
                    if let Some(idx) = self.positions.iter().position(|p| p.id == *position_id) {
                        let result = self.close_position_at(idx, self.positions[idx].current_price, ExecutionType::ManualClose, reason.clone());
                        results.push(result);
                    }
                }
                Intent::ModifyPosition { position_id, stop_loss, take_profit } => {
                    if let Some(pos) = self.positions.iter_mut().find(|p| p.id == *position_id) {
                        if let Some(sl) = stop_loss {
                            pos.stop_loss = Some(*sl);
                        }
                        if let Some(tp) = take_profit {
                            pos.take_profit = Some(*tp);
                        }
                    }
                }
                Intent::CancelPending { order_id, .. } => {
                    self.matching_engine.cancel_pending(*order_id);
                }
                Intent::OpenMarket { .. } => {}
                Intent::None => {}
            }
        }
        results
    }

    fn modify_position(&mut self, position_id: Uuid, stop_loss: Option<f64>, take_profit: Option<f64>) {
        if let Some(pos) = self.positions.iter_mut().find(|p| p.id == position_id) {
            if let Some(sl) = stop_loss {
                pos.stop_loss = Some(sl);
            }
            if let Some(tp) = take_profit {
                pos.take_profit = Some(tp);
            }
        }
    }

    fn close_position(&mut self, position_id: Uuid, price: f64, reason: &str) -> Option<ExecutionResult> {
        if let Some(idx) = self.positions.iter().position(|p| p.id == position_id) {
            Some(self.close_position_at(idx, price, ExecutionType::ManualClose, reason.to_string()))
        } else {
            None
        }
    }

    fn positions(&self) -> &[Position] {
        &self.positions
    }

    fn positions_mut(&mut self) -> &mut Vec<Position> {
        &mut self.positions
    }

    fn account(&self) -> &AccountState {
        &self.account
    }

    fn account_mut(&mut self) -> &mut AccountState {
        &mut self.account
    }

    fn pending_orders(&self) -> Vec<&Order> {
        Vec::new()
    }

    fn collect_trades(&mut self) -> Vec<Trade> {
        std::mem::take(&mut self.trades)
    }

    fn reset(&mut self) {
        self.matching_engine.reset();
        self.positions.clear();
        self.trades.clear();
        self.account = AccountState::new(self.account.initial_balance);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution_model::IdealExecution;
    use crate::risk_manager::NoRiskManager;
    use srape_core::{Instrument, OrderType, Tick};

    fn make_tick(ask: f64, bid: f64) -> Tick {
        Tick::new(chrono::Utc::now(), ask, bid)
    }

    #[test]
    fn test_place_pending_buy_stop_triggers() {
        let instrument = Instrument::xauusd();
        let mut broker = BacktestBroker::new(10000.0, instrument, Box::new(NoRiskManager), Box::new(IdealExecution));

        let intents = vec![Intent::OpenPending {
            order_id: None,
            side: srape_core::OrderSide::Buy,
            order_type: OrderType::BuyStop,
            price: 2350.0,
            volume: 0.01,
            stop_loss: Some(2349.0),
            take_profit: None,
            reason: "test".into(),
        }];
        broker.place_intents(&intents);

        let report = broker.on_tick(&make_tick(2350.5, 2349.5));
        assert_eq!(report.triggered_pendings.len(), 1);
        assert_eq!(broker.positions().len(), 1);
    }

    #[test]
    fn test_open_position_then_stop_loss() {
        let instrument = Instrument::xauusd();
        let mut broker = BacktestBroker::new(10000.0, instrument, Box::new(NoRiskManager), Box::new(IdealExecution));

        broker.positions.push(srape_core::Position {
            id: uuid::Uuid::new_v4(),
            side: srape_core::OrderSide::Buy,
            open_time: chrono::Utc::now(),
            open_price: 2350.0,
            current_price: 2350.0,
            volume: 0.01,
            stop_loss: Some(2348.0),
            take_profit: None,
            trailing_stop_distance: None,
            highest_price: 2350.0,
            lowest_price: 2350.0,
            commission: 0.0,
            swap: 0.0,
        });

        let report = broker.on_tick(&make_tick(2347.5, 2346.5));
        assert_eq!(report.auto_closes.len(), 1);
        assert!(broker.positions().is_empty());
        assert!(broker.account.balance < 10000.0);
    }
}
