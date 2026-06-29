use std::path::PathBuf;

use chrono::{DateTime, NaiveDateTime, Utc};
use clap::Args;

use srape_execution::SerializableEvent;
use srape_validation::trades::mt5_report::{parse_mt5_time, Mt5Trade, Mt5Report};

#[derive(Args)]
pub struct CompareEventsArgs {
    #[arg(long, help = "MT5 HTML report (UTF-8)")]
    pub mt5_report: PathBuf,
    #[arg(long, help = "Rust events JSON from export-events")]
    pub events: PathBuf,
    #[arg(long, default_value = "07:15:30")]
    pub window_start: String,
    #[arg(long, default_value = "07:17:00")]
    pub window_end: String,
    #[arg(long, default_value = "2026-01-02")]
    pub day: String,
}

fn parse_hms(s: &str, day: &str) -> Option<chrono::DateTime<Utc>> {
    let dt = format!("{} {}", day, s);
    NaiveDateTime::parse_from_str(&dt, "%Y-%m-%d %H:%M:%S").ok()
        .map(|n| DateTime::<Utc>::from_naive_utc_and_offset(n, Utc))
}

fn format_time(dt: &DateTime<Utc>) -> String {
    dt.format("%H:%M:%S%.3f").to_string()
}

fn mt5_order_time(t: &Mt5Trade) -> Option<chrono::DateTime<Utc>> {
    parse_mt5_time(&t.open_time)
}

fn mt5_close_time(t: &Mt5Trade) -> Option<chrono::DateTime<Utc>> {
    parse_mt5_time(&t.close_time)
}

/// A timeline event that can come from either MT5 or Rust
#[derive(Debug)]
enum TimelineSource {
    Mt5Order { trade: Mt5Trade, event_type: String, event_time: chrono::DateTime<Utc> },
    RustEvent { event: SerializableEvent },
}

