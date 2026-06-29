use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;

mod compare_events;
mod compare_ticks;
mod export_events;
mod diff_trades;
mod replay_events;

#[derive(Parser)]
#[command(name = "srape", about = "Systematic Research & Analysis Pipeline")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Ingest {
        #[arg(short = 'd', long)]
        data_dir: PathBuf,
        #[arg(short = 'b', long, default_value = "data/research.db")]
        db: PathBuf,
        #[arg(short = 's', long, default_value = "XAUUSDm")]
        symbol: String,
    },
    Files {
        #[arg(short = 'd', long)]
        data_dir: PathBuf,
    },
    Info {
        #[arg(short = 'b', long, default_value = "data/research.db")]
        db: PathBuf,
    },
    Bars {
        #[arg(short = 't', long, default_value = "all",
              help = "Timeframe: 1s, 5s, 15s, 1m, 5m, 15m, 1h, or all")]
        timeframe: String,
        #[arg(short = 'b', long, default_value = "data/research.db")]
        db: PathBuf,
        #[arg(short = 's', long, default_value = "XAUUSDm")]
        symbol: String,
        #[arg(long)]
        start_year: Option<i32>,
        #[arg(long)]
        start_month: Option<u32>,
        #[arg(long)]
        end_year: Option<i32>,
        #[arg(long)]
        end_month: Option<u32>,
    },
    Backtest {
        #[arg(short = 'c', long)]
        config: PathBuf,
        #[arg(short = 'b', long, default_value = "data/research.db")]
        db: PathBuf,
    },
    /// Export full event log from a backtest run (JSON)
    ExportEvents(export_events::ExportEventsArgs),
    /// Interactive tick-by-tick replay from event log
    Replay(replay_events::ReplayEventsArgs),
    /// Compare Rust vs MT5 trades and find first mismatch
    DiffTrades(diff_trades::DiffTradesArgs),
    /// Side-by-side event timeline: MT5 orders vs Rust events in a time window
    CompareEvents(compare_events::CompareEventsArgs),
    /// Detailed tick comparison between two CSV files
    CompareTicks(compare_ticks::CompareTicksArgs),
    Validate {
        #[command(subcommand)]
        command: ValidateCommand,
    },
}

