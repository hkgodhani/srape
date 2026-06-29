use anyhow::{Context, Result};
use duckdb::{params, Connection};
use tracing::info;

const TIMEFRAMES: &[(&str, &str, i64)] = &[
    ("1s",  "bars_1s",  1),
    ("5s",  "bars_5s",  5),
    ("15s", "bars_15s", 15),
    ("1m",  "bars_1m",  60),
    ("5m",  "bars_5m",  300),
    ("15m", "bars_15m", 900),
    ("1h",  "bars_1h",  3600),
];

pub fn aggregate_bars(conn: &Connection, timeframe: &str, symbol: &str,
                      start_year: Option<i32>, start_month: Option<u32>,
                      end_year: Option<i32>, end_month: Option<u32>) -> Result<u64> {
    let tf = TIMEFRAMES.iter().find(|(key, _, _)| *key == timeframe)
        .context(format!("Unknown timeframe '{}'. Options: 1s, 5s, 15s, 1m, 5m, 15m, 1h", timeframe))?;

    let table_name = tf.1;
    let bucket_secs = tf.2;

    let (min_time, max_time) = compute_range(conn, symbol, start_year, start_month, end_year, end_month)?;

    if already_aggregated(conn, timeframe, symbol, &min_time, &max_time)? {
        info!("SKIP {} {} — already aggregated", timeframe, min_time);
        return Ok(0);
    }

    info!("Aggregating {} bars {} to {} for {}", timeframe, min_time, max_time, symbol);

    let sql = format!(
        "INSERT INTO {} (time, open, high, low, close, volume, symbol)
         SELECT
             TO_TIMESTAMP(epoch_secs) AS time,
             FIRST(mid ORDER BY ttime) AS open,
             MAX(mid) AS high,
             MIN(mid) AS low,
             LAST(mid ORDER BY ttime) AS close,
             COUNT(*) AS volume,
             symbol
         FROM (
             SELECT
                 FLOOR(EXTRACT(EPOCH FROM time) / {}) * {} AS epoch_secs,
                 (ask + bid) / 2.0 AS mid,
                 time AS ttime,
                 symbol
             FROM ticks
             WHERE symbol = ?1
               AND time >= ?2::TIMESTAMP WITH TIME ZONE
               AND time < ?3::TIMESTAMP WITH TIME ZONE
         ) t
         GROUP BY epoch_secs, symbol
         ORDER BY epoch_secs",
        table_name, bucket_secs, bucket_secs
    );

    conn.execute(&sql, params![symbol, min_time, max_time])
        .with_context(|| format!("Failed to aggregate {} bars", timeframe))?;

    let num_bars: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM {} WHERE time >= ?1::TIMESTAMP WITH TIME ZONE AND time < ?2::TIMESTAMP WITH TIME ZONE", table_name),
        params![min_time, max_time],
        |row| row.get(0),
    )?;

    conn.execute(
        "INSERT INTO bar_log (timeframe, symbol, time_min, time_max, num_bars)
         VALUES (?1, ?2, ?3::TIMESTAMP WITH TIME ZONE, ?4::TIMESTAMP WITH TIME ZONE, ?5)",
        params![timeframe, symbol, min_time, max_time, num_bars],
    )?;

    info!("  {}: {} bars", timeframe, num_bars);
    Ok(num_bars as u64)
}

pub fn aggregate_all_timeframes(conn: &Connection, symbol: &str,
                                start_year: Option<i32>, start_month: Option<u32>,
                                end_year: Option<i32>, end_month: Option<u32>) -> Result<u64> {
    let mut total = 0u64;
    for (tf, _, _) in TIMEFRAMES {
        total += aggregate_bars(conn, tf, symbol, start_year, start_month, end_year, end_month)?;
    }
    Ok(total)
}

fn already_aggregated(conn: &Connection, timeframe: &str, symbol: &str,
                      min_time: &str, max_time: &str) -> Result<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM bar_log WHERE timeframe = ?1 AND symbol = ?2 AND time_min = ?3::TIMESTAMP WITH TIME ZONE AND time_max = ?4::TIMESTAMP WITH TIME ZONE",
        params![timeframe, symbol, min_time, max_time],
        |row| row.get(0),
    ).unwrap_or(0);
    Ok(count > 0)
}

fn compute_range(conn: &Connection, symbol: &str,
                 start_year: Option<i32>, start_month: Option<u32>,
                 end_year: Option<i32>, end_month: Option<u32>) -> Result<(String, String)> {
    match (start_year, start_month, end_year, end_month) {
        (Some(sy), Some(sm), Some(ey), Some(em)) => {
            let min = format!("{:04}-{:02}-01 00:00:00", sy, sm);
            let ey2 = if em == 12 { ey + 1 } else { ey };
            let em2 = if em == 12 { 1 } else { em + 1 };
            let max = format!("{:04}-{:02}-01 00:00:00", ey2, em2);
            Ok((min, max))
        }
        (Some(sy), Some(sm), _, _) => {
            let min = format!("{:04}-{:02}-01 00:00:00", sy, sm);
            let ey2 = if sm == 12 { sy + 1 } else { sy };
            let em2 = if sm == 12 { 1 } else { sm + 1 };
            let max = format!("{:04}-{:02}-01 00:00:00", ey2, em2);
            Ok((min, max))
        }
        _ => {
            let min_time: String = conn.query_row(
                "SELECT COALESCE(MIN(time)::VARCHAR, '1970-01-01 00:00:00') FROM ticks WHERE symbol = ?1",
                params![symbol],
                |row| row.get(0),
            ).unwrap_or_else(|_| "1970-01-01 00:00:00".to_string());

            let max_time: String = conn.query_row(
                "SELECT COALESCE(MAX(time)::VARCHAR, '1970-01-01 00:00:00') FROM ticks WHERE symbol = ?1",
                params![symbol],
                |row| row.get(0),
            ).unwrap_or_else(|_| "1970-01-01 00:00:00".to_string());

            Ok((min_time, max_time))
        }
    }
}
