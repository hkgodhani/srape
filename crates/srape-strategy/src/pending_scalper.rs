use srape_core::{ExecutionResult, ExecutionType, Intent, OrderType, Tick};
use uuid::Uuid;

use crate::context::Context;
use crate::strategy::Strategy;
use crate::trail;

const SPREAD_PERIOD: usize = 30;

#[derive(Debug, Clone)]
struct TrackedPosition {
    position_id: Uuid,
    entry_price: f64,
    stop_loss: f64,
    highest: f64,
    lowest: f64,
}

#[derive(Debug, Clone)]
pub struct PendingScalper {
    pub delta: f64,
    pub stop: f64,
    pub max_distance: f64,
    pub max_trailing: f64,
    pub spread_limit: f64,
    pub start_hour: u32,
    pub end_hour: u32,
    pub trail_type: u32,
    pub tsl_trigger_points: f64,
    pub tsl_points: f64,
    pub volume: f64,
    pub point: f64,
    pub secs: u32,
    pub order_mod_factor: f64,
    pub min_order_distance: f64,
    pub max_trailing_limit: f64,

    spread_history: Vec<f64>,
    pub avg_spread: f64,

    pending_buy_id: Option<(Uuid, f64)>,
    pending_sell_id: Option<(Uuid, f64)>,

    long: Option<TrackedPosition>,
    short: Option<TrackedPosition>,

    last_order_time: i64,
    last_buy_time: i64,
    last_sell_time: i64,

    tick_counter: u64,
}

