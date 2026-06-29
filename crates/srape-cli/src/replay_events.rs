use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use clap::Args;

use srape_execution::SerializableEvent;

#[derive(Args)]
pub struct ReplayEventsArgs {
    #[arg(long, help = "Events JSON file from export-events")]
    pub events: PathBuf,
    #[arg(long, default_value_t = 0)]
    pub start_tick: u64,
}

pub fn run_replay_events(args: &ReplayEventsArgs) -> anyhow::Result<()> {
    // Load events from JSON file
    let json_str = std::fs::read_to_string(&args.events)?;
    let all_events: Vec<SerializableEvent> = serde_json::from_str(&json_str)?;
    eprintln!("Loaded {} events from {}", all_events.len(), args.events.display());

    if all_events.is_empty() {
        eprintln!("No events to replay.");
        return Ok(());
    }

    let max_tick = all_events.last().unwrap().tick;
    let mut current = args.start_tick.min(max_tick);

    let stdin = io::stdin();
    let mut reader = stdin.lock();

    loop {
        // Show state at current tick
        let tick_events: Vec<&SerializableEvent> = all_events.iter()
            .filter(|e| e.tick == current)
            .collect();

        if tick_events.is_empty() {
            println!("--- tick {} (no events) ---", current);
        } else {
            println!("--- tick {} ({} events) ---", current, tick_events.len());
            for ev in &tick_events {
                let side = ev.side.as_deref().unwrap_or("");
                let detail = match ev.event_type.as_str() {
                    "Tick" => format!("ask={:.4} bid={:.4} spread={:.4} avg_sp={:.4}",
                        ev.ask.unwrap_or(0.0), ev.bid.unwrap_or(0.0),
                        ev.spread.unwrap_or(0.0), ev.avg_spread.unwrap_or(0.0)),
                    "PendingCreated" => format!("{}STOP at {:.4} SL={:.4}", side, ev.price.unwrap_or(0.0), ev.stop_loss.unwrap_or(0.0)),
                    "PendingModified" => format!("{} {:.4}→{:.4}", side, ev.old_price.unwrap_or(0.0), ev.new_price.unwrap_or(0.0)),
                    "PendingCancelled" => format!("reason={}", ev.reason.as_deref().unwrap_or("")),
                    "PendingFilled" => format!("{} fill={:.4}", side, ev.fill_price.unwrap_or(0.0)),
                    "PositionOpened" => format!("{} entry={:.4} SL={:.4}", side, ev.price.unwrap_or(0.0), ev.stop_loss.unwrap_or(0.0)),
                    "StopLossHit" => format!("exit={:.4} pnl={:.2}", ev.fill_price.unwrap_or(0.0), ev.pnl.unwrap_or(0.0)),
                    "TakeProfitHit" => format!("exit={:.4} pnl={:.2}", ev.fill_price.unwrap_or(0.0), ev.pnl.unwrap_or(0.0)),
                    "PositionClosed" => format!("exit={:.4} reason={}", ev.fill_price.unwrap_or(0.0), ev.reason.as_deref().unwrap_or("")),
                    "TrailingAdjusted" => format!("{} {:.4}→{:.4} type={}", side, ev.old_sl.unwrap_or(0.0), ev.new_sl.unwrap_or(0.0), ev.trail_type.as_deref().unwrap_or("")),
                    "StrategyIntent" => format!("{} price={:.4} reason={}", side, ev.price.unwrap_or(0.0), ev.intent_reason.as_deref().unwrap_or("")),
                    _ => format!("{:?}", ev.event_type),
                };
                println!("  [{:>20}] {}", ev.event_type, detail);
            }
        }

        // Prompt
        print!("\ntick[{}] (n=next, p=prev, q=quit, N=tick#): ", current);
        io::stdout().flush()?;

        let mut input = String::new();
        reader.read_line(&mut input)?;
        let input = input.trim();

        match input {
            "n" | "" => {
                if current < max_tick {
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
                    current = n.min(max_tick);
                    if n > 0 { current = n; }
                }
            }
        }
    }

    Ok(())
}
