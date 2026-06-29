use std::path::Path;

use anyhow::{Context, Result};
use chrono::{DateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};

use srape_core::Tick;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TickCsvRecord {
    pub time: String,
    pub ask: f64,
    pub bid: f64,
}

#[derive(Debug, Default, Clone, Serialize)]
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
    /// New detailed stats
    pub exact_match_count: usize,
    pub bid_diff_stats: PriceDiffStats,
    pub ask_diff_stats: PriceDiffStats,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct PriceDiffStats {
    pub mean: f64,
    pub median: f64,
    pub std: f64,
    pub max: f64,
    pub min: f64,
    pub p50: f64,
    pub p95: f64,
    pub p99: f64,
    pub within_1pip: usize,
    pub within_5pip: usize,
    pub within_10pip: usize,
    pub within_50pip: usize,
}

pub struct TickComparator;

impl TickComparator {
    pub fn export_to_csv(ticks: &[Tick], path: &Path) -> Result<()> {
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

        ticks.sort_by_key(|t| t.time);
        Ok(ticks)
    }

    /// Load ticks from CSV and apply a timezone offset to all timestamps.
    /// `offset_minutes`: e.g. +330 for UTC+5:30.
    pub fn load_from_csv_with_offset(path: &Path, offset_minutes: i32) -> Result<Vec<Tick>> {
        let mut ticks = Self::load_from_csv(path)?;
        if offset_minutes != 0 {
            let offset = chrono::Duration::minutes(offset_minutes as i64);
            for t in &mut ticks {
                t.time = t.time + offset;
            }
        }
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

    fn compute_diff_stats(diffs: &[f64], point: f64) -> PriceDiffStats {
        if diffs.is_empty() {
            return PriceDiffStats::default();
        }
        let mut sorted = diffs.to_vec();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());

        let n = sorted.len();
        let mean = sorted.iter().sum::<f64>() / n as f64;
        let median = if n % 2 == 0 {
            (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
        } else {
            sorted[n / 2]
        };
        let variance = sorted.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n as f64;
        let std = variance.sqrt();
        let max = *sorted.last().unwrap_or(&0.0);
        let min = *sorted.first().unwrap_or(&0.0);
        let p50 = sorted[(n as f64 * 0.50) as usize].min(sorted[n - 1]);
        let p95 = sorted[(n as f64 * 0.95) as usize].min(sorted[n - 1]);
        let p99 = sorted[(n as f64 * 0.99) as usize].min(sorted[n - 1]);

        let within_1pip = sorted.iter().filter(|&&d| d <= point).count();
        let within_5pip = sorted.iter().filter(|&&d| d <= 5.0 * point).count();
        let within_10pip = sorted.iter().filter(|&&d| d <= 10.0 * point).count();
        let within_50pip = sorted.iter().filter(|&&d| d <= 50.0 * point).count();

        PriceDiffStats {
            mean, median, std, max, min, p50, p95, p99,
            within_1pip, within_5pip, within_10pip, within_50pip,
        }
    }

    /// Compare two sets of ticks with detailed per-tick difference analysis.
    /// `point`: tick value (e.g. 0.01 for XAUUSDm) for pip calculations.
    pub fn compare_detailed(source: &[Tick], target: &[Tick], point: f64) -> TickComparisonStats {
        let source_count = source.len();
        let target_count = target.len();
        let source_time_range = Self::time_range(source);
        let target_time_range = Self::time_range(target);

        let mut missing = Vec::new();
        let mut extra = Vec::new();
        let mut matched = 0usize;
        let mut duplicates = 0usize;
        let mut exact_match_count = 0usize;
        let mut bid_diffs = Vec::new();
        let mut ask_diffs = Vec::new();

        let mut i = 0;
        let mut j = 0;

        while i < source.len() && j < target.len() {
            let diff_ms = (source[i].time - target[j].time).num_milliseconds().abs();

            if diff_ms <= 1 {
                matched += 1;

                let bid_diff = (source[i].bid - target[j].bid).abs();
                let ask_diff = (source[i].ask - target[j].ask).abs();

                if bid_diff.abs() < 1e-8 && ask_diff.abs() < 1e-8 {
                    exact_match_count += 1;
                }

                bid_diffs.push(bid_diff);
                ask_diffs.push(ask_diff);

                i += 1;
                j += 1;

                while j < target.len()
                    && (target[j].time - source[i - 1].time).num_milliseconds().abs() <= 1
                {
                    duplicates += 1;
                    j += 1;
                }
            } else if source[i].time < target[j].time {
                missing.push(source[i].clone());
                i += 1;
            } else {
                extra.push(target[j].clone());
                j += 1;
            }
        }

        while i < source.len() {
            missing.push(source[i].clone());
            i += 1;
        }
        while j < target.len() {
            extra.push(target[j].clone());
            j += 1;
        }

        let bid_diff_stats = Self::compute_diff_stats(&bid_diffs, point);
        let ask_diff_stats = Self::compute_diff_stats(&ask_diffs, point);

        // Build paired arrays for correlation from the same timestamp matches
        let mut corr_bid_src = Vec::new();
        let mut corr_bid_tgt = Vec::new();
        let mut corr_ask_src = Vec::new();
        let mut corr_ask_tgt = Vec::new();
        let mut ci = 0;
        let mut cj = 0;
        while ci < source.len() && cj < target.len() {
            let d = (source[ci].time - target[cj].time).num_milliseconds().abs();
            if d <= 1 {
                corr_bid_src.push(source[ci].bid);
                corr_bid_tgt.push(target[cj].bid);
                corr_ask_src.push(source[ci].ask);
                corr_ask_tgt.push(target[cj].ask);
                ci += 1;
                cj += 1;
                while cj < target.len() && (target[cj].time - source[ci - 1].time).num_milliseconds().abs() <= 1 {
                    cj += 1;
                }
            } else if source[ci].time < target[cj].time {
                ci += 1;
            } else {
                cj += 1;
            }
        }
        let bid_correlation = if corr_bid_src.len() >= 2 { Self::pearson_correlation(&corr_bid_src, &corr_bid_tgt) } else { 1.0 };
        let ask_correlation = if corr_ask_src.len() >= 2 { Self::pearson_correlation(&corr_ask_src, &corr_ask_tgt) } else { 1.0 };

        TickComparisonStats {
            source_count, target_count, matched, missing, extra, duplicates,
            source_time_range, target_time_range,
            bid_correlation, ask_correlation,
            exact_match_count,
            bid_diff_stats,
            ask_diff_stats,
        }
    }

    /// Legacy compare (keep for backward compatibility)
    pub fn compare(source: &[Tick], target: &[Tick]) -> TickComparisonStats {
        Self::compare_detailed(source, target, 0.01)
    }
}
