use anyhow::Result;
use std::path::{Path, PathBuf};

/// Walk a directory tree and return all Parquet tick files.
/// Expected structure: {base}/{year}/{month}/*.parquet
pub fn find_tick_files(base_dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();

    let mut years: Vec<_> = std::fs::read_dir(base_dir)?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .collect();
    years.sort();

    for year_path in &years {
        let mut months: Vec<_> = std::fs::read_dir(year_path)?
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.path())
            .collect();
        months.sort();

        for month_path in &months {
            let mut month_files: Vec<PathBuf> = std::fs::read_dir(month_path)?
                .filter_map(|e| e.ok())
                .filter(|e| e.path().extension().map(|ext| ext == "parquet").unwrap_or(false))
                .map(|e| e.path())
                .collect();
            month_files.sort();
            files.extend(month_files);
        }
    }

    Ok(files)
}

/// Extract (year, month) from a path like .../2025/01/file.parquet
pub fn parse_year_month(path: &Path) -> Option<(i32, i32)> {
    let binding = path.to_string_lossy();
    let parts: Vec<&str> = binding.split('/').collect();
    let year = parts.get(parts.len().wrapping_sub(3))?.parse().ok()?;
    let month = parts.get(parts.len().wrapping_sub(2))?.parse().ok()?;
    Some((year, month))
}

/// Summarize tick files by year
pub fn summarize_files(files: &[PathBuf]) -> Result<()> {
    use std::collections::BTreeMap;

    let mut by_year: BTreeMap<i32, (usize, u64)> = BTreeMap::new();

    for f in files {
        if let Some((year, _)) = parse_year_month(f) {
            let size = f.metadata().ok().map(|m| m.len()).unwrap_or(0);
            let entry = by_year.entry(year).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += size;
        }
    }

    let total_files: usize = by_year.values().map(|(c, _)| c).sum();
    let total_size: u64 = by_year.values().map(|(_, s)| s).sum();

    println!("{:<6} {:>8} {:>12}", "Year", "Files", "Size");
    println!("{}", "-".repeat(30));
    for (year, (count, size)) in &by_year {
        println!("{:<6} {:>8} {:>9.1} MB", year, count, *size as f64 / 1_048_576.0);
    }
    println!("{}", "-".repeat(30));
    println!("{:<6} {:>8} {:>9.1} MB", "TOTAL", total_files, total_size as f64 / 1_048_576.0);

    Ok(())
}
