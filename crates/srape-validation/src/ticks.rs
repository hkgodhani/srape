use std::path::Path;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use srape_core::Tick;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TickCsvRecord {
    pub time: String,
    pub ask: f64,
    pub bid: f64,
}

#[derive(Debug, Default)]
pub struct TickComparisonStats {
    pub source_count: usize,
    pub target_count: usize,
    pub matched: usize,
    pub missing: Vec<Tick>,
    pub extra: Vec<Tick>,
    pub duplicates: usize,
    pub source_time_range: Option<(DateTime<Utc>, DateTime<Utc>)>,
    pub target_time_range: Option<(DateTime<Utc>, DateTime<Utc>)>,
    pub bid_correlation: f64,
    pub ask_correlation: f64,
}

pub struct TickComparator;

impl TickComparator {
    /// Export ticks from DuckDB to CSV file
    pub fn export_to_csv(
        ticks: &[Tick],
        path: &Path,
    ) -> Result<()> {
        let mut wtr = csv::Writer::from_path(path)
            .with_context(|| format!("Failed to create CSV at {}", path.display()))?;
        wtr.write_record(["time", "ask", "bid"])
            .context("Failed to write CSV header")?;
        for t in ticks {
            wtr.write_record([
                t.time.to_rfc3339(),
                t.ask.to_string(),
                t.bid.to_string(),
            ])
            .context("Failed to write tick record")?;
        }
        wtr.flush()?;
        Ok(())
    }

    /// Load ticks from CSV file (format: time,ask,bid)
    pub fn load_from_csv(path: &Path) -> Result<Vec<Tick>> {
        let mut rdr = csv::Reader::from_path(path)
            .with_context(|| format!("Failed to open CSV at {}", path.display()))?;

        let mut ticks = Vec::new();
        for result in rdr.records() {
            let rec = result.context("Failed to read CSV record")?;
            let time: DateTime<Utc> = rec[0].parse()
                .with_context(|| format!("Failed to parse time: '{}'", &rec[0]))?;
            let ask: f64 = rec[1].parse()
                .with_context(|| format!("Failed to parse ask: '{}'", &rec[1]))?;
            let bid: f64 = rec[2].parse()
                .with_context(|| format!("Failed to parse bid: '{}'", &rec[2]))?;
            ticks.push(Tick::new(time, ask, bid));
        }

        // Ensure sorted by time
        ticks.sort_by_key(|t| t.time);
        Ok(ticks)
    }

    fn time_range(ticks: &[Tick]) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
        if ticks.is_empty() {
            return None;
        }
        Some((ticks.first().unwrap().time, ticks.last().unwrap().time))
    }

    fn pearson_correlation(a: &[f64], b: &[f64]) -> f64 {
        let n = a.len();
        if n < 2 {
            return 1.0;
        }
        let mean_a = a.iter().sum::<f64>() / n as f64;
        let mean_b = b.iter().sum::<f64>() / n as f64;

        let mut num = 0.0f64;
        let mut den_a = 0.0f64;
        let mut den_b = 0.0f64;
        for i in 0..n {
            let da = a[i] - mean_a;
            let db = b[i] - mean_b;
            num += da * db;
            den_a += da * da;
            den_b += db * db;
        }
        let den = (den_a * den_b).sqrt();
        if den.abs() < 1e-12 { 1.0 } else { num / den }
    }

    /// Compare two sets of ticks.
    ///
    /// Both must be pre-sorted by time. `source` is the reference (expected),
    /// `target` is the candidate (actual).
    pub fn compare(source: &[Tick], target: &[Tick]) -> TickComparisonStats {
        let source_count = source.len();
        let target_count = target.len();
        let source_time_range = Self::time_range(source);
        let target_time_range = Self::time_range(target);

        // Walk both sorted lists in lockstep, matching within 1ms
        let mut missing = Vec::new();
        let mut extra = Vec::new();
        let mut matched = 0usize;
        let mut duplicates = 0usize;
        let mut matched_bid = Vec::new();
        let mut matched_ask = Vec::new();
        let mut target_bid = Vec::new();

        let mut i = 0; // source index
        let mut j = 0; // target index

        while i < source.len() && j < target.len() {
            let diff_ms = (source[i].time - target[j].time).num_milliseconds().abs();

            if diff_ms <= 1 {
                // Same tick (within 1ms tolerance)
                matched += 1;
                matched_bid.push(source[i].bid);
                matched_ask.push(source[i].ask);
                target_bid.push(target[j].bid);
                i += 1;
                j += 1;

                // Check for duplicate target ticks at this timestamp
                while j < target.len()
                    && (target[j].time - source[i - 1].time).num_milliseconds().abs() <= 1
                {
                    duplicates += 1;
                    j += 1;
                }
            } else if source[i].time < target[j].time {
                // Source tick missing from target
                missing.push(source[i].clone());
                i += 1;
            } else {
                // Target tick not in source
                extra.push(target[j].clone());
                j += 1;
            }
        }

        // Remaining source ticks are all missing
        while i < source.len() {
            missing.push(source[i].clone());
            i += 1;
        }

        // Remaining target ticks are all extra
        while j < target.len() {
            extra.push(target[j].clone());
            j += 1;
        }

        // Correlation of matched ticks' bid/ask
        let bid_correlation = if matched_bid.len() >= 2 {
            Self::pearson_correlation(&matched_bid, &target_bid)
        } else {
            1.0
        };

        // For ask correlation, compare source ask with target ask of matched ticks
        let mut target_ask = Vec::new();
        let mut matched_ask_vec = Vec::new();
        // Re-do correlation on matched ticks (need to reload from the same matched pairs)
        // Actually let's just use what we already collected
        let mut i2 = 0;
        let mut j2 = 0;
        while i2 < source.len() && j2 < target.len() {
            let diff_ms = (source[i2].time - target[j2].time).num_milliseconds().abs();
            if diff_ms <= 1 {
                matched_ask_vec.push(source[i2].ask);
                target_ask.push(target[j2].ask);
                i2 += 1;
                j2 += 1;
                while j2 < target.len()
                    && (target[j2].time - source[i2 - 1].time).num_milliseconds().abs() <= 1
                {
                    j2 += 1;
                }
            } else if source[i2].time < target[j2].time {
                i2 += 1;
            } else {
                j2 += 1;
            }
        }

        let ask_correlation = if matched_ask_vec.len() >= 2 {
            Self::pearson_correlation(&matched_ask_vec, &target_ask)
        } else {
            1.0
        };

        TickComparisonStats {
            source_count,
            target_count,
            matched,
            missing,
            extra,
            duplicates,
            source_time_range,
            target_time_range,
            bid_correlation,
            ask_correlation,
        }
    }
}
