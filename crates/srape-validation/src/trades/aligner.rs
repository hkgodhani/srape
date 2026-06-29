use chrono::{DateTime, Utc};
use serde::Serialize;

use srape_core::Trade;

use super::mt5_report::{parse_mt5_time, Mt5Trade};

#[derive(Debug, Clone, Serialize)]
pub struct AlignedPair {
    pub index: usize,
    pub mt5_idx: usize,
    pub rust_idx: usize,
    pub side_match: bool,
    pub time_diff_ms: i64,
    pub entry_diff_pct: f64,
    pub exit_diff_pct: f64,
    pub profit_diff_pct: f64,
    pub score: f64,
    pub mt5_side: String,
    pub rust_side: String,
    pub mt5_entry: f64,
    pub rust_entry: f64,
    pub mt5_exit: f64,
    pub rust_exit: f64,
    pub mt5_time: String,
    pub rust_time: String,
    pub mt5_profit: f64,
    pub rust_profit: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TradeAlignment {
    pub mt5_count: usize,
    pub rust_count: usize,
    pub matched: Vec<AlignedPair>,
    pub mt5_unmatched: Vec<usize>,
    pub rust_unmatched: Vec<usize>,
    pub overall_match_pct: f64,
}

fn is_buy(side: &str) -> bool {
    side == "buy" || side == "Buy" || side == "BUY" || side == "0" || side == "POSITION_TYPE_BUY"
}

fn rust_side_str(t: &Trade) -> &str {
    if t.side == srape_core::OrderSide::Buy { "buy" } else { "sell" }
}

/// Two-pointer chronological merge alignment.
///
/// Both lists are sorted by open_time. A Rust trade advances its "pointer"
/// and is matched to the next MT5 trade of the same direction within
/// MAX_TIME_MS. This naturally handles 1:many and many:1 scenarios.
pub fn align(mt5: &[Mt5Trade], rust: &[Trade]) -> TradeAlignment {
    const MAX_TIME_MS: i64 = 300_000; // 5 minutes — accommodates gaps from missed fills

    // Parse MT5 times, index, sort by time
    struct Mt5Entry<'a> {
        trade: &'a Mt5Trade,
        time: Option<DateTime<Utc>>,
        idx: usize,
    }

    let mt5_entries: Vec<Mt5Entry> = mt5.iter().enumerate()
        .filter_map(|(i, t)| {
            parse_mt5_time(&t.open_time).map(|time| Mt5Entry { trade: t, time: Some(time), idx: i })
        })
        .collect();

    let mut mt5_sorted: Vec<&Mt5Entry> = mt5_entries.iter().collect();
    mt5_sorted.sort_by_key(|e| e.time);

    // Sort Rust trades by time
    let mut rust_sorted: Vec<(usize, &Trade)> = rust.iter().enumerate().collect();
    rust_sorted.sort_by_key(|(_, t)| t.open_time);

    let mt5_count = mt5.len();
    let rust_count = rust.len();

    let mut used_mt5 = vec![false; mt5_count];
    let mut used_rust = vec![false; rust_count];
    let mut aligned: Vec<AlignedPair> = Vec::new();

    // Two-pointer merge: for each MT5 trade, advance Rust pointer looking for
    // best same-direction match
    let mut rust_ptr = 0usize;

