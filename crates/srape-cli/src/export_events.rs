use std::path::PathBuf;

use chrono::{NaiveDate, TimeZone, Utc};
use clap::Args;

use srape_backtest::result::{BacktestConfig, EquitySampling};
use srape_backtest::BacktestEngine;
use srape_core::Instrument;
use srape_execution::broker::BacktestBroker;
use srape_execution::execution_model::IdealExecution;
use srape_execution::JsonEventSink;
use srape_strategy::pending_scalper::PendingScalper;

#[derive(Args)]
pub struct ExportEventsArgs {
    #[arg(long, default_value = "2026-01-02")]
    pub day: String,
    #[arg(long, default_value = "/tmp/events.json")]
    pub output: PathBuf,
    #[arg(short, long, default_value = "data/research.db")]
    pub db: PathBuf,
    #[arg(long, default_value = "XAUUSDm")]
    pub symbol: String,
}

pub fn run_export_events(args: &ExportEventsArgs) -> anyhow::Result<()> {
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
        Box::new(srape_execution::risk_manager::NoRiskManager),
        Box::new(IdealExecution),
    );
    let config = BacktestConfig {
        instrument,
        equity_sampling: EquitySampling::EveryTick,
    };

    let json_sink = JsonEventSink::new(&args.output)?;
    let mut engine = BacktestEngine::new(scalper, broker, config)
        .with_event_sink(Box::new(json_sink));

    let mut tick_count = 0u64;
    srape_data::db::for_each_tick(
        &conn, &args.symbol, Some(start), Some(end), |tick| {
            engine.tick(tick);
            tick_count += 1;
        }
    )?;

    let result = engine.finalize();

    eprintln!("Exported {} ticks, {} trades → {}", tick_count, result.trades.len(), args.output.display());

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