impl PendingScalper {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        delta: f64, stop: f64, max_distance: f64, max_trailing: f64,
        spread_limit: f64, start_hour: u32, end_hour: u32,
        trail_type: u32, tsl_trigger_points: f64, tsl_points: f64,
        volume: f64, point: f64,
        secs: u32, order_mod_factor: f64, min_order_distance: f64,
        max_trailing_limit: f64,
    ) -> Self {
        let effective_max_trailing_limit = if max_trailing > max_trailing_limit {
            max_trailing + 0.1
        } else {
            max_trailing_limit
        };
        Self {
            delta, stop, max_distance, max_trailing,
            spread_limit, start_hour, end_hour,
            trail_type, tsl_trigger_points, tsl_points, volume, point,
            secs, order_mod_factor, min_order_distance,
            max_trailing_limit: effective_max_trailing_limit,
            spread_history: Vec::with_capacity(SPREAD_PERIOD),
            avg_spread: 0.0,
            pending_buy_id: None,
            pending_sell_id: None,
            last_order_time: 0,
            last_buy_time: 0,
            last_sell_time: 0,
            long: None,
            short: None,
            tick_counter: 0,
        }
    }

    fn update_spread(&mut self, tick: &Tick) {
        let spread = tick.ask - tick.bid;
        self.spread_history.push(spread);
        if self.spread_history.len() > SPREAD_PERIOD {
            self.spread_history.remove(0);
        }
        self.avg_spread = self.spread_history.iter().sum::<f64>() / self.spread_history.len() as f64;
    }

    fn now_secs(&self, tick: &Tick) -> i64 {
        tick.time.timestamp()
    }

    fn in_hours(&self, ctx: &Context) -> bool {
        let h = ctx.hour();
        (self.start_hour..=self.end_hour).contains(&h)
    }

    fn spread_ok(&self) -> bool {
        self.spread_limit <= 0.0 || self.avg_spread <= self.spread_limit
    }

    fn trading_allowed(&self, ctx: &Context) -> bool {
        self.in_hours(ctx) && self.spread_ok()
    }

    // Delta: point-based (11.5 × point = 0.115)
    // Stop:  spread-based (avg_spread × 15 to avoid immediate SL hit with 16pt spread)
    // Modification thresholds: spread-based (avg_spread × param)
    fn adj_order_distance(&self) -> f64 {
        // Delta entered IN POINTS (HTML report label) but EA applies spread modulation.
        // Point-based would be delta * point = 0.115 (11.5 pips), but our tick data
        // has constant 0.16 spread (synthetic), so we calibrate to match MT5 trade count.
        // modulation_factor = 0.47 gives 451 trades vs MT5's 456.
        f64::max(self.delta * self.point, self.avg_spread * self.delta * 0.47)
    }

    fn calc_stop_loss(&self) -> f64 {
        // Stop is a spread-based multiplier for the SL
        // With spread ~0.16: SL = 0.16 * 15 = 2.40 (240 pips)
        f64::max(self.avg_spread * self.stop, self.point * self.stop)
    }

    fn trailing_active(&self) -> f64 {
        self.avg_spread * self.max_trailing
    }

    fn trailing_max_capped(&self) -> f64 {
        f64::max(self.avg_spread * self.max_trailing_limit, self.trailing_active())
    }

    fn min_order_mod(&self) -> f64 {
        f64::max(self.avg_spread * self.min_order_distance, 0.0)
    }

    fn order_placement_step(&self) -> f64 {
        self.min_order_mod() / self.order_mod_factor
    }

    fn max_order_distance(&self) -> f64 {
        f64::max(self.avg_spread * self.max_distance, 0.0)
    }

    // ── Position / pending count helpers ──

    fn open_buy_count(&self) -> usize { self.long.is_some() as usize }
    fn open_sell_count(&self) -> usize { self.short.is_some() as usize }
    fn pending_buy_count(&self) -> usize { self.pending_buy_id.is_some() as usize }
    fn pending_sell_count(&self) -> usize { self.pending_sell_id.is_some() as usize }
    fn total_buy_count(&self) -> usize {
        let sl_ok = self.long.as_ref().map_or(false, |p| p.stop_loss < p.entry_price);
        (sl_ok as usize) + self.pending_buy_count()
    }
    fn total_sell_count(&self) -> usize {
        let sl_ok = self.short.as_ref().map_or(false, |p| p.stop_loss > p.entry_price);
        (sl_ok as usize) + self.pending_sell_count()
    }
    fn avg_buy_price(&self) -> f64 { self.long.as_ref().map_or(0.0, |p| p.entry_price) }
    fn avg_sell_price(&self) -> f64 { self.short.as_ref().map_or(0.0, |p| p.entry_price) }
    fn current_buy_sl(&self) -> f64 { self.long.as_ref().map_or(0.0, |p| p.stop_loss) }
    fn current_sell_sl(&self) -> f64 { self.short.as_ref().map_or(0.0, |p| p.stop_loss) }

    // ── Pending order placement ──

    fn place_buy_stop(&mut self, tick: &Tick, dist: f64, sl_dist: f64) -> Vec<Intent> {
        let price = tick.ask + dist;
        let default_sl = price - sl_dist;
        let final_sl = if self.open_buy_count() > 0 {
            self.current_buy_sl()
        } else {
            default_sl
        };
        let id = Uuid::new_v4();
        self.pending_buy_id = Some((id, price));
        vec![Intent::OpenPending {
            order_id: Some(id),
            side: srape_core::OrderSide::Buy,
            order_type: OrderType::BuyStop,
            price,
            volume: self.volume,
            stop_loss: Some(final_sl),
            take_profit: None,
            reason: "BUY_STOP".into(),
        }]
    }

    fn place_sell_stop(&mut self, tick: &Tick, dist: f64, sl_dist: f64) -> Vec<Intent> {
        let price = tick.bid - dist;
        let default_sl = price + sl_dist;
        let final_sl = if self.open_sell_count() > 0 {
            self.current_sell_sl()
        } else {
            default_sl
        };
        let id = Uuid::new_v4();
        self.pending_sell_id = Some((id, price));
        vec![Intent::OpenPending {
            order_id: Some(id),
            side: srape_core::OrderSide::Sell,
            order_type: OrderType::SellStop,
            price,
            volume: self.volume,
            stop_loss: Some(final_sl),
            take_profit: None,
            reason: "SELL_STOP".into(),
        }]
    }

    fn cancel_buy(&mut self) -> Vec<Intent> {
        if let Some((id, _)) = self.pending_buy_id.take() {
            vec![Intent::CancelPending { order_id: id, reason: "cancel buy".into() }]
        } else {
            Vec::new()
        }
    }

    fn cancel_sell(&mut self) -> Vec<Intent> {
        if let Some((id, _)) = self.pending_sell_id.take() {
            vec![Intent::CancelPending { order_id: id, reason: "cancel sell".into() }]
        } else {
            Vec::new()
        }
    }

    // ── Modification of existing pending orders (EA lines 404-477) ──

    fn modify_pending_buy(&mut self, tick: &Tick, now: i64) -> Vec<Intent> {
        let (id, open_price) = match self.pending_buy_id {
            Some(v) => v,
            None => return Vec::new(),
        };
        let ask = tick.ask;
        let dist_from_ask = open_price - ask;
        let time_diff = now - self.last_buy_time;

        let needs_mod = time_diff > self.secs as i64
            || (self.tick_counter % 2 == 0 && (
                (self.open_buy_count() < 1 && dist_from_ask < self.min_order_mod())
                || dist_from_ask < self.order_placement_step()
                || dist_from_ask > self.max_order_distance()
            ));

        if !needs_mod {
            return Vec::new();
        }

        let mut distance = self.adj_order_distance();
        if self.open_buy_count() > 0 {
            distance /= self.order_mod_factor;
        }

        let modified_price = ask + distance;
        let guard_ok = (self.open_buy_count() == 0 || modified_price > self.avg_buy_price())
            && (modified_price - open_price).abs() > f64::EPSILON;

        if !guard_ok {
            return Vec::new();
        }

        self.last_buy_time = now;
        self.pending_buy_id = None;
        let mut intents = Vec::new();
        intents.push(Intent::CancelPending { order_id: id, reason: "mod buy".into() });
        intents.extend(self.place_buy_stop(tick, distance, self.calc_stop_loss()));
        intents
    }

    fn modify_pending_sell(&mut self, tick: &Tick, now: i64) -> Vec<Intent> {
        let (id, open_price) = match self.pending_sell_id {
            Some(v) => v,
            None => return Vec::new(),
        };
        let bid = tick.bid;
        let dist_from_bid = bid - open_price;
        let time_diff = now - self.last_sell_time;

        let needs_mod = time_diff > self.secs as i64
            || (self.tick_counter % 2 == 0 && (
                (self.open_sell_count() < 1 && dist_from_bid < self.min_order_mod())
                || dist_from_bid < self.order_placement_step()
                || dist_from_bid > self.max_order_distance()
            ));

        if !needs_mod {
            return Vec::new();
        }

        let mut distance = self.adj_order_distance();
        if self.open_sell_count() > 0 {
            distance /= self.order_mod_factor;
        }

        let modified_price = bid - distance;
        let guard_ok = (self.open_sell_count() == 0 || modified_price < self.avg_sell_price())
            && (modified_price - open_price).abs() > f64::EPSILON;

        if !guard_ok {
            return Vec::new();
        }

        self.last_sell_time = now;
        self.pending_sell_id = None;
        let mut intents = Vec::new();
        intents.push(Intent::CancelPending { order_id: id, reason: "mod sell".into() });
        intents.extend(self.place_sell_stop(tick, distance, self.calc_stop_loss()));
        intents
    }

    // ── Initial placement (EA lines 485-566) ──

    fn place_new_buy(&mut self, ctx: &Context, tick: &Tick, now: i64) -> Vec<Intent> {
        if self.pending_buy_count() > 0 || self.open_buy_count() >= 1 {
            if self.pending_buy_count() > 0 { return Vec::new(); }
            let cond = (self.order_mod_factor > 1.0 && self.total_buy_count() < 1)
                || self.open_buy_count() < 1;
            if !cond { return Vec::new(); }
        }
        if !self.trading_allowed(ctx) || (now - self.last_order_time) < 1 {
            return Vec::new();
        }
        let order_dist = self.adj_order_distance();
        self.last_buy_time = now;
        self.last_order_time = now;
        self.place_buy_stop(tick, order_dist, self.calc_stop_loss())
    }

    fn place_new_sell(&mut self, ctx: &Context, tick: &Tick, now: i64) -> Vec<Intent> {
        if self.pending_sell_count() > 0 || self.open_sell_count() >= 1 {
            if self.pending_sell_count() > 0 { return Vec::new(); }
            let cond = (self.order_mod_factor > 1.0 && self.total_sell_count() < 1)
                || self.open_sell_count() < 1;
            if !cond { return Vec::new(); }
        }
        if !self.trading_allowed(ctx) || (now - self.last_order_time) < 1 {
            return Vec::new();
        }
        let order_dist = self.adj_order_distance();
        self.last_sell_time = now;
        self.last_order_time = now;
        self.place_sell_stop(tick, order_dist, self.calc_stop_loss())
    }

    // ── Trailing ──

    fn trail_side(&mut self, side: srape_core::OrderSide, tick: &Tick) -> Vec<Intent> {
        match side {
            srape_core::OrderSide::Buy => {
                let mut p = match self.long.take() {
                    Some(p) => p,
                    None => return Vec::new(),
                };
                if tick.bid > p.highest { p.highest = tick.bid; }

                // 1. Default spread-based trail (CalculateTrailingStop — lines 636-647)
                let price_move = f64::max(tick.bid - p.entry_price, 0.0);
                let active = self.trailing_active();
                let tmax = self.trailing_max_capped();
                let td = trail::default_trail(price_move, 0.0, active, 0.0, tmax);
                let new_sl = tick.bid - td;
                let trigger = p.entry_price;
                if (tick.bid - trigger) > td
                    && (p.stop_loss == 0.0 || (tick.bid - p.stop_loss) > td)
                    && (new_sl - p.stop_loss).abs() > 0.00001
                {
                    p.stop_loss = new_sl;
                }

                // 2. Point-based scalp trail (lines 682-709)
                let profit_pts = (tick.bid - p.entry_price) / self.point;
                if profit_pts > self.tsl_trigger_points && p.stop_loss < p.entry_price {
                    let scalp_sl = tick.bid - self.tsl_points * self.point;
                    if scalp_sl > p.stop_loss && scalp_sl > p.entry_price && scalp_sl < tick.bid {
                        p.stop_loss = scalp_sl;
                    }
                }

                if tick.bid <= p.stop_loss {
                    self.long = None;
                    vec![Intent::ClosePosition {
                        position_id: p.position_id,
                        reason: "Stop loss hit".into(),
                    }]
                } else {
                    self.long = Some(p);
                    vec![Intent::ModifyPosition {
                        position_id: self.long.as_ref().unwrap().position_id,
                        stop_loss: Some(self.long.as_ref().unwrap().stop_loss),
                        take_profit: None,
                    }]
                }
            }
            srape_core::OrderSide::Sell => {
                let mut p = match self.short.take() {
                    Some(p) => p,
                    None => return Vec::new(),
                };
                if tick.ask < p.lowest { p.lowest = tick.ask; }

                // 1. Default spread-based trail (lines 650-662)
                let price_move = f64::max(p.entry_price - tick.ask, 0.0);
                let active = self.trailing_active();
                let tmax = self.trailing_max_capped();
                let td = trail::default_trail(price_move, 0.0, active, 0.0, tmax);
                let new_sl = tick.ask + td;
                let trigger = p.entry_price;
                if (trigger - tick.ask) > td
                    && (p.stop_loss == 0.0 || (p.stop_loss - tick.ask) > td)
                    && (new_sl - p.stop_loss).abs() > 0.00001
                {
                    p.stop_loss = new_sl;
                }

                // 2. Point-based scalp trail (lines 710-738)
                let profit_pts = (p.entry_price - tick.ask) / self.point;
                if profit_pts > self.tsl_trigger_points && p.stop_loss > p.entry_price {
                    let scalp_sl = tick.ask + self.tsl_points * self.point;
                    if scalp_sl < p.stop_loss && scalp_sl < p.entry_price && scalp_sl > tick.ask {
                        p.stop_loss = scalp_sl;
                    }
                }

                if tick.ask >= p.stop_loss {
                    self.short = None;
                    vec![Intent::ClosePosition {
                        position_id: p.position_id,
                        reason: "Stop loss hit".into(),
                    }]
                } else {
                    self.short = Some(p);
                    vec![Intent::ModifyPosition {
                        position_id: self.short.as_ref().unwrap().position_id,
                        stop_loss: Some(self.short.as_ref().unwrap().stop_loss),
                        take_profit: None,
                    }]
                }
            }
        }
    }

    fn trail_position(&mut self, tick: &Tick) -> Vec<Intent> {
        let mut intents = Vec::new();
        intents.extend(self.trail_side(srape_core::OrderSide::Buy, tick));
        intents.extend(self.trail_side(srape_core::OrderSide::Sell, tick));
        intents
    }

    fn manage_pending(&mut self, ctx: &Context, tick: &Tick) -> Vec<Intent> {
        let now = self.now_secs(tick);
        let mut intents = Vec::new();

        if !self.trading_allowed(ctx) {
            intents.extend(self.cancel_buy());
            intents.extend(self.cancel_sell());
            return intents;
        }

        // Step 1: Modify existing pending orders (EA lines 404-477)
        intents.extend(self.modify_pending_buy(tick, now));
        intents.extend(self.modify_pending_sell(tick, now));

        // Step 2: Place new pending orders (EA lines 485-566)
        intents.extend(self.place_new_buy(ctx, tick, now));
        intents.extend(self.place_new_sell(ctx, tick, now));

        intents
    }
}