#[derive(Subcommand)]
enum ValidateCommand {
    Tkc {
        #[arg(long, help = "Path to .tkc file from MT5 tester cache")]
        tkc: PathBuf,
        #[arg(long, help = "Export parsed ticks to CSV")]
        export: Option<PathBuf>,
    },
    Ticks {
        #[arg(short = 'b', long, default_value = "data/research.db")]
        db: PathBuf,
        #[arg(short = 's', long, default_value = "XAUUSDm")]
        symbol: String,
        #[arg(long)]
        start: Option<String>,
        #[arg(long)]
        end: Option<String>,
        #[arg(long, help = "Export DuckDB ticks to CSV")]
        export: Option<PathBuf>,
        #[arg(long, short = 'c', help = "Compare against this MT5 CSV file")]
        compare: Option<PathBuf>,
    },
    Trades {
        #[arg(long, help = "MT5 Strategy Tester HTML report")]
        mt5_report: PathBuf,
        #[arg(long, help = "Rust backtest trades JSON file (optional)")]
        rust_trades: Option<PathBuf>,
        #[arg(long, help = "Output comparison report JSON")]
        output: Option<PathBuf>,
    },
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Ingest { symbol, data_dir, db } => {
            let conn = srape_data::db::open_database(&db)?;
            srape_data::db::ingest_directory(&conn, &data_dir, &symbol)?;
            tracing::info!("Ingestion complete");
        }
        Commands::Files { data_dir } => {
            let files = srape_data::ingest::find_tick_files(&data_dir)?;
            srape_data::ingest::summarize_files(&files)?;
        }
        Commands::Info { db } => {
            let conn = srape_data::db::open_database(&db)?;
            srape_data::db::get_ingest_summary(&conn)?;
        }
        Commands::Bars { timeframe, db, symbol, start_year, start_month, end_year, end_month } => {
            let conn = srape_data::db::open_database(&db)?;
            if timeframe == "all" {
                srape_data::bars::aggregate_all_timeframes(&conn, &symbol, start_year, start_month, end_year, end_month)?;
            } else {
                srape_data::bars::aggregate_bars(&conn, &timeframe, &symbol, start_year, start_month, end_year, end_month)?;
            }
            tracing::info!("Bar aggregation complete");
        }
        Commands::Backtest { config, db } => {
            let _conn = srape_data::db::open_database(&db);
            tracing::info!("Backtest using config: {} (not yet implemented)", config.display());
        }
        Commands::ExportEvents(args) => {
            export_events::run_export_events(&args)?;
        }
        Commands::Replay(args) => {
            replay_events::run_replay_events(&args)?;
        }
        Commands::DiffTrades(args) => {
            diff_trades::run_diff_trades(&args)?;
        }
        Commands::CompareEvents(args) => {
            compare_events::run_compare_events(&args)?;
        }
        Commands::CompareTicks(args) => {
            compare_ticks::run_compare_ticks(&args)?;
        }
        Commands::Validate { command } => match command {
            ValidateCommand::Tkc { tkc, export } => {
                let ticks = srape_validation::tkc::parse_tkc(&tkc)?;
                println!("Parsed {} ticks from {}", ticks.len(), tkc.display());
                if let Some(export_path) = &export {
                    srape_validation::tkc::export_to_csv(&ticks, export_path)?;
                    println!("Exported to {}", export_path.display());
                }
            }
            ValidateCommand::Trades { mt5_report, rust_trades, output } => {
                let report = srape_validation::trades::mt5_report::Mt5Report::from_html(&mt5_report)?;
                println!("\n=== MT5 Report Summary ===");
                println!("Symbol:   {}", report.symbol);
                println!("Period:   {}", report.period);
                println!("Model:    {}", report.model);
                println!("Trades:   {} ({} deals)", report.total_trades, report.total_deals);
                println!("Net PnL:  {:.2}", report.total_net_profit);
                println!("PF:       {:.2}", report.profit_factor);
                println!("Sharpe:   {:.2}", report.sharpe_ratio);

                if let Some(rust_path) = &rust_trades {
                    let rust_json = std::fs::read_to_string(rust_path)
                        .with_context(|| format!("Failed to read {}", rust_path.display()))?;
                    let rust_trades: Vec<srape_core::Trade> = serde_json::from_str(&rust_json)
                        .context("Failed to parse Rust trades JSON")?;

                    let result = srape_validation::trades::comparator::TradeComparator::compare(
                        &report.trades, &rust_trades,
                    );
                    let summary = result.summary();

                    println!("\n=== Trade Comparison ===");
                    println!("MT5 trades:          {}", result.mt5_trades);
                    println!("Rust trades:         {}", result.rust_trades);
                    println!("Matched:             {}", result.matched_count);
                    println!("Overall match:       {:.1}%", result.overall_match_pct);
                    println!();
                    println!("Entry price errors:  {}", result.entry_price_mismatches.len());
                    println!("Exit price errors:   {}", result.exit_price_mismatches.len());
                    println!("Time mismatches:     {}", result.time_mismatches.len());
                    println!("Profit mismatches:   {}", result.profit_mismatches.len());
                    println!();
                    println!("=== Validation Summary ===");
                    println!("Trade count:  {:?}", summary.trade_count);
                    println!("Entry timing: {:?}", summary.entry_timing);
                    println!("Entry prices: {:?}", summary.entry_prices);
                    println!("Exit prices:  {:?}", summary.exit_prices);
                    println!("Net profit:   {:?}", summary.net_profit);

                    if let Some(out_path) = output {
                        let out_json = serde_json::to_string_pretty(&result)?;
                        std::fs::write(&out_path, out_json)?;
                        tracing::info!("Comparison report written to {}", out_path.display());
                    }
                } else {
                    println!("\nNo Rust trades file provided for comparison.");
                    println!("Parsed {} MT5 trades from report.", report.trades.len());

                    println!("\n=== MT5 Trades (first 5) ===");
                    for (_, t) in report.trades.iter().enumerate().take(5) {
                        println!("  {}. {} {} @ {} -> {} | PnL: {:.2}",
                            t.num, t.side, t.volume, t.open_price, t.close_price, t.profit);
                    }

                    if let Some(out_path) = output {
                        let out_json = serde_json::to_string_pretty(&report.trades)?;
                        std::fs::write(&out_path, out_json)?;
                        tracing::info!("MT5 trades exported to {}", out_path.display());
                    }
                }
            }
            ValidateCommand::Ticks { db, symbol, start, end, export, compare } => {
                let conn = srape_data::db::open_database(&db)?;

                let start_dt = start.as_ref().and_then(|s| {
                    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
                        .map(|d| d.and_hms_opt(0, 0, 0).unwrap())
                        .map(|d| d.and_utc())
                });
                let end_dt = end.as_ref().and_then(|s| {
                    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
                        .map(|d| d.and_hms_opt(23, 59, 59).unwrap())
                        .map(|d| d.and_utc())
                });

                if let Some(export_path) = &export {
                    let count = srape_data::db::export_ticks_csv(&conn, &symbol, start_dt, end_dt, export_path)?;
                    tracing::info!("Exported {} ticks to {}", count, export_path.display());
                }

                let ticks = if compare.is_some() {
                    srape_data::db::query_ticks(&conn, &symbol, start_dt, end_dt)?
                } else {
                    Vec::new()
                };

                if let Some(compare_path) = &compare {
                    let mt5_ticks = srape_validation::ticks::TickComparator::load_from_csv(compare_path)?;
                    tracing::info!("Loaded {} ticks from {}", mt5_ticks.len(), compare_path.display());

                    let stats = srape_validation::ticks::TickComparator::compare(&ticks, &mt5_ticks);

                    println!("\n=== Tick Comparison Results ===");
                    println!("DuckDB ticks:  {}", stats.source_count);
                    println!("MT5 ticks:     {}", stats.target_count);
                    println!("Matched:       {}", stats.matched);
                    println!("Missing:       {}", stats.missing.len());
                    println!("Extra:         {}", stats.extra.len());
                    println!("Duplicates:    {}", stats.duplicates);

                    if let Some((first, last)) = stats.source_time_range {
                        println!("DuckDB range: {} to {}", first, last);
                    }
                    if let Some((first, last)) = stats.target_time_range {
                        println!("MT5 range:    {} to {}", first, last);
                    }

                    println!("Bid corr:      {:.6}", stats.bid_correlation);
                    println!("Ask corr:      {:.6}", stats.ask_correlation);

                    if !stats.missing.is_empty() {
                        println!("\nFirst 10 missing ticks (in DuckDB, not in MT5):");
                        for t in stats.missing.iter().take(10) {
                            println!("  {} ask={:.2} bid={:.2}", t.time, t.ask, t.bid);
                        }
                    }

                    if !stats.extra.is_empty() {
                        println!("\nFirst 10 extra ticks (in MT5, not in DuckDB):");
                        for t in stats.extra.iter().take(10) {
                            println!("  {} ask={:.2} bid={:.2}", t.time, t.ask, t.bid);
                        }
                    }
                }
            }
        },
    }

    Ok(())
}
