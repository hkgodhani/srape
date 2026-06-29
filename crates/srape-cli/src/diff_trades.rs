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
    #[arg(long, help = "MT5 Strategy Tester HTML report")]
    pub mt5_report: PathBuf,
    #[arg(long, default_value = "2026-01-02")]
    pub day: String,
    #[arg(short, long, default_value = "data/research.db")]
    pub db: PathBuf,
    #[arg(long, default_value = "XAUUSDm")]
    pub symbol: String,
}

pub fn run_diff_trades(args: &DiffTradesArgs) -> anyhow::Result<()> {
    // 1. Parse MT5 report
    eprintln!("Parsing MT5 report...");
    let report = srape_validation::trades::mt5_report::Mt5Report::from_html(&args.mt5_report)?;

    // Filter MT5 trades to just the target day (MT5 uses dots: "2026.01.02")
    let day_dot = args.day.replace("-", ".");
    let day_trades: Vec<srape_validation::trades::mt5_report::Mt5Trade> = report.trades.iter()
        .filter(|t| t.open_time.starts_with(&day_dot))
        .cloned()
        .collect();
    eprintln!("  MT5: {} trades total, {} on {} (prefix: {})", report.trades.len(), day_trades.len(), args.day, day_dot);

    // 2. Run Rust backtest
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

    // 3. Compare trades via FIFO matching
    let cmp = srape_validation::trades::comparator::TradeComparator::compare(
        &day_trades, &result.trades,
    );

    // 4. Show results
    println!("\n=== Trade Comparison ===");
    println!("MT5 trades:  {}", cmp.mt5_trades);
    println!("Rust trades: {}", cmp.rust_trades);
    println!("Matched:     {}", cmp.matched_count);
    println!("Match rate:  {:.1}% (mt5)", cmp.overall_match_pct);
    println!();
    println!("=== Mismatches ===");
    println!("Entry price:  {}", cmp.entry_price_mismatches.len());
    println!("Exit price:   {}", cmp.exit_price_mismatches.len());
    println!("Profit:       {}", cmp.profit_mismatches.len());
    println!("Timing:       {}", cmp.time_mismatches.len());

    // 5. First mismatch details
    let first_entry = cmp.entry_price_mismatches.first();
    let first_exit = cmp.exit_price_mismatches.first();

    if let Some(mismatch) = first_entry.or(first_exit) {
        let idx = mismatch.index.min(report.trades.len().saturating_sub(1));
        let mt5_t = &day_trades[idx];
        let rust_t = &result.trades[idx.min(result.trades.len().saturating_sub(1))];
        println!("\n=== First Mismatch (Trade #{}) ===", idx + 1);
        println!("  MT5:  {} {} @ {}", mt5_t.side, mt5_t.volume, mt5_t.open_price);
        let rust_side = if rust_t.side == srape_core::OrderSide::Buy { "buy" } else { "sell" };
        println!("  Rust: {} {} @ {}", rust_side, rust_t.volume, rust_t.open_price);
        println!("  MT5 value:  {}", mismatch.mt5_value);
        println!("  Rust value: {}", mismatch.rust_value);
        println!("  Diff:       {:.4}%", mismatch.diff_pct);
    } else {
        println!("\n✓ All trades match perfectly!");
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


