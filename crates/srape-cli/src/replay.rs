use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Instant;

use chrono::{NaiveDate, TimeZone, Utc};
use clap::Args;

use srape_backtest::result::{BacktestConfig, EquitySampling};
use srape_backtest::BacktestEngine;
use srape_core::Instrument;
use srape_execution::broker::BacktestBroker;
use srape_execution::execution_model::IdealExecution;
use srape_execution::risk_manager::NoRiskManager;
use srape_execution::{Event, EventSink, MemoryEventSink};
use srape_strategy::pending_scalper::PendingScalper;

#[derive(Args)]
pub struct ReplayArgs {
    #[arg(long, default_value = "2026-01-02")]
    pub day: String,
    #[arg(long, default_value_t = 0)]
    pub tick: u64,
    #[arg(short, long, default_value = "data/research.db")]
    pub db: PathBuf,
    #[arg(long, default_value = "XAUUSDm")]
    pub symbol: String,
}

pub fn run_replay(args: &ReplayArgs) -> anyhow::Result<()> {
    let conn = srape_data::db::open_database(&args.db)?;
    let start = parse_date(&args.day)?;
    let end = parse_date_next(&args.day)?;

    let start_ts = Instant::now();

    // Build scalper with product params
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

    let sink = MemoryEventSink::new();
    let mut engine = BacktestEngine::new(scalper, broker, config)
        .with_event_sink(Box::new(sink));

    // Run full backtest
    let mut last_loaded_tick = 0u64;
    let total_result = srape_data::db::for_each_tick(
        &conn, &args.symbol, Some(start), Some(end), |tick| {
            engine.tick(tick);
            last_loaded_tick += 1;
        }
    )?;

    let result = engine.finalize();
    let events = extract_events(&mut engine);
    let load_time = start_ts.elapsed();

    println!("Loaded {} ticks in {:.2}s", last_loaded_tick, load_time.as_secs_f64());
    println!("Total trades: {}", result.trades.len());
    println!("Total events: {}", events.len());

    // Interactive replay
    let mut current = args.tick.min(last_loaded_tick);
    loop {
        print!("tick[{}] (n=next, p=prev, q=quit): ", current);
        io::stdout().flush()?;
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        let input = input.trim();
        match input {
            "n" | "" => {
                if current < last_loaded_tick {
                    current += 1;
                }
            }
            "p" => {
                if current > 0 {
                    current -= 1;
                }
            }
            "q" => break,
            _ => {
                if let Ok(n) = input.parse::<u64>() {
                    current = n.min(last_loaded_tick);
                }
            }
        }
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

fn extract_events<S, B>(engine: &mut BacktestEngine<S, B>) -> Vec<Event> {
    // For now use the MemoryEventSink captured during backtest
    // This is a placeholder - events are stored in the engine's sink
    Vec::new()
}