    for mt5_entry in &mt5_sorted {
        if used_mt5[mt5_entry.idx] { continue; }
        let mt = mt5_entry.trade;
        let mt_time = match mt5_entry.time { Some(t) => t, None => continue, };

        // Advance rust_ptr to first Rust trade not before this MT5 trade
        while rust_ptr < rust_sorted.len() && rust_sorted[rust_ptr].1.open_time < mt_time {
            rust_ptr += 1;
        }

        // Search forward ±SEARCH_WINDOW for a same-direction match
        let search_lo = rust_ptr.saturating_sub(20);
        let search_hi = (rust_ptr + 20).min(rust_sorted.len());

        let mut best_score = -1.0f64;
        let mut best_ri = None;

        for ri in search_lo..search_hi {
            let (rust_idx, rt) = rust_sorted[ri];
            if used_rust[rust_idx] { continue; }

            // Direction must match
            let same_dir = is_buy(&mt.side) == (rt.side == srape_core::OrderSide::Buy);
            if !same_dir { continue; }

            let td = rt.open_time - mt_time;
            let time_diff_ms = td.num_seconds() * 1000 + td.num_milliseconds() % 1000;
            let time_diff_abs = time_diff_ms.unsigned_abs() as i64;
            if time_diff_abs > MAX_TIME_MS { continue; }

            // Time score (50%): higher for closer matches
            let time_score = 50.0 * (1.0 / (1.0 + time_diff_abs as f64 / 1000.0));

            // Entry price score (40%)
            let entry_diff = if rt.open_price > 0.0 {
                (mt.open_price - rt.open_price).abs() / rt.open_price
            } else {
                1.0
            };
            let entry_score = 40.0 * (1.0 / (1.0 + entry_diff * 100.0));

            // Volume score (10%)
            let vol_diff = (mt.volume - rt.volume).abs();
            let vol_score = 10.0 * (1.0 / (1.0 + vol_diff * 100.0));

            let total = time_score + entry_score + vol_score;
            if total > best_score {
                best_score = total;
                best_ri = Some(ri);
            }
        }

        if let Some(ri) = best_ri {
            let (rust_idx, rt) = rust_sorted[ri];
            used_mt5[mt5_entry.idx] = true;
            used_rust[rust_idx] = true;

            let td = rt.open_time - mt_time;
            let time_diff_ms = td.num_seconds() * 1000 + td.num_milliseconds() % 1000;
            let entry_diff_pct = if rt.open_price > 0.0 {
                (mt.open_price - rt.open_price).abs() / rt.open_price * 100.0
            } else {
                0.0
            };
            let exit_diff_pct = if rt.close_price > 0.0 {
                (mt.close_price - rt.close_price).abs() / rt.close_price * 100.0
            } else {
                0.0
            };
            let profit_diff_pct = if rt.net_profit.abs() > 0.01 {
                (mt.profit - rt.net_profit).abs() / rt.net_profit.abs() * 100.0
            } else if mt.profit.abs() > 0.01 {
                100.0
            } else {
                0.0
            };

            aligned.push(AlignedPair {
                index: aligned.len(),
                mt5_idx: mt5_entry.idx,
                rust_idx,
                side_match: true,
                time_diff_ms,
                entry_diff_pct,
                exit_diff_pct,
                profit_diff_pct,
                score: best_score,
                mt5_side: mt.side.clone(),
                rust_side: rust_side_str(rt).to_string(),
                mt5_entry: mt.open_price,
                rust_entry: rt.open_price,
                mt5_exit: mt.close_price,
                rust_exit: rt.close_price,
                mt5_time: mt.open_time.clone(),
                rust_time: rt.open_time.format("%Y.%m.%d %H:%M:%S").to_string(),
                mt5_profit: mt.profit,
                rust_profit: rt.net_profit,
            });
        }
    }

    let unmatched_mt5: Vec<usize> = (0..mt5_count)
        .filter(|i| !used_mt5[*i])
        .collect();
    let unmatched_rust: Vec<usize> = (0..rust_count)
        .filter(|i| !used_rust[*i])
        .collect();

    let overall = if mt5_count > 0 {
        (aligned.len() as f64 / mt5_count as f64) * 100.0
    } else {
        0.0
    };

    TradeAlignment {
        mt5_count,
        rust_count,
        matched: aligned,
        mt5_unmatched: unmatched_mt5,
        rust_unmatched: unmatched_rust,
        overall_match_pct: overall,
    }
}
