use std::path::Path;

use chrono::{NaiveDate, TimeZone, Utc};
use srape_core::Instrument;
use srape_execution::broker::BacktestBroker;
use srape_execution::execution_model::IdealExecution;
use srape_execution::risk_manager::NoRiskManager;
use srape_strategy::pending_scalper::PendingScalper;

use srape_backtest::result::{BacktestConfig, BacktestMetrics, EquitySampling};
use srape_backtest::BacktestEngine;

fn db_path() -> String {
    let candidates = [
        "data/research.db".to_string(),
        "../../data/research.db".to_string(),
    ];
    for p in &candidates {
        if Path::new(p).exists() {
            return p.clone();
        }
    }
    panic!("Cannot find data/research.db (tried: {:?})", candidates);
}

fn make_scalper() -> PendingScalper {
    PendingScalper::new(
        4.0,   // delta
        3.0,   // stop
        100.0, // max_distance
        10.0,  // max_trailing
        0.0,   // spread_limit
        0,     // start_hour
        23,    // end_hour
        0,     // trail_type
        20.0,  // tsl_trigger_points
        10.0,  // tsl_points
        0.01,  // volume
        0.01,  // point
        60,    // secs
        3.0,   // order_mod_factor
        0.5,   // min_order_distance
        7.5,   // max_trailing_limit
    )
}

fn parse_date(s: &str) -> chrono::DateTime<Utc> {
    let d = NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
    Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0).unwrap())
}

fn run_backtest(ticks: Vec<srape_core::Tick>, label: &str) -> srape_backtest::result::BacktestResult {
    let scalper = make_scalper();
    let instrument = Instrument::xauusd();
    let broker = BacktestBroker::new(
        10000.0,
        instrument.clone(),
        Box::new(NoRiskManager),
        Box::new(IdealExecution),
    );
    let config = BacktestConfig {
        instrument,
        equity_sampling: EquitySampling::EveryTick,
    };
    let mut engine = BacktestEngine::new(scalper, broker, config);
    let result = engine.run(ticks.into_iter());
    let metrics = BacktestMetrics::compute(&result.trades, &result.equity);

    eprintln!(
        "{}: {} ticks, {} trades, profit={:.2}, WR={:.1}%, PF={:.2}, maxDD={:.1}%",
        label,
        result.diagnostics.total_ticks,
        metrics.total_trades,
        metrics.net_profit,
        metrics.win_rate * 100.0,
        metrics.profit_factor,
        metrics.max_drawdown_pct,
    );

    result
}

fn print_trades_csv(trades: &[srape_core::Trade]) {
    println!("trade_number,entry_time,exit_time,side,volume,entry_price,exit_price,profit,exit_reason");
    for (i, t) in trades.iter().enumerate() {
        println!(
            "{},{},{},{},{},{},{},{:.2},{}",
            i + 1,
            t.open_time.format("%Y-%m-%d %H:%M:%S%.3f"),
            t.close_time.format("%Y-%m-%d %H:%M:%S%.3f"),
            if t.side == srape_core::OrderSide::Buy { "BUY" } else { "SELL" },
            t.volume,
            t.open_price,
            t.close_price,
            t.net_profit,
            t.exit_reason,
        );
    }
}

// ─── Backtest: 1 day ────────────────────────────────────────────────────

#[test]
fn test_one_day_2025_01_02() {
    let conn = srape_data::db::open_database(Path::new(&db_path())).unwrap();
    let start = parse_date("2025-01-02");
    let end = parse_date("2025-01-03");
    let ticks = srape_data::db::query_ticks(&conn, "XAUUSDm", Some(start), Some(end)).unwrap();
    assert!(!ticks.is_empty(), "Need ticks for 2025-01-02");

    let result = run_backtest(ticks, "2025-01-02");
    print_trades_csv(&result.trades);
}

// ─── Backtest: 1 week ───────────────────────────────────────────────────

#[test]
fn test_one_week_2025_01_06() {
    let conn = srape_data::db::open_database(Path::new(&db_path())).unwrap();
    let start = parse_date("2025-01-06");
    let end = parse_date("2025-01-11");
    let ticks = srape_data::db::query_ticks(&conn, "XAUUSDm", Some(start), Some(end)).unwrap();
    assert!(!ticks.is_empty(), "Need ticks for 2025-01-06 week");

    let result = run_backtest(ticks, "2025-01-06 week");
    print_trades_csv(&result.trades);
}

// ─── Backtest: 1 month ──────────────────────────────────────────────────

#[test]
fn test_one_month_jan_2025() {
    let conn = srape_data::db::open_database(Path::new(&db_path())).unwrap();
    let start = parse_date("2025-01-01");
    let end = parse_date("2025-02-01");
    let ticks = srape_data::db::query_ticks(&conn, "XAUUSDm", Some(start), Some(end)).unwrap();
    assert!(!ticks.is_empty(), "Need ticks for Jan 2025");

    let result = run_backtest(ticks, "Jan 2025");
    print_trades_csv(&result.trades);
}
