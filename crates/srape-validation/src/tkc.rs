use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use srape_core::Tick;

/// Single tick extracted from a .tkc file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TkcTick {
    pub time: chrono::DateTime<chrono::Utc>,
    pub bid: f64,
    pub ask: f64,
    pub volume: f64,
    pub flags: u32,
}

/// Interprets header fields at the given offset
fn u32_le(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset+4].try_into().unwrap_or([0; 4]))
}
fn u64_le(data: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(data[offset..offset+8].try_into().unwrap_or([0; 8]))
}
fn f64_le(data: &[u8], offset: usize) -> f64 {
    let mut buf = [0u8; 8];
    let len = data.len();
    if offset + 8 <= len {
        buf.copy_from_slice(&data[offset..offset+8]);
    }
    f64::from_le_bytes(buf)
}

/// Read a null-terminated UTF-16LE string from the buffer
fn utf16le_str(data: &[u8], offset: usize, max_len: usize) -> String {
    let mut chars = Vec::new();
    for i in (offset..offset + max_len).step_by(2) {
        if i + 1 >= data.len() { break; }
        let code = u16::from_le_bytes([data[i], data[i+1]]);
        if code == 0 { break; }
        chars.push(char::from_u32(code as u32).unwrap_or('?'));
    }
    chars.into_iter().collect()
}

/// Parse .tkc file and extract ticks.
///
/// The format (community reverse-engineered):
/// - Header (~176+ bytes): version(u32), UTF-16LE strings, metadata
/// - B-tree index region
/// - Compressed blocks (zlib or LZ4) containing arrays of MqlTick records
///
/// MqlTick record layout (60 bytes):
///   time:      i64 (8B) — seconds since epoch
///   bid:       f64 (8B)
///   ask:       f64 (8B)
///   last:      f64 (8B)
///   volume:    u64 (8B)
///   time_msc:  i64 (8B) — milliseconds since epoch
///   flags:     u32 (4B)
///   volume_real: f64 (8B)
pub fn parse_tkc(path: &Path) -> Result<Vec<TkcTick>> {
    let data = std::fs::read(path)
        .with_context(|| format!("Failed to read {}", path.display()))?;

    if data.len() < 4 {
        anyhow::bail!("File too small: {} bytes", data.len());
    }

    let version = u32_le(&data, 0);
    eprintln!("TKC version: {}", version);

    // Print header metadata
    let copyright = utf16le_str(&data, 4, 124);
    let ticks_label = utf16le_str(&data, 0x80, 14);
    let symbol = utf16le_str(&data, 0xA0, 14);
    eprintln!("  copyright: {}", copyright);
    eprintln!("  section:   {}", ticks_label);
    eprintln!("  symbol:    {}", symbol);

    // Parse B-tree index records (64-byte pairs starting at 0xE0)
    // Each pair might describe a daily block or tree node
    let mut pos = 0xE0usize;
    let mut day_records: Vec<(u32, u32, u32, u32)> = Vec::new();
    while pos + 64 <= data.len() && pos < 0x89B {
        let tag1 = u32_le(&data, pos + 4);
        let tag2 = u32_le(&data, pos + 8);
        let offset = u32_le(&data, pos + 12);
        let field1 = u32_le(&data, pos + 16);
        let field2 = u32_le(&data, pos + 36);
        let field3 = u32_le(&data, pos + 40);

        // Detect end of index (all zeros)
        if tag1 == 0 && tag2 == 0 && offset == 0 && field1 == 0 {
            break;
        }

        day_records.push((offset, tag1, tag2, field2));
        pos += 64;
    }
    eprintln!("  B-tree records: {}", day_records.len());

    // Try decompressing data section starting at offset 0x89B
    // The zlib block may contain B-tree leaf nodes or indices
    // Actual tick data requires further format analysis
    let compressed_start = 0x89B;
    if compressed_start < data.len() {
        // Try zlib decompression
        let test_block = &data[compressed_start..std::cmp::min(compressed_start + 50000, data.len())];
        let mut decoder = flate2::read::ZlibDecoder::new(test_block);
        let mut buf = Vec::new();
        if decoder.read_to_end(&mut buf).is_ok() && !buf.is_empty() {
            eprintln!("  zlib block at 0x{:x}: {} -> {} bytes (metadata)", compressed_start, test_block.len(), buf.len());

            // Search decompressed data for potential MqlTick-like records
            // Tick data might be in secondary blocks pointed to by this index
            let mut tick_count = 0;
            for i in (0..buf.len().saturating_sub(56)).step_by(8) {
                let bid = f64_le(&buf, i);
                let ask = f64_le(&buf, i + 8);
                if 4000.0 < bid && bid < 5000.0 && 4000.0 < ask && ask < 5000.0 && (ask - bid).abs() < 2.0 {
                    tick_count += 1;
                    if tick_count <= 3 {
                        let time_msc = if i >= 8 { i64::from_le_bytes(buf[i-8..i].try_into().unwrap_or([0; 8])) } else { 0 };
                        let vol = if i + 16 + 8 <= buf.len() { f64_le(&buf, i + 16) } else { 0.0 };
                        eprintln!("    potential tick at buf[{i}]: time_msc={time_msc} bid={bid:.4} ask={ask:.4} vol={vol:.2}");
                    }
                }
            }
            if tick_count == 0 {
                eprintln!("    (no tick data found — metadata/index block)");
            }
        }
    }

    // Notify about unsupported format
    if version > 100 {
        anyhow::bail!(
            "TKC format version {} uses proprietary compression not yet supported.\n\
             Use MT5's 'Save as CSV' to export ticks, then load with compare-ticks tool.\n\
             For details: set --candidate-offset 330 to adjust timezone.",
            version
        );
    }

    // Legacy format: try 60-byte uncompressed records after header
    let mut ticks = Vec::new();
    let header_size: usize = 176;
    pos = header_size;

    while pos + 60 <= data.len() {
        let time_raw = i64::from_le_bytes(data[pos..pos+8].try_into().unwrap());
        let bid = f64_le(&data, pos + 8);
        let ask = f64_le(&data, pos + 16);
        let last = f64_le(&data, pos + 24);
        let volume = u64_le(&data, pos + 32);
        let time_msc = i64::from_le_bytes(data[pos+40..pos+48].try_into().unwrap());
        let flags = u32_le(&data, pos + 48);
        let volume_real = f64_le(&data, pos + 52);

        // Validate: reasonable timestamp
        if time_raw < 1000000000 || time_raw > 2000000000 {
            break;
        }

        use chrono::{DateTime, NaiveDateTime, Utc};
        let dt = DateTime::from_naive_utc_and_offset(
            NaiveDateTime::from_timestamp_opt(time_raw, 0).unwrap_or_default(),
            Utc,
        );

        ticks.push(TkcTick {
            time: dt,
            bid,
            ask,
            volume: volume_real.max(volume as f64),
            flags,
        });
        pos += 60;
    }

    if ticks.is_empty() {
        anyhow::bail!(
            "Could not parse tick data. Version {} format not supported yet.\n\
             Export ticks via MT5: Symbol chart -> right-click -> Save as CSV",
            version
        );
    }

    Ok(ticks)
}

pub fn to_tick(t: &TkcTick) -> Tick {
    Tick::new(t.time, t.ask, t.bid)
}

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
