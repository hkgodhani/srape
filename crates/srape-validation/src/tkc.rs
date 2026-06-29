use std::path::Path;

use anyhow::{bail, Context, Result};
use chrono::{NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};

use srape_core::Tick;

/// A single tick extracted from a .tkc file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TkcTick {
    pub time: chrono::DateTime<Utc>,
    pub bid: f64,
    pub ask: f64,
    pub volume: f64,
    pub flags: u32,
}

/// Parsed .tkc file header
#[derive(Debug)]
struct TkcHeader {
    magic: [u8; 4],
    version: u32,
    symbol: String,
    digits: u32,
    count_total: u32,
    compression: u32,
    _unknown: Vec<u8>,
}

/// Daily record within the .tkc index
#[derive(Debug)]
struct DailyRecord {
    date: u32,         // YYYYMMDD
    offset: u64,       // byte offset in file
    length: u32,       // compressed block length
    tick_count: u32,   // number of ticks in block
}

/// Parser for MT5 tick cache (.tkc) files
///
/// The .tkc format stores tick data for the MT5 Strategy Tester.
/// Structure:
///   - Header (128 bytes): magic, version, symbol, digits, etc.
///   - Index: array of DailyRecord (12 bytes each), terminated by zeros
///   - Data blocks: zlib-compressed tick arrays
///
/// Each decompressed block contains:
///   - For version >= 2: arrays of time_msc(u64), bid(f64), ask(f64), volume(f64), flags(u32)
///   - For version 1: time_msc(u32), bid(f64), ask(f64), volume(f64), flags(u32)
pub fn parse_tkc(path: &Path) -> Result<Vec<TkcTick>> {
    let data = std::fs::read(path)
        .with_context(|| format!("Failed to read {}", path.display()))?;

    if data.len() < 128 {
        bail!("File too small: {} bytes", data.len());
    }

    // Parse header (first 128 bytes)
    let magic: [u8; 4] = data[0..4].try_into().unwrap();
    if &magic != b"TKC0" && &magic != b"TKC\x00" {
        bail!("Not a TKC file (magic: {:02x?})", magic);
    }

    let version = u32::from_le_bytes(data[4..8].try_into().unwrap());
    let symbol = String::from_utf8_lossy(&data[8..20]).trim_end_matches('\0').to_string();
    let digits = u32::from_le_bytes(data[20..24].try_into().unwrap());
    let count_total = u32::from_le_bytes(data[24..28].try_into().unwrap());
    let compression = u32::from_le_bytes(data[28..32].try_into().unwrap());

    // Parse header tail (rest depends on version)
    // Version 1: next fields at offsets...
    // We'll extract daily records starting after the header
    let header_size: usize = match version {
        0 | 1 => 64,
        2 => 128,
        _ => 128,
    };

    if data.len() <= header_size {
        bail!("File too small for header + index: {} bytes", data.len());
    }

    let header = TkcHeader {
        magic,
        version,
        symbol,
        digits,
        count_total,
        compression,
        _unknown: data[32..header_size.min(data.len())].to_vec(),
    };

    eprintln!("TKC header:");
    eprintln!("  magic:      {:02x?}", &header.magic[..]);
    eprintln!("  version:    {}", header.version);
    eprintln!("  symbol:     {}", header.symbol);
    eprintln!("  digits:     {}", header.digits);
    eprintln!("  total:      {}", header.count_total);
    eprintln!("  compression: {}", header.compression);

    // Parse daily index records starting at header_size
    // Each record: date(u32) + offset(u64) + length(u32) + tick_count(u32) = 20 bytes
    // Index ends with a zero record (date=0, offset=0, length=0, count=0)
    let mut records: Vec<DailyRecord> = Vec::new();
    let mut pos = header_size;

    while pos + 20 <= data.len() {
        let date = u32::from_le_bytes(data[pos..pos+4].try_into().unwrap());
        let offset = u64::from_le_bytes(data[pos+4..pos+12].try_into().unwrap());
        let length = u32::from_le_bytes(data[pos+12..pos+16].try_into().unwrap());
        let tick_count = u32::from_le_bytes(data[pos+16..pos+20].try_into().unwrap());

        if date == 0 && offset == 0 && length == 0 {
            break;
        }

        // Sanity check
        if date < 20000101 || date > 21000101 {
            break;
        }

        records.push(DailyRecord { date, offset, length, tick_count });
        pos += 20;
    }

    eprintln!("Daily records: {}", records.len());
    for rec in &records {
        let d = rec.date;
        let date_str = format!("{:04}-{:02}-{:02}", d / 10000, (d / 100) % 100, d % 100);
        eprintln!("  {}: offset={} len={} ticks={}", date_str, rec.offset, rec.length, rec.tick_count);
    }

    // Verify total matches
    let indexed_total: u32 = records.iter().map(|r| r.tick_count).sum();
    if header.count_total > 0 && header.count_total != indexed_total {
        eprintln!("WARNING: header total={} but index sum={}", header.count_total, indexed_total);
    }

    // Decompress and parse each daily block
    let mut all_ticks: Vec<TkcTick> = Vec::new();

    for rec in &records {
        let block_start = rec.offset as usize;
        let block_end = block_start + rec.length as usize;

        if block_end > data.len() {
            eprintln!("WARNING: block at offset {} goes past file end ({} > {})", rec.offset, block_end, data.len());
            continue;
        }

        let compressed = &data[block_start..block_end];

        // Decompress (zlib, or none depending on version/compression flag)
        let decompressed: Vec<u8> = if compressed.len() > 2 && compressed[0] == 0x78 {
            // Looks like zlib (common for .tkc)
            use std::io::Read;
            let mut decoder = flate2::read::ZlibDecoder::new(compressed);
            let mut buf = Vec::new();
            decoder.read_to_end(&mut buf)?;
            buf
        } else {
            // Uncompressed
            compressed.to_vec()
        };

        // Parse ticks from decompressed buffer
        // Format (version >= 2): time_msc(u64) * N + bid(f64) * N + ask(f64) * N + volume(f64) * N + flags(u32) * N
        // Format (version 1): time_msc(u32) * N + bid(f64) * N + ask(f64) * N + volume(f64) * N + flags(u32) * N
        let record_size: usize = match header.version {
            0 | 1 => 4 + 8 + 8 + 8 + 4,  // = 32
            _ => 8 + 8 + 8 + 8 + 4,       // = 36
        };

        let tick_count = rec.tick_count as usize;
        let expected_size = tick_count * record_size;

        if decompressed.len() < expected_size {
            eprintln!("WARNING: block for {}: expected {} bytes, got {}",
                rec.date, expected_size, decompressed.len());
            // Try parsing with available data
        }

        let date_naive = NaiveDate::parse_from_str(
            &format!("{:04}-{:02}-{:02}", rec.date / 10000, (rec.date / 100) % 100, rec.date % 100),
            "%Y-%m-%d"
        ).unwrap();

        let actual_ticks = decompressed.len() / record_size;
        let time_field_size: usize = match header.version {
            0 | 1 => 4,
            _ => 8,
        };

        for i in 0..actual_ticks {
            let base = i * record_size;

            let time_msc: u64 = if time_field_size == 4 {
                u32::from_le_bytes(decompressed[base..base+4].try_into().unwrap()) as u64
            } else {
                u64::from_le_bytes(decompressed[base..base+8].try_into().unwrap())
            };

            let bid = f64::from_le_bytes(decompressed[base+time_field_size..base+time_field_size+8].try_into().unwrap());
            let ask = f64::from_le_bytes(decompressed[base+time_field_size+8..base+time_field_size+16].try_into().unwrap());
            let volume = f64::from_le_bytes(decompressed[base+time_field_size+16..base+time_field_size+24].try_into().unwrap());
            let flags = u32::from_le_bytes(decompressed[base+time_field_size+24..base+time_field_size+28].try_into().unwrap());

            // time_msc is milliseconds since midnight
            let secs = time_msc / 1000;
            let millis = (time_msc % 1000) as u32;
            let dt = date_naive.and_hms_opt(
                (secs / 3600) as u32,
                ((secs % 3600) / 60) as u32,
                (secs % 60) as u32,
            ).unwrap();
            let dt = NaiveDateTime::new(date_naive, dt.time())
                .and_utc();
            let dt = dt + chrono::Duration::milliseconds(millis as i64);

            all_ticks.push(TkcTick {
                time: dt,
                bid,
                ask,
                volume,
                flags,
            });
        }

        eprintln!("  Parsed {} ticks from {}", actual_ticks,
            format!("{:04}-{:02}-{:02}", rec.date / 10000, (rec.date / 100) % 100, rec.date % 100));
    }

    all_ticks.sort_by_key(|t| t.time);
    Ok(all_ticks)
}

/// Convert TkcTick to srape_core::Tick for use with the comparator
pub fn to_tick(t: &TkcTick) -> Tick {
    Tick::new(t.time, t.ask, t.bid)
}

/// Export parsed .tkc ticks to CSV
pub fn export_to_csv(ticks: &[TkcTick], path: &Path) -> Result<()> {
    let mut wtr = csv::Writer::from_path(path)
        .with_context(|| format!("Failed to create CSV at {}", path.display()))?;
    wtr.write_record(["time", "ask", "bid", "volume", "flags"])
        .context("Failed to write CSV header")?;
    for t in ticks {
        wtr.write_record([
            t.time.format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
            format!("{:.6}", t.ask),
            format!("{:.6}", t.bid),
            format!("{:.2}", t.volume),
            t.flags.to_string(),
        ]).context("Failed to write tick record")?;
    }
    wtr.flush()?;
    Ok(())
}
