use serde::{Deserialize, Serialize};

use srape_core::Trade;

use super::mt5_report::parse_mt5_time;
use super::mt5_report::Mt5Trade;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeComparisonResult {
    pub mt5_trades: usize,
    pub rust_trades: usize,
    pub matched_count: usize,
    pub entry_price_mismatches: Vec<TradeMismatch>,
    pub exit_price_mismatches: Vec<TradeMismatch>,
    pub time_mismatches: Vec<TradeMismatch>,
    pub profit_mismatches: Vec<TradeMismatch>,
    pub overall_match_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeMismatch {
    pub index: usize,
    pub mt5_value: String,
    pub rust_value: String,
    pub diff_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeComparisonSummary {
    pub trade_count: ValidationStatus,
    pub entry_timing: ValidationStatus,
    pub exit_timing: ValidationStatus,
    pub entry_prices: ValidationStatus,
    pub exit_prices: ValidationStatus,
    pub net_profit: ValidationStatus,
    pub profit_factor: ValidationStatus,
    pub overall: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ValidationStatus {
    Pass,
    Fail(String),
    Skip(String),
}

pub struct TradeComparator;

impl TradeComparator {
    pub fn compare(mt5: &[Mt5Trade], rust: &[Trade]) -> TradeComparisonResult {
        let mt5_count = mt5.len();
        let rust_count = rust.len();
        let matched = mt5_count.min(rust_count);

        let mut entry_mismatches = Vec::new();
        let mut exit_mismatches = Vec::new();
        let mut time_mismatches = Vec::new();
        let mut profit_mismatches = Vec::new();

        for i in 0..matched {
            let mt = &mt5[i];
            let rt = &rust[i];

            let entry_diff = (mt.open_price - rt.open_price).abs() / rt.open_price.max(0.001) * 100.0;
            if entry_diff > 0.01 {
                entry_mismatches.push(TradeMismatch {
                    index: i,
                    mt5_value: format!("{:.2}", mt.open_price),
                    rust_value: format!("{:.2}", rt.open_price),
                    diff_pct: entry_diff,
                });
            }

            let exit_diff = (mt.close_price - rt.close_price).abs() / rt.close_price.max(0.001) * 100.0;
            if exit_diff > 0.01 {
                exit_mismatches.push(TradeMismatch {
                    index: i,
                    mt5_value: format!("{:.2}", mt.close_price),
                    rust_value: format!("{:.2}", rt.close_price),
                    diff_pct: exit_diff,
                });
            }

            let has_time_mismatch = match parse_mt5_time(&mt.open_time) {
                Some(mt_dt) => (mt_dt - rt.open_time).num_milliseconds().abs() > 100,
                None => true,
            };
            if has_time_mismatch {
                let mt5_time_str = parse_mt5_time(&mt.open_time)
                    .map(|dt| dt.to_rfc3339())
                    .unwrap_or_else(|| mt.open_time.clone());
                time_mismatches.push(TradeMismatch {
                    index: i,
                    mt5_value: mt5_time_str,
                    rust_value: rt.open_time.to_rfc3339(),
                    diff_pct: 0.0,
                });
            }

            let profit_diff =
                (mt.profit - rt.net_profit).abs() / rt.net_profit.abs().max(0.01) * 100.0;
            if profit_diff > 0.1 {
                profit_mismatches.push(TradeMismatch {
                    index: i,
                    mt5_value: format!("{:.2}", mt.profit),
                    rust_value: format!("{:.2}", rt.net_profit),
                    diff_pct: profit_diff,
                });
            }
        }

        let total_checks =
            entry_mismatches.len() + exit_mismatches.len() + time_mismatches.len() + profit_mismatches.len();
        let total_possible = matched * 4;
        let match_pct = if total_possible > 0 {
            (1.0 - total_checks as f64 / total_possible as f64) * 100.0
        } else {
            100.0
        };

        TradeComparisonResult {
            mt5_trades: mt5_count,
            rust_trades: rust_count,
            matched_count: matched,
            entry_price_mismatches: entry_mismatches,
            exit_price_mismatches: exit_mismatches,
            time_mismatches,
            profit_mismatches,
            overall_match_pct: match_pct,
        }
    }
}

impl TradeComparisonResult {
    pub fn summary(&self) -> TradeComparisonSummary {
        fn check(ok: bool, label: &str) -> ValidationStatus {
            if ok {
                ValidationStatus::Pass
            } else {
                ValidationStatus::Fail(format!("{} mismatch", label))
            }
        }

        let count_ok = self.mt5_trades == self.rust_trades;
        TradeComparisonSummary {
            trade_count: check(count_ok, "Trade count"),
            entry_timing: check(self.time_mismatches.is_empty(), "Entry timing"),
            exit_timing: ValidationStatus::Skip("Not checked".into()),
            entry_prices: check(self.entry_price_mismatches.is_empty(), "Entry price"),
            exit_prices: check(self.exit_price_mismatches.is_empty(), "Exit price"),
            net_profit: check(self.profit_mismatches.is_empty(), "Net profit"),
            profit_factor: ValidationStatus::Skip("Not checked".into()),
            overall: self.overall_match_pct,
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};

    use super::*;
    use crate::trades::mt5_report::Mt5Trade;

    #[test]
    fn test_trade_comparison_identical() {
        let mt5 = vec![Mt5Trade {
            num: 1,
            side: "buy".into(),
            volume: 0.1,
            symbol: "XAUUSDm".into(),
            open_time: "2026.01.05 08:15:00".into(),
            open_price: 2648.21,
            close_time: "2026.01.05 10:30:00".into(),
            close_price: 2658.50,
            commission: 0.0,
            swap: 0.0,
            profit: 102.90,
            order_id: 12345,
            exit_reason: "".into(),
        }];

        let open = chrono::NaiveDateTime::parse_from_str("2026-01-05 08:15:00", "%Y-%m-%d %H:%M:%S")
            .map(|n| DateTime::from_naive_utc_and_offset(n, Utc))
            .unwrap();
        let close = chrono::NaiveDateTime::parse_from_str("2026-01-05 10:30:00", "%Y-%m-%d %H:%M:%S")
            .map(|n| DateTime::from_naive_utc_and_offset(n, Utc))
            .unwrap();

        let rust = vec![Trade {
            id: uuid::Uuid::nil(),
            position_id: uuid::Uuid::nil(),
            side: srape_core::OrderSide::Buy,
            open_time: open,
            close_time: close,
            open_price: 2648.21,
            close_price: 2658.50,
            volume: 0.1,
            gross_profit: 102.90,
            net_profit: 102.90,
            commission: 0.0,
            swap: 0.0,
            pips: 102.90,
            mfe_pips: 0.0,
            mae_pips: 0.0,
            duration_secs: 8100,
            spread_avg: 0.0,
            exit_reason: "tp".into(),
            magic_number: 0,
            comment: None,
        }];

        let result = TradeComparator::compare(&mt5, &rust);
        assert_eq!(result.matched_count, 1);
        assert!(result.entry_price_mismatches.is_empty());
        assert!(result.exit_price_mismatches.is_empty());
        assert!(result.profit_mismatches.is_empty());
        assert!(result.overall_match_pct > 99.0);
    }
}
