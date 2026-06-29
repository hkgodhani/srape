use anyhow::{Context, Result};
use duckdb::{params, Connection};
use std::path::Path;
use tracing::info;

use crate::schema;

/// Open (or create) the DuckDB database and ensure schema exists.
pub fn open_database(db_path: &Path) -> Result<Connection> {
    let conn = Connection::open(db_path)
        .with_context(|| format!("Failed to open DuckDB at {}", db_path.display()))?;
    conn.execute_batch("SET memory_limit='4GB'; SET threads=2; SET preserve_insertion_order=false;")
        .context("Failed to set DuckDB config")?;
    schema::create_schema(&conn)?;
    Ok(conn)
}

/// Ingest a single Parquet file into the ticks table.
/// Returns number of ticks ingested (0 if already ingested).
pub fn ingest_parquet_file(conn: &Connection, file_path: &Path, symbol: &str) -> Result<u64> {
    let fp_str = file_path.to_string_lossy();

    // Check if already ingested
    let already: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM ingest_log WHERE file_path = ?1",
            params![fp_str.as_ref()],
            |row| row.get(0),
        )
        .unwrap_or(0);

    if already > 0 {
        info!("  SKIP {} — already ingested", file_path.file_name().unwrap_or_default().to_string_lossy());
        return Ok(0);
    }

    // Insert ticks from Parquet
    let sql = format!(
        "INSERT INTO ticks (time, ask, bid, symbol)
         SELECT time, ask, bid, '{}'
         FROM read_parquet('{}')",
        symbol,
        fp_str.replace('\'', "''")
    );
    conn.execute(&sql, []).context("Failed to insert ticks from Parquet")?;

    // Count ingested ticks for this file
    let count_sql = format!(
        "SELECT COUNT(*) FROM ticks WHERE time >= (SELECT MIN(time) FROM read_parquet('{}'))
         AND time <= (SELECT MAX(time) FROM read_parquet('{}'))",
        fp_str.replace('\'', "''"),
        fp_str.replace('\'', "''")
    );
    let num_ticks: i64 = conn
        .query_row(&count_sql, [], |row| row.get(0))
        .context("Failed to count ingested ticks")?;

    // Parse year/month from path: .../YYYY/MM/file.parquet
    let parts: Vec<&str> = fp_str.split('/').collect();
    let len = parts.len();
    let year: i32 = parts.get(len.wrapping_sub(3)).and_then(|s| s.parse().ok()).unwrap_or(0);
    let month: i32 = parts.get(len.wrapping_sub(2)).and_then(|s| s.parse().ok()).unwrap_or(0);

    conn.execute(
        "INSERT INTO ingest_log (file_path, symbol, year, month, num_ticks)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![fp_str.as_ref(), symbol, year, month, num_ticks],
    )?;

    info!(
        "  {}: {} ticks",
        file_path.file_name().unwrap_or_default().to_string_lossy(),
        num_ticks
    );

    Ok(num_ticks as u64)
}

/// Ingest all Parquet files from a directory into DuckDB.
pub fn ingest_directory(conn: &Connection, base_dir: &Path, symbol: &str) -> Result<(u64, usize)> {
    let files = crate::ingest::find_tick_files(base_dir)?;
    let total = files.len();
    info!("Found {} Parquet files to ingest", total);

    let mut total_ticks = 0u64;
    for (i, file) in files.iter().enumerate() {
        let pct = (i + 1) as f64 / total as f64 * 100.0;
        print!("[{}/{} ({:.1}%)] ", i + 1, total, pct);
        let ticks = ingest_parquet_file(conn, file, symbol)?;
        total_ticks += ticks;
    }

    Ok((total_ticks, total))
}

fn row_to_tick(row: &duckdb::Row) -> duckdb::Result<srape_core::Tick> {
    let time: chrono::DateTime<chrono::Utc> = row.get(0)?;
    // Parquet columns are named "ask","bid" but values are inverted (ask < bid)
    let bid: f64 = row.get(1)?;
    let ask: f64 = row.get(2)?;
    Ok(srape_core::Tick::new(time, ask, bid))
}

