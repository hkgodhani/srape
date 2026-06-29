use std::path::PathBuf;

use chrono::{NaiveDate, TimeZone, Utc};
use clap::Args;

use srape_backtest::result::{BacktestConfig, EquitySampling};
use srape_backtest::BacktestEngine;
use srape_core::Instrument;
use srape_execution::broker::BacktestBroker;
use srape_execution::execution_model::IdealExecution;
use srape_execution::risk_manager::NoRiskManager;
use srape_strategy::pending_scalper::PendingScalper;

#[derive(Args)]
pub struct DiffTradesArgs {
    #[arg(long, help = "MT5 Strategy Tester HTML report (UTF-8)")]
    pub mt5_report: PathBuf,
    #[arg(long, default_value = "2026-01-02")]
    pub day: String,
    #[arg(short, long, default_value = "data/research.db")]
    pub db: PathBuf,
    #[arg(long, default_value = "XAUUSDm")]
    pub symbol: String,
}

pub fn run_diff_trades(args: &DiffTradesArgs) -> anyhow::Result<()> {
    eprintln!("Parsing MT5 report...");
    let report = srape_validation::trades::mt5_report::Mt5Report::from_html(&args.mt5_report)?;

    // Filter MT5 trades to target day
    let day_dot = args.day.replace("-", ".");
    let day_trades: Vec<srape_validation::trades::mt5_report::Mt5Trade> = report.trades.iter()
        .filter(|t| t.open_time.starts_with(&day_dot))
        .cloned()
        .collect();
    eprintln!("  MT5: {} trades total, {} on {}", report.trades.len(), day_trades.len(), args.day);

    eprintln!("Running Rust backtest...");
    let conn = srape_data::db::open_database(&args.db)?;
    let start = parse_date(&args.day)?;
    let end = parse_date_next(&args.day)?;

    let scalper = PendingScalper::new(
        11.5, 15.0, 7.0, 21.0, 5555.0, 7, 20,
        0, 15.0, 10.0, 0.01, 0.01,
        60, 3.0, 0.5, 7.5,
    );
    let instrument = Instrument::xauusd();
    let broker = BacktestBroker::new(
        10000.0, instrument.clone(),
        Box::new(NoRiskManager), Box::new(IdealExecution),
    );
    let config = BacktestConfig {
        instrument,
        equity_sampling: EquitySampling::EveryTick,
    };

    let mut engine = BacktestEngine::new(scalper, broker, config);
    srape_data::db::for_each_tick(&conn, &args.symbol, Some(start), Some(end), |tick| {
        engine.tick(tick);
    })?;
    let result = engine.finalize();
    eprintln!("  Rust: {} trades", result.trades.len());

    // Align by time, direction, entry price using sliding window
    let alignment = srape_validation::trades::aligner::align(&day_trades, &result.trades);

    println!("\n=== Trade Alignment ===");
    println!("MT5 trades:  {} on target day", alignment.mt5_count);
    println!("Rust trades: {}", alignment.rust_count);
    println!("Aligned:     {}", alignment.matched.len());
    println!("Unmatched MT5: {}", alignment.mt5_unmatched.len());
    println!("Unmatched Rust: {}", alignment.rust_unmatched.len());
    println!("Match rate:  {:.1}%", alignment.overall_match_pct);

    // Score distribution
    let perfect = alignment.matched.iter().filter(|p| p.entry_diff_pct < 0.1 && p.side_match).count();
    let side_mismatch = alignment.matched.iter().filter(|p| !p.side_match).count();
    println!("\n=== Alignment Quality ===");
    println!("Perfect (side match + entry <0.1%): {}", perfect);
    println!("Side mismatches: {}", side_mismatch);
    if !alignment.matched.is_empty() {
        let avg_score: f64 = alignment.matched.iter().map(|p| p.score).sum::<f64>() / alignment.matched.len() as f64;
        println!("Avg alignment score: {:.1}/100", avg_score);
    }

    // Time-based alignment
    let time_close = alignment.matched.iter()
        .filter(|p| p.time_diff_ms.abs() < 1000) // within 1 second
        .count();
    println!("Time within 1s: {} / {}", time_close, alignment.matched.len());

    // Show first few matched pairs
    println!("\n=== First 5 Aligned Pairs ===");
    for p in alignment.matched.iter().take(5) {
        let side_ok = if p.side_match { "✓" } else { "✗" };
        println!("  #{} [{}] MT5={} @ {:.4}  Rust={} @ {:.4}  |time={}ms entry={:+.2}% exit={:+.2}% score={:.0}",
            p.index, side_ok,
            p.mt5_side, p.mt5_entry,
            p.rust_side, p.rust_entry,
            p.time_diff_ms, p.entry_diff_pct, p.exit_diff_pct, p.score,
        );
    }

    // Show unmatched MT5 trades
    if !alignment.mt5_unmatched.is_empty() {
        println!("\n=== Unmatched MT5 Trades (first 5) ===");
        for idx in alignment.mt5_unmatched.iter().take(5) {
            let t = &day_trades[*idx];
            let mt_time = srape_validation::trades::mt5_report::parse_mt5_time(&t.open_time);
            let time_str = mt_time.map(|dt| dt.format("%H:%M:%S").to_string()).unwrap_or_default();
            println!("  #{} {} {} @ {:.4} at {}", t.num, t.side, t.volume, t.open_price, time_str);
        }
    }

    // First divergence
    let first_bad = alignment.matched.iter().find(|p| {
        !p.side_match || p.entry_diff_pct > 1.0 || p.time_diff_ms.abs() > 5000
    });

    if let Some(first) = first_bad {
        println!("\n=== First Significant Divergence (Pair #{}) ===", first.index);
        println!("  MT5:  {} 0.01 @ {} -> {}  profit={:.2}  time={}",
            first.mt5_side, first.mt5_entry, first.mt5_exit, first.mt5_profit, first.mt5_time);
        println!("  Rust: {} 0.01 @ {} -> {}  profit={:.2}  time={}",
            first.rust_side, first.rust_entry, first.rust_exit, first.rust_profit, first.rust_time);
        if !first.side_match {
            println!("  ⚠ DIRECTION MISMATCH");
        }
        if first.entry_diff_pct > 1.0 {
            println!("  ⚠ ENTRY PRICE: mt5={:.4} rust={:.4} diff={:+.2}%",
                first.mt5_entry, first.rust_entry, first.entry_diff_pct);
        }
        if first.time_diff_ms.abs() > 5000 {
            println!("  ⚠ TIME OFFSET: {}ms", first.time_diff_ms);
        }
        println!("\n  Suggested: cargo run -- replay --events /tmp/events.json --start-tick ...");
    } else {
        println!("\n✓ All aligned trades match perfectly!");
    }

    Ok(())
}

fn parse_date(s: &str) -> anyhow::Result<chrono::DateTime<Utc>> {
    let d = NaiveDate::parse_from_str(s, "%Y-%m-%d")?;
    Ok(Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0).unwrap()))
}

fn parse_date_next(s: &str) -> anyhow::Result<chrono::DateTime<Utc>> {
    let d = NaiveDate::parse_from_str(s, "%Y-%m-%d")?;
    Ok(Utc.from_utc_datetime(&d.and_hms_opt(23, 59, 59).unwrap()))
}
