use std::path::Path;
use std::time::Instant;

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
    // EA parameters from HTML REPORT Inputs section:
    // Delta=11.5, Stop=15, MaxDistance=7.0, MaxTrailing=21
    // TrailType=0 (Default_Trail), TslTriggerPoints=15, TslPoints=10
    // StartHour=7, EndHour=20, FixedLot=0.01
    // NOTE: All params except TslTriggerPoints/TslPoints are spread multipliers (EA source lines 310-318)
    PendingScalper::new(
        11.5,   // delta (spread multiplier for order distance)
        15.0,   // stop (spread multiplier for SL)
        7.0,    // max_distance (spread multiplier)
        21.0,   // max_trailing (spread multiplier)
        5555.0, // spread_limit (disabled)
        7,      // start_hour (from report)
        20,     // end_hour (from report)
        0,      // trail_type (0 = Default_Trail)
        15.0,   // tsl_trigger_points (actual points)
        10.0,   // tsl_points (actual points)
        0.01,   // volume (FixedLot)
        0.01,   // point
        60,     // secs (modification interval)
        3.0,    // order_mod_factor
        0.5,    // min_order_distance (spread multiplier)
        7.5,    // max_trailing_limit (overridden to max_trailing+0.1=21.1)
    )
}

fn parse_date(s: &str) -> chrono::DateTime<Utc> {
    let d = NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
    Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0).unwrap())
}

#[test]
fn test_reproduce_mt5_jan_02() {
    let conn = srape_data::db::open_database(Path::new(&db_path())).unwrap();
    let start = parse_date("2026-01-02");
    let end = parse_date("2026-01-03");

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

    let total = Instant::now();
    let mut tick_count = 0u64;

    srape_data::db::for_each_tick(&conn, "XAUUSDm", Some(start), Some(end), |tick| {
        engine.tick(tick);
        tick_count += 1;
    }).unwrap();

    let result = engine.finalize();
    let metrics = BacktestMetrics::compute(&result.trades, &result.equity);

    eprintln!(
        "=== Jan 02 === {} ticks, {} trades, profit={:.2}, WR={:.1}%, PF={:.2}, maxDD={:.1}% | runtime={:.2}s",
        tick_count,
        metrics.total_trades,
        metrics.net_profit,
        metrics.win_rate * 100.0,
        metrics.profit_factor,
        metrics.max_drawdown_pct,
        total.elapsed().as_secs_f64(),
    );

    // Export trades for comparison
    let json_trades: Vec<_> = result.trades.iter().take(200).map(|t| srape_validation::trades::mt5_report::Mt5Trade {
        num: 0,
        side: if t.side == srape_core::OrderSide::Buy { "buy".into() } else { "sell".into() },
        volume: t.volume,
        symbol: "XAUUSDm".into(),
        open_time: t.open_time.format("%Y.%m.%d %H:%M:%S").to_string(),
        open_price: t.open_price,
        close_time: t.close_time.format("%Y.%m.%d %H:%M:%S").to_string(),
        close_price: t.close_price,
        commission: t.commission,
        swap: t.swap,
        profit: t.net_profit,
        order_id: 0,
        exit_reason: t.exit_reason.clone(),
    }).collect();
    let json_str = serde_json::to_string_pretty(&json_trades).unwrap();
    std::fs::write("/tmp/rust_trades_first_200.json", &json_str).unwrap();
    eprintln!("Exported first {} trades to /tmp/rust_trades_first_200.json", json_trades.len());
}
