use std::path::PathBuf;

use clap::Args;

use srape_validation::ticks::TickComparator;

#[derive(Args)]
pub struct CompareTicksArgs {
    #[arg(long, help = "Reference CSV file (e.g. Exnes web download)")]
    pub reference: PathBuf,
    #[arg(long, help = "Candidate CSV file (e.g. MT5 export)")]
    pub candidate: PathBuf,
    #[arg(long, default_value_t = 0, help = "Timezone offset for candidate file in minutes (e.g. 330 for UTC+5:30)")]
    pub candidate_offset: i32,
    #[arg(long, default_value_t = 0.01, help = "Point value for pip calculations")]
    pub point: f64,
    #[arg(long, help = "Export mismatched ticks to CSV")]
    pub export: Option<PathBuf>,
}

pub fn run_compare_ticks(args: &CompareTicksArgs) -> anyhow::Result<()> {
    eprintln!("Loading reference ticks from {}", args.reference.display());
    let source = TickComparator::load_from_csv(&args.reference)?;
    eprintln!("  {} ticks loaded", source.len());

    eprintln!("Loading candidate ticks from {} (offset={}min)", args.candidate.display(), args.candidate_offset);
    let target = if args.candidate_offset != 0 {
        TickComparator::load_from_csv_with_offset(&args.candidate, args.candidate_offset)?
    } else {
        TickComparator::load_from_csv(&args.candidate)?
    };
    eprintln!("  {} ticks loaded", target.len());

    eprintln!("Comparing...");
    let stats = TickComparator::compare_detailed(&source, &target, args.point);

    // Print report
    println!("\n=== Tick Comparison Report ===");
    println!("{:-<80}", "");
    println!("Reference:  {} ({})", args.reference.display(), stats.source_time_range.map(|(s,e)| format!("{} to {}", s, e)).unwrap_or_default());
    println!("Candidate:  {} ({})", args.candidate.display(), stats.target_time_range.map(|(s,e)| format!("{} to {}", s, e)).unwrap_or_default());
    println!("Point:      {:.4}", args.point);
    println!("{:-<80}", "");

    println!("\n--- Counts ---");
    println!("Reference ticks:  {}", stats.source_count);
    println!("Candidate ticks:  {}", stats.target_count);
    println!("Matched (≤1ms):   {} ({:.1}%)", stats.matched, if stats.source_count > 0 { 100.0 * stats.matched as f64 / stats.source_count.max(1) as f64 } else { 0.0 });
    println!("Exact match:      {} ({:.1}%)", stats.exact_match_count, if stats.matched > 0 { 100.0 * stats.exact_match_count as f64 / stats.matched.max(1) as f64 } else { 0.0 });
    println!("Missing (ref):    {}", stats.missing.len());
    println!("Extra (cand):     {}", stats.extra.len());
    println!("Duplicates:       {}", stats.duplicates);

    println!("\n--- Price Correlation ---");
    println!("Bid correlation:  {:.6}", stats.bid_correlation);
    println!("Ask correlation:  {:.6}", stats.ask_correlation);

    let print_diff = |label: &str, d: &srape_validation::ticks::PriceDiffStats| {
        println!("\n--- {} ---", label);
        println!("  count:     {}", d.within_1pip + d.within_5pip + /* rough */ 0);
        println!("  mean:      {:.6}", d.mean);
        println!("  median:    {:.6}", d.median);
        println!("  std:       {:.6}", d.std);
        println!("  min:       {:.6}", d.min);
        println!("  max:       {:.6}", d.max);
        println!("  p50:       {:.6}", d.p50);
        println!("  p95:       {:.6}", d.p95);
        println!("  p99:       {:.6}", d.p99);
        println!("  ≤1 pip:    {} ({:.1}%)", d.within_1pip, if d.within_1pip + d.within_5pip + d.within_10pip + d.within_50pip > 0 { 100.0 * d.within_1pip as f64 / (d.within_1pip + d.within_5pip + d.within_10pip + d.within_50pip).max(1) as f64 } else { 0.0 });
        println!("  ≤5 pips:   {} ({:.1}%)", d.within_5pip, if d.within_1pip + d.within_5pip > 0 { 100.0 * d.within_5pip as f64 / (d.within_1pip + d.within_5pip).max(1) as f64 } else { 0.0 });
        println!("  ≤10 pips:  {}", d.within_10pip);
        println!("  ≤50 pips:  {}", d.within_50pip);
    };

    print_diff("Bid differences (abs)", &stats.bid_diff_stats);
    print_diff("Ask differences (abs)", &stats.ask_diff_stats);

    println!("\n{:-<80}", "");

    // Identify timing gaps
    println!("\n--- Timing Analysis ---");
    if !stats.missing.is_empty() {
        println!("First 5 missing ticks (in reference, not in candidate):");
        for t in stats.missing.iter().take(5) {
            println!("  {} ask={:.4} bid={:.4}", t.time.format("%H:%M:%S%.3f"), t.ask, t.bid);
        }
    }
    if !stats.extra.is_empty() {
        println!("First 5 extra ticks (in candidate, not in reference):");
        for t in stats.extra.iter().take(5) {
            println!("  {} ask={:.4} bid={:.4}", t.time.format("%H:%M:%S%.3f"), t.ask, t.bid);
        }
    }

    // Export mismatched if requested
    if let Some(export_path) = &args.export {
        eprintln!("\nExporting mismatched ticks to {}", export_path.display());
        let mut wtr = csv::Writer::from_path(export_path)
            .map_err(|e| anyhow::anyhow!("Failed to create CSV: {}", e))?;
        wtr.write_record(["time", "ask", "bid", "type"])
            .map_err(|e| anyhow::anyhow!("Failed to write header: {}", e))?;
        for t in &stats.missing {
            wtr.write_record([t.time.to_rfc3339(), t.ask.to_string(), t.bid.to_string(), "missing".into()])
                .map_err(|e| anyhow::anyhow!("Failed to write record: {}", e))?;
        }
        for t in &stats.extra {
            wtr.write_record([t.time.to_rfc3339(), t.ask.to_string(), t.bid.to_string(), "extra".into()])
                .map_err(|e| anyhow::anyhow!("Failed to write record: {}", e))?;
        }
        wtr.flush().map_err(|e| anyhow::anyhow!("Failed to flush: {}", e))?;
        eprintln!("Done.");
    }

    Ok(())
}