pub fn run_compare_events(args: &CompareEventsArgs) -> anyhow::Result<()> {
    let window_start = parse_hms(&args.window_start, &args.day)
        .ok_or_else(|| anyhow::anyhow!("Invalid window start: {}", args.window_start))?;
    let window_end = parse_hms(&args.window_end, &args.day)
        .ok_or_else(|| anyhow::anyhow!("Invalid window end: {}", args.window_end))?;

    // 1. Load MT5 report, filter orders in window
    eprintln!("Loading MT5 report...");
    let report = Mt5Report::from_html(&args.mt5_report)?;

    let mut timeline: Vec<TimelineSource> = Vec::new();

    // MT5 orders: creation time (open) and fill/close time
    for t in &report.trades {
        if let Some(ot) = mt5_order_time(t) {
            if ot >= window_start && ot <= window_end {
                timeline.push(TimelineSource::Mt5Order {
                    trade: t.clone(),
                    event_type: "ORDER_CREATED".into(),
                    event_time: ot,
                });
            }
        }
        if let Some(ct) = mt5_close_time(t) {
            if ct >= window_start && ct <= window_end {
                timeline.push(TimelineSource::Mt5Order {
                    trade: t.clone(),
                    event_type: "ORDER_FILLED".into(),
                    event_time: ct,
                });
            }
        }
    }

    // 2. Load Rust events, filter in window
    eprintln!("Loading Rust events...");
    let json_str = std::fs::read_to_string(&args.events)?;
    let all_events: Vec<SerializableEvent> = serde_json::from_str(&json_str)?;

    // Only keep interesting event types (skip Tick and StrategyIntent for readability)
    let keep_types = ["PendingCreated", "PendingModified", "PendingCancelled",
                       "PendingFilled", "StopLossHit", "TakeProfitHit",
                       "PositionClosed"];

    for ev in &all_events {
        if !keep_types.contains(&ev.event_type.as_str()) { continue; }
        // Parse the event time — it's in the "time" field as string
        let et = NaiveDateTime::parse_from_str(&ev.time, "%Y-%m-%d %H:%M:%S%.f")
            .ok()
            .map(|n| DateTime::<Utc>::from_naive_utc_and_offset(n, Utc));
        if let Some(et) = et {
            if et >= window_start && et <= window_end {
                timeline.push(TimelineSource::RustEvent { event: ev.clone() });
            }
        }
    }

    // 3. Sort by event time (MT5 before Rust for same-time events)
    fn get_time(entry: &TimelineSource) -> Option<DateTime<Utc>> {
        match entry {
            TimelineSource::Mt5Order { event_time, .. } => Some(*event_time),
            TimelineSource::RustEvent { event } => parse_event_time(&event.time),
        }
    }

    // Filter out entries with unparseable times, then sort
    let mut sorted: Vec<TimelineSource> = timeline.into_iter()
        .filter(|e| get_time(e).is_some())
        .collect();

    sorted.sort_by(|a, b| {
        let ta = get_time(a).unwrap();
        let tb = get_time(b).unwrap();
        match ta.cmp(&tb) {
            std::cmp::Ordering::Equal => {
                matches!(a, TimelineSource::Mt5Order { .. }).cmp(&matches!(b, TimelineSource::Mt5Order { .. })).reverse()
            }
            other => other,
        }
    });

    // 4. Print timeline
    println!("\n=== Timeline: {} to {} ===", args.window_start, args.window_end);
    println!("{:-<80}", "");
    println!("{:<15} {:<10} {:<12} {:<40}", "Time", "Source", "Event", "Detail");
    println!("{:-<80}", "");

    let mut last_time: Option<DateTime<Utc>> = None;

    for entry in &sorted {
        let (time, source, etype, detail) = match entry {
            TimelineSource::Mt5Order { trade, event_type, event_time } => {
                let src = "MT5".to_string();
                let detail = if event_type == "ORDER_CREATED" {
                    format!("{} {:.4} {}  SL={:.4}  vol={}  order#{}",
                        trade.side, trade.open_price,
                        if trade.side == "buy" { "↑" } else { "↓" },
                        trade.open_price - trade.close_price.abs().signum() * 0.0, // approximate
                        trade.volume, trade.num)
                } else {
                    format!("{} ➔ {:.4}  profit={:+.2}",
                        trade.side, trade.close_price, trade.profit)
                };
                (*event_time, src, event_type.clone(), detail)
            }
            TimelineSource::RustEvent { event } => {
                let src = "Rust".to_string();
                let t = parse_event_time(&event.time).unwrap();
                let mut detail = String::new();

                match event.event_type.as_str() {
                    "PendingCreated" => {
                        detail = format!("{} STOP @ {:.4}  SL={:.4}  vol={}",
                            event.side.as_deref().unwrap_or("?"),
                            event.price.unwrap_or(0.0),
                            event.stop_loss.unwrap_or(0.0),
                            event.volume.unwrap_or(0.0));
                    }
                    "PendingModified" => {
                        detail = format!("{} {:.4} → {:.4}",
                            event.side.as_deref().unwrap_or("?"),
                            event.old_price.unwrap_or(0.0),
                            event.new_price.unwrap_or(0.0));
                    }
                    "PendingCancelled" => {
                        detail = format!("{} reason={}",
                            event.side.as_deref().unwrap_or("?"),
                            event.reason.as_deref().unwrap_or(""));
                    }
                    "PendingFilled" => {
                        detail = format!("{} filled @ {:.4}",
                            event.side.as_deref().unwrap_or("?"),
                            event.fill_price.unwrap_or(0.0));
                    }
                    "StopLossHit" | "TakeProfitHit" => {
                        detail = format!("{} {} @ {:.4}",
                            event.event_type,
                            event.side.as_deref().unwrap_or("?"),
                            event.fill_price.unwrap_or(0.0));
                    }
                    "PositionClosed" => {
                        detail = format!("{} closed @ {:.4} reason={}",
                            event.side.as_deref().unwrap_or("?"),
                            event.fill_price.unwrap_or(0.0),
                            event.reason.as_deref().unwrap_or(""));
                    }
                    _ => {}
                }
                (t, src, event.event_type.clone(), detail)
            }
        };

        // Print time separator if > 500ms gap
        if let Some(lt) = last_time {
            let gap = (time - lt).num_milliseconds();
            if gap > 500 {
                println!("{:-<80}", "");
            }
        }
        last_time = Some(time);

        println!("{:<15} {:<10} {:<12} {}", format_time(&time), source, etype, detail);
    }

    // 5. Summary
    let mt5_count = sorted.iter().filter(|e| matches!(e, TimelineSource::Mt5Order { .. })).count();
    let rust_count = sorted.iter().filter(|e| matches!(e, TimelineSource::RustEvent { .. })).count();
    println!("{:-<80}", "");
    println!("MT5 events: {}  Rust events: {}", mt5_count, rust_count);

    Ok(())
}

fn parse_event_time(s: &str) -> Option<DateTime<Utc>> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f")
        .ok()
        .map(|n| DateTime::<Utc>::from_naive_utc_and_offset(n, Utc))
}
