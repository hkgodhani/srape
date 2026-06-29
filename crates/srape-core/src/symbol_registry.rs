use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result};

use crate::instrument::Instrument;

fn builtin_registry() -> HashMap<String, Instrument> {
    let mut m = HashMap::new();
    m.insert("XAUUSD".into(), Instrument::xauusd());
    m
}

pub struct SymbolRegistry {
    instruments: HashMap<String, Instrument>,
}

impl SymbolRegistry {
    pub fn new() -> Self {
        Self {
            instruments: builtin_registry(),
        }
    }

    pub fn from_toml<P: AsRef<Path>>(path: P) -> Result<Self> {
        let content = std::fs::read_to_string(path.as_ref())
            .with_context(|| format!("failed to read {}", path.as_ref().display()))?;
        let instruments: HashMap<String, Instrument> = toml::from_str(&content)?;
        Ok(Self { instruments })
    }

    pub fn resolve(&self, symbol: &str) -> Option<&Instrument> {
        self.instruments.get(symbol)
    }

    pub fn register(&mut self, instrument: Instrument) {
        self.instruments.insert(instrument.symbol.clone(), instrument);
    }

    pub fn symbols(&self) -> impl Iterator<Item = &String> {
        self.instruments.keys()
    }
}

impl Default for SymbolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_xauusd() {
        let reg = SymbolRegistry::new();
        let xau = reg.resolve("XAUUSD").unwrap();
        assert_eq!(xau.contract_size, 100.0);
        assert_eq!(xau.tick_size, 0.01);
        assert_eq!(xau.point, 0.01);
    }

    #[test]
    fn test_pnl_xauusd_long() {
        let xau = Instrument::xauusd();
        let pnl = xau.pnl(crate::order::OrderSide::Buy, 2350.0, 2351.0, 0.01);
        assert!((pnl - 1.0).abs() < 1e-10);
    }

    #[test]
    fn test_pnl_xauusd_short() {
        let xau = Instrument::xauusd();
        let pnl = xau.pnl(crate::order::OrderSide::Sell, 2350.0, 2349.0, 0.01);
        assert!((pnl - 1.0).abs() < 1e-10);
    }
}