/// Query ticks for a symbol within an optional time range.
/// Stream ticks from DuckDB into a caller-provided closure, avoiding Vec allocation.
pub fn for_each_tick(
    conn: &Connection,
    symbol: &str,
    start: Option<chrono::DateTime<chrono::Utc>>,
    end: Option<chrono::DateTime<chrono::Utc>>,
    mut f: impl FnMut(srape_core::Tick),
) -> Result<u64> {
    use duckdb::params_from_iter;

    let mut sql = String::from("SELECT time, ask, bid FROM ticks WHERE symbol = ?1");
    let mut param_idx = 2i32;
    if start.is_some() {
        sql.push_str(&format!(" AND time >= ?{}", param_idx));
        param_idx += 1;
    }
    if end.is_some() {
        sql.push_str(&format!(" AND time <= ?{}", param_idx));
    }
    sql.push_str(" ORDER BY time");

    let mut stmt = conn.prepare(&sql)?;

    let mut params: Vec<Box<dyn duckdb::types::ToSql>> = Vec::new();
    params.push(Box::new(symbol.to_string()));
    if let Some(s) = start {
        params.push(Box::new(s.to_rfc3339()));
    }
    if let Some(e) = end {
        params.push(Box::new(e.to_rfc3339()));
    }

    let rows = stmt.query_map(params_from_iter(params.iter()), row_to_tick)?;
    let mut count = 0u64;
    for row in rows {
        let tick = row?;
        f(tick);
        count += 1;
    }
    Ok(count)
}

pub fn query_ticks(
    conn: &Connection,
    symbol: &str,
    start: Option<chrono::DateTime<chrono::Utc>>,
    end: Option<chrono::DateTime<chrono::Utc>>,
) -> Result<Vec<srape_core::Tick>> {
    use duckdb::params_from_iter;

    let mut sql = String::from(
        "SELECT time, ask, bid FROM ticks WHERE symbol = ?1"
    );
    let mut param_idx = 2i32;
    if start.is_some() {
        sql.push_str(&format!(" AND time >= ?{}", param_idx));
        param_idx += 1;
    }
    if end.is_some() {
        sql.push_str(&format!(" AND time <= ?{}", param_idx));
    }
    sql.push_str(" ORDER BY time");

    let mut stmt = conn.prepare(&sql)?;

    let mut params: Vec<Box<dyn duckdb::types::ToSql>> = Vec::new();
    params.push(Box::new(symbol.to_string()));
    if let Some(s) = start {
        params.push(Box::new(s.to_rfc3339()));
    }
    if let Some(e) = end {
        params.push(Box::new(e.to_rfc3339()));
    }

    let rows = stmt.query_map(params_from_iter(params.iter()), row_to_tick)?;

    let mut ticks = Vec::new();
    for row in rows {
        ticks.push(row?);
    }

    Ok(ticks)
}

/// Stream ticks from DuckDB directly to a CSV file without loading all into memory.
pub fn export_ticks_csv(
    conn: &Connection,
    symbol: &str,
    start: Option<chrono::DateTime<chrono::Utc>>,
    end: Option<chrono::DateTime<chrono::Utc>>,
    path: &std::path::Path,
) -> Result<u64> {
    use duckdb::params_from_iter;
    use std::io::Write;

    let mut sql = String::from(
        "SELECT time, ask, bid FROM ticks WHERE symbol = ?1"
    );
    let mut param_idx = 2i32;
    if start.is_some() {
        sql.push_str(&format!(" AND time >= ?{}", param_idx));
        param_idx += 1;
    }
    if end.is_some() {
        sql.push_str(&format!(" AND time <= ?{}", param_idx));
    }
    sql.push_str(" ORDER BY time");

    let mut stmt = conn.prepare(&sql)?;

    let mut params: Vec<Box<dyn duckdb::types::ToSql>> = Vec::new();
    params.push(Box::new(symbol.to_string()));
    if let Some(s) = start {
        params.push(Box::new(s.to_rfc3339()));
    }
    if let Some(e) = end {
        params.push(Box::new(e.to_rfc3339()));
    }

    let rows = stmt.query_map(params_from_iter(params.iter()), |row| {
        let time: chrono::DateTime<chrono::Utc> = row.get(0)?;
        let bid: f64 = row.get(1)?;
        let ask: f64 = row.get(2)?;
        Ok((time, ask, bid))
    })?;

    let mut file = std::fs::File::create(path)
        .with_context(|| format!("Failed to create {}", path.display()))?;
    writeln!(file, "time,ask,bid")?;

    let mut count = 0u64;
    for row in rows {
        let (time, ask, bid) = row?;
        writeln!(file, "{},{:.2},{:.2}", time.to_rfc3339(), ask, bid)?;
        count += 1;
    }

    info!("Exported {} ticks to {}", count, path.display());
    Ok(count)
}

/// Get summary of ingested data.
pub fn get_ingest_summary(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT CAST(year AS VARCHAR), COUNT(*), SUM(num_ticks)
         FROM ingest_log GROUP BY year ORDER BY year",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;

    for row in rows {
        let (year, files, ticks) = row?;
        println!("{}: {} files, {} ticks", year, files, ticks);
    }

    let (total_files, total_ticks): (i64, Option<i64>) = conn
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(num_ticks), 0) FROM ingest_log",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
    println!("Total: {} files, {} ticks", total_files, total_ticks.unwrap_or(0));

    Ok(())
}
