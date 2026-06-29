use std::path::Path;

use crate::result::BacktestResult;

pub trait ResultSink {
    fn save(&mut self, result: &BacktestResult);
}

pub struct MemoryResultSink {
    pub result: Option<BacktestResult>,
}

impl MemoryResultSink {
    pub fn new() -> Self {
        Self { result: None }
    }
}

impl ResultSink for MemoryResultSink {
    fn save(&mut self, result: &BacktestResult) {
        self.result = Some(result.clone());
    }
}

pub struct CsvResultSink {
    pub trades_path: String,
    pub equity_path: String,
}

impl CsvResultSink {
    pub fn new<P: AsRef<Path>>(dir: P) -> Self {
        let dir = dir.as_ref();
        Self {
            trades_path: dir.join("trades.csv").to_string_lossy().to_string(),
            equity_path: dir.join("equity.csv").to_string_lossy().to_string(),
        }
    }
}

impl ResultSink for CsvResultSink {
    fn save(&mut self, result: &BacktestResult) {
        if let Ok(mut wtr) = csv::Writer::from_path(&self.trades_path) {
            for trade in &result.trades {
                let _ = wtr.serialize(trade);
            }
            let _ = wtr.flush();
        }
        if let Ok(mut wtr) = csv::Writer::from_path(&self.equity_path) {
            for snap in &result.equity {
                let _ = wtr.serialize(snap);
            }
            let _ = wtr.flush();
        }
    }
}