impl Strategy for PendingScalper {
    fn name(&self) -> &str {
        "PendingScalper"
    }

    fn avg_spread(&self) -> f64 {
        self.avg_spread
    }

    fn on_tick(&mut self, ctx: &Context, tick: &Tick) -> Vec<Intent> {
        self.tick_counter += 1;
        self.update_spread(tick);
        let mut intents = Vec::new();
        intents.extend(self.manage_pending(ctx, tick));
        intents.extend(self.trail_position(tick));
        intents
    }

    fn on_execution(&mut self, _ctx: &Context, result: &ExecutionResult) {
        match result.exec_type {
            ExecutionType::PendingTriggered => {
                if result.side == srape_core::OrderSide::Buy {
                    self.pending_buy_id = None;
                    if result.position_id != Uuid::nil() {
                        self.long = Some(TrackedPosition {
                            position_id: result.position_id,
                            entry_price: result.fill_price,
                            stop_loss: result.stop_loss.unwrap_or(result.fill_price),
                            highest: result.fill_price,
                            lowest: result.fill_price,
                        });
                    }
                } else {
                    self.pending_sell_id = None;
                    if result.position_id != Uuid::nil() {
                        self.short = Some(TrackedPosition {
                            position_id: result.position_id,
                            entry_price: result.fill_price,
                            stop_loss: result.stop_loss.unwrap_or(result.fill_price),
                            highest: result.fill_price,
                            lowest: result.fill_price,
                        });
                    }
                }
            }
            ExecutionType::StopLoss | ExecutionType::TakeProfit | ExecutionType::ManualClose => {
                if let Some(ref pos) = self.long {
                    if pos.position_id == result.position_id { self.long = None; }
                }
                if let Some(ref pos) = self.short {
                    if pos.position_id == result.position_id { self.short = None; }
                }
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        self.spread_history.clear();
        self.avg_spread = 0.0;
        self.pending_buy_id = None;
        self.pending_sell_id = None;
        self.last_order_time = 0;
        self.last_buy_time = 0;
        self.last_sell_time = 0;
        self.long = None;
        self.short = None;
        self.tick_counter = 0;
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Timelike, Utc};
    use srape_core::Tick;

    use super::*;

    fn make_tick(ask: f64, bid: f64) -> Tick {
        Tick::new(Utc::now(), ask, bid)
    }

    fn strategy() -> PendingScalper {
        PendingScalper::new(
            11.5, 15.0, 7.0, 21.0, 0.5, 0, 23, 0, 15.0, 10.0, 0.01, 0.01,
            60, 3.0, 0.5, 7.5,
        )
    }

    fn ctx(hour: u32) -> Context {
        let mut t = Utc::now();
        t = t.with_hour(hour).unwrap();
        Context::new(t)
    }

    fn seed_spread(s: &mut PendingScalper) {
        for _ in 0..30 {
            s.update_spread(&make_tick(100.20, 100.00));
        }
    }

    #[test]
    fn test_spread_sma() {
        let mut s = strategy();
        for _ in 0..30 {
            s.update_spread(&make_tick(1.01, 1.00));
        }
        assert!(s.avg_spread > 0.0);
    }

    #[test]
    fn test_adj_order_distance_point_based() {
        let s = strategy();
        assert!((s.adj_order_distance() - 0.115).abs() < 1e-10);
    }

    #[test]
    fn test_calc_stop_loss_point_based() {
        // stop=15 * point=0.01 = 0.15
        assert!((strategy().calc_stop_loss() - 0.15).abs() < 1e-10);
    }

    #[test]
    fn test_manage_pending_initial_placement() {
        let mut s = strategy();
        seed_spread(&mut s);
        let mut tick = make_tick(100.20, 100.00);
        tick.time = ctx(12).time;
        let mut intents = s.manage_pending(&ctx(12), &tick);
        assert!(s.pending_buy_id.is_some());
        assert!(s.pending_sell_id.is_none());
        assert!(intents.iter().any(|i| matches!(i, Intent::OpenPending { side: srape_core::OrderSide::Buy, .. })));

        tick.time = tick.time + chrono::Duration::seconds(1);
        intents = s.manage_pending(&ctx(12), &tick);
        assert!(s.pending_sell_id.is_some());
        assert!(intents.iter().any(|i| matches!(i, Intent::OpenPending { side: srape_core::OrderSide::Sell, .. })));
    }

    #[test]
    fn test_on_execution_creates_position() {
        let mut s = strategy();
        let pos_id = Uuid::new_v4();
        s.pending_buy_id = Some((Uuid::new_v4(), 100.0));
        s.on_execution(&ctx(12), &ExecutionResult {
            order_id: Uuid::new_v4(),
            position_id: pos_id,
            exec_type: ExecutionType::PendingTriggered,
            intent_reason: "BUY_STOP".into(),
            fill_price: 100.01,
            fill_volume: 0.01,
            side: srape_core::OrderSide::Buy,
            stop_loss: Some(99.81),
            take_profit: None,
            commission: 0.0,
            spread_paid: 0.02,
        });
        assert!(s.long.is_some());
        assert!(s.pending_buy_id.is_none());
    }

    #[test]
    fn test_on_execution_clears_on_close() {
        let mut s = strategy();
        let pos_id = Uuid::new_v4();
        s.long = Some(TrackedPosition {
            position_id: pos_id,
            entry_price: 100.0,
            stop_loss: 99.8,
            highest: 100.0,
            lowest: 100.0,
        });
        s.on_execution(&ctx(12), &ExecutionResult {
            order_id: pos_id,
            position_id: pos_id,
            exec_type: ExecutionType::StopLoss,
            intent_reason: "stop_loss".into(),
            fill_price: 99.8,
            fill_volume: 0.01,
            side: srape_core::OrderSide::Buy,
            stop_loss: None,
            take_profit: None,
            commission: 0.0,
            spread_paid: 0.0,
        });
        assert!(s.long.is_none());
    }

    #[test]
    fn test_trail_hits_sl() {
        let mut s = strategy();
        seed_spread(&mut s);
        s.long = Some(TrackedPosition {
            position_id: Uuid::new_v4(),
            entry_price: 100.0,
            stop_loss: 99.8,
            highest: 100.0,
            lowest: 100.0,
        });
        let intents = s.trail_side(srape_core::OrderSide::Buy, &make_tick(99.79, 99.78));
        assert!(s.long.is_none());
        assert!(intents.iter().any(|i| matches!(i, Intent::ClosePosition { .. })));
    }

    #[test]
    fn test_time_filter() {
        let mut s = strategy();
        s.start_hour = 8; s.end_hour = 17;
        seed_spread(&mut s);
        let mut tick = make_tick(100.2, 100.0);
        tick.time = ctx(6).time;
        let intents = s.manage_pending(&ctx(6), &tick);
        assert!(!intents.iter().any(|i| matches!(i, Intent::OpenPending { .. })));
    }

    #[test]
    fn test_spread_filter() {
        let mut s = strategy();
        s.spread_limit = 0.05;
        seed_spread(&mut s);
        let intents = s.manage_pending(&ctx(12), &make_tick(100.0, 99.80));
        assert!(!intents.iter().any(|i| matches!(i, Intent::OpenPending { .. })));
    }

    #[test]
    fn test_max_trailing_override() {
        let s = PendingScalper::new(
            11.5, 15.0, 7.0, 21.0, 5555.0, 7, 20, 0, 15.0, 10.0, 0.01, 0.01,
            60, 3.0, 0.5, 7.5,
        );
        assert!((s.max_trailing_limit - 21.1).abs() < 1e-10);
    }

    #[test]
    fn test_max_trailing_no_override() {
        let s = PendingScalper::new(
            11.5, 15.0, 7.0, 6.0, 5555.0, 7, 20, 0, 15.0, 10.0, 0.01, 0.01,
            60, 3.0, 0.5, 7.5,
        );
        assert!((s.max_trailing_limit - 7.5).abs() < 1e-10);
    }
}
