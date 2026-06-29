use std::collections::HashMap;

use srape_core::{ExecutionResult, ExecutionType, OrderSide, OrderType, Tick};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct PendingOrder {
    pub id: Uuid,
    pub side: OrderSide,
    pub order_type: OrderType,
    pub price: f64,
    pub volume: f64,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
    pub reason: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub struct MatchingEngine {
    pending_orders: HashMap<Uuid, PendingOrder>,
}

impl MatchingEngine {
    pub fn new() -> Self {
        Self {
            pending_orders: HashMap::new(),
        }
    }

    pub fn place_pending(&mut self, order: PendingOrder) {
        self.pending_orders.insert(order.id, order);
    }

    pub fn cancel_pending(&mut self, id: Uuid) -> bool {
        self.pending_orders.remove(&id).is_some()
    }

    pub fn get_pending(&self, id: Uuid) -> Option<&PendingOrder> {
        self.pending_orders.get(&id)
    }

    pub fn pending_count(&self) -> usize {
        self.pending_orders.len()
    }

    pub fn pending_orders(&self) -> Vec<&PendingOrder> {
        self.pending_orders.values().collect()
    }

    pub fn check_triggers(&mut self, tick: &Tick) -> Vec<ExecutionResult> {
        let mut filled = Vec::new();
        let ids_to_remove: Vec<Uuid> = self
            .pending_orders
            .iter()
            .filter(|(_, po)| match po.order_type {
                OrderType::BuyStop => tick.ask >= po.price,
                OrderType::SellStop => tick.bid <= po.price,
                OrderType::BuyLimit => tick.ask <= po.price,
                OrderType::SellLimit => tick.bid >= po.price,
                _ => false,
            })
            .map(|(id, _)| *id)
            .collect();

        for id in ids_to_remove {
            if let Some(po) = self.pending_orders.remove(&id) {
                let pos_id = Uuid::new_v4();
                let fill_price = match po.order_type {
                    OrderType::BuyStop | OrderType::BuyLimit => tick.ask.max(po.price),
                    OrderType::SellStop | OrderType::SellLimit => tick.bid.min(po.price),
                    _ => po.price,
                };
                filled.push(ExecutionResult {
                    order_id: po.id,
                    position_id: pos_id,
                    exec_type: ExecutionType::PendingTriggered,
                    intent_reason: po.reason,
                    fill_price,
                    fill_volume: po.volume,
                    side: po.side,
                    stop_loss: po.stop_loss,
                    take_profit: po.take_profit,
                    commission: 0.0,
                    spread_paid: tick.spread(),
                });
            }
        }

        filled
    }

    pub fn reset(&mut self) {
        self.pending_orders.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn make_tick(ask: f64, bid: f64) -> Tick {
        Tick::new(Utc::now(), ask, bid)
    }

    #[test]
    fn test_buy_stop_triggers_when_ask_above_price() {
        let mut me = MatchingEngine::new();
        let id = Uuid::new_v4();
        me.place_pending(PendingOrder {
            id,
            side: OrderSide::Buy,
            order_type: OrderType::BuyStop,
            price: 2350.0,
            volume: 0.01,
            stop_loss: None,
            take_profit: None,
            reason: "test".into(),
            created_at: Utc::now(),
        });
        let results = me.check_triggers(&make_tick(2350.5, 2349.5));
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].order_id, id);
    }

    #[test]
    fn test_sell_stop_triggers_when_bid_below_price() {
        let mut me = MatchingEngine::new();
        let id = Uuid::new_v4();
        me.place_pending(PendingOrder {
            id,
            side: OrderSide::Sell,
            order_type: OrderType::SellStop,
            price: 2340.0,
            volume: 0.01,
            stop_loss: None,
            take_profit: None,
            reason: "test".into(),
            created_at: Utc::now(),
        });
        let results = me.check_triggers(&make_tick(2340.5, 2339.5));
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].order_id, id);
    }

    #[test]
    fn test_not_triggered_when_price_not_met() {
        let mut me = MatchingEngine::new();
        me.place_pending(PendingOrder {
            id: Uuid::new_v4(),
            side: OrderSide::Buy,
            order_type: OrderType::BuyStop,
            price: 2350.0,
            volume: 0.01,
            stop_loss: None,
            take_profit: None,
            reason: "test".into(),
            created_at: Utc::now(),
        });
        let results = me.check_triggers(&make_tick(2349.5, 2348.5));
        assert_eq!(results.len(), 0);
    }

    #[test]
    fn test_cancel_pending() {
        let mut me = MatchingEngine::new();
        let id = Uuid::new_v4();
        me.place_pending(PendingOrder {
            id,
            side: OrderSide::Buy,
            order_type: OrderType::BuyStop,
            price: 2350.0,
            volume: 0.01,
            stop_loss: None,
            take_profit: None,
            reason: "test".into(),
            created_at: Utc::now(),
        });
        assert!(me.cancel_pending(id));
        assert_eq!(me.pending_count(), 0);
    }
}
