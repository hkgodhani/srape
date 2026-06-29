/// Default trailing: dynamic ratio-based distance (EA's CalculateTrailingStop)
pub fn default_trail(price_move: f64, min_dist: f64, active_dist: f64,
                     base_dist: f64, max_dist: f64) -> f64 {
    if max_dist == 0.0 {
        return f64::max(active_dist, min_dist);
    }
    let ratio = price_move / max_dist;
    let dynamic_dist = (active_dist - base_dist) * ratio + base_dist;
    f64::max(f64::min(dynamic_dist, active_dist), min_dist)
}

/// Scalp trailing buy: returns new SL if trigger threshold exceeded
pub fn scalp_trail_buy(bid: f64, entry_price: f64, trigger_points: f64,
                       trail_points: f64, point: f64) -> Option<f64> {
    let profit_points = (bid - entry_price) / point;
    if profit_points > trigger_points {
        Some(bid - trail_points * point)
    } else {
        None
    }
}

/// Scalp trailing sell: returns new SL if trigger threshold exceeded
pub fn scalp_trail_sell(ask: f64, entry_price: f64, trigger_points: f64,
                        trail_points: f64, point: f64) -> Option<f64> {
    let profit_points = (entry_price - ask) / point;
    if profit_points > trigger_points {
        Some(ask + trail_points * point)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_trail_no_max() {
        let d = default_trail(10.0, 1.0, 5.0, 0.0, 0.0);
        assert!((d - 5.0).abs() < 1e-10);
    }

    #[test]
    fn test_default_trail_ratio() {
        // price_move = 5, max_dist = 10 (50% of max)
        // active_dist = 4, base_dist = 1
        // dynamic = (4-1)*0.5 + 1 = 2.5
        let d = default_trail(5.0, 0.5, 4.0, 1.0, 10.0);
        assert!((d - 2.5).abs() < 1e-10);
    }

    #[test]
    fn test_default_trail_clamp_min() {
        let d = default_trail(0.0, 2.0, 4.0, 1.0, 10.0);
        assert!((d - 2.0).abs() < 1e-10);
    }

    #[test]
    fn test_default_trail_clamp_active() {
        let d = default_trail(15.0, 0.5, 4.0, 1.0, 10.0);
        // ratio = 1.5 > 1, clamped to 1 → dynamic = (4-1)*1 + 1 = 4.0
        // fmax(fmin(4.0, 4.0), 0.5) = 4.0
        assert!((d - 4.0).abs() < 1e-10);
    }

    #[test]
    fn test_scalp_trail_buy_activate() {
        let sl = scalp_trail_buy(100.05, 100.01, 3.0, 2.0, 0.01);
        assert!(sl.is_some());
        // bid - 2*0.01 = 100.05 - 0.02 = 100.03
        assert!((sl.unwrap() - 100.03).abs() < 1e-10);
    }

    #[test]
    fn test_scalp_trail_buy_not_activated() {
        let sl = scalp_trail_buy(100.02, 100.01, 3.0, 2.0, 0.01);
        assert!(sl.is_none());
    }
}
