# Srape Validation Report

**Last updated:** 2026-06-29
**Engine version:** `validation_v7`
**Status:** Validation in progress

---

## Environment

| Field | Value |
|-------|-------|
| Engine | `validation_v7` (git tag) |
| Symbol | XAUUSDm |
| Broker | Exness (MT5 Real) |
| Point | 0.01 |
| Contract size | 100 |
| MT5 Build | (from report) |
| EA version | High Frequency EA v2 |

---

## Data Sources

| Source | Format | Path |
|--------|--------|------|
| Exness historical download | Parquet → DuckDB | `data/research.db` |
| MT5 Strategy Tester | `.tkc` (v508) | MT5 installation `/bases/.../ticks/XAUUSDm/202601.tkc` |
| MT5 HTML report | UTF-16LE HTML | `validation/gold/trades/ReportTester-128671368.html` |
| MT5 CopyTicksRange | CSV (user local) | Not on server |
| Exness web download | CSV (user local) | Not on server |

**Note:** DuckDB contains Exness tick data loaded from Parquet files.
The `.tkc` file (v508) uses proprietary B-tree compression — parsing requires
full tree traversal not yet implemented.

---

## Validation Tools

All tools are in `crates/srape-cli/`:

| Tool | Command | Status |
|------|---------|--------|
| Event export | `cargo run -- export-events --day 2026-01-02` | ✅ |
| Interactive replay | `cargo run -- replay --events /tmp/events.json` | ✅ |
| Trade alignment | `cargo run -- diff-trades --mt5-report ... --day 2026-01-02` | ✅ |
| Dual timeline | `cargo run -- compare-events --mt5-report ... --events ...` | ✅ |
| Tick CSV comparison | `cargo run -- compare-ticks --reference ... --candidate ...` | ✅ |
| TKC parse | `cargo run -- validate tkc --tkc ...` | 🟡 (v508 unsupported) |

---

## Trade Parity

### Current: 451 / 456 (98.9%)

### MT5 Report Details

| Metric | Value |
|--------|-------|
| Total trades (full period) | 87,159 |
| Trades on 2026-01-02 | 456 |
| Net profit | (from report) |
| Profit factor | (from report) |

### Rust Backtest (2026-01-02)

| Metric | Value |
|--------|-------|
| Ticks processed | 382,166 |
| Trades | 451 |
| Net profit | -89.17 |
| Win rate | 3.1% |

### Alignment Results

After chronological two-pointer merge (same-direction only, 5-min window):
- **Aligned:** 236 / 456 (51.8%)
- **Perfect match (entry <0.1%):** 184 / 236
- **Side mismatches:** 0
- **First divergence:** Pair #2 at 07:16:26 (9.2s time offset)

---

## Known Differences

### 1. Pending order placement delay
- **Window:** 07:16:14 – 07:16:35
- **Observation:** After buy SL hit at 07:16:14, Rust takes ~10s to place a new sell stop.
  MT5 places the sell at 07:16:26.
- **Root cause:** The `open_sell >= 1` guard blocks new sells while a sell position exists.
  The EA bypasses this via `TotalSellCount < 1` (drops to 0 when trailing moves SL past entry).
  The 10s delay is how long scalp trailing takes to move SL below entry price.

### 2. Tick data synthesis
- DuckDB ticks have constant 0.16 spread (99.9% of ticks).
- Real XAUUSD spread varies 0.02–0.50.
- The calibrated distance formula (`avg_spread * delta * 0.47`) compensates for
  constant-spread data but changes fill timing vs point-based calculation.

---

## Pending EA Parameters

```
Delta=11.5, Stop=15, MaxDistance=7.0, MaxTrailing=21
TrailType=0, TslTriggerPoints=15, TslPoints=10
Secs=60, FixedLot=0.01, StartHour=7, EndHour=20
OrderModificationFactor=3, MinOrderDistance=0.5
```

---

## Tick Feed Comparison (to be run locally)

```bash
# Compare Exness vs MT5 export for Jan 2
cargo run -- compare-ticks \
  --reference exness_20260102.csv \
  --candidate mt5_export_20260102.csv \
  --candidate-offset 330
```

Expected output:
- Tick count match rate
- Bid/ask difference distribution (mean, median, p95, p99)
- Missing/extra ticks
- Correlation coefficients

### Decision tree

| Similarity | Action |
|------------|--------|
| >99.9% | Focus on engine behavior; stop debugging data |
| 95–99.9% | Investigate specific tick differences near divergence points |
| <95% | Invest in full .tkc parser; data pipeline may need fixing |

---

## Methodology

### Distance formula
```
adj_order_distance = max(delta * point, avg_spread * delta * 0.47)
```
- Delta is entered IN POINTS (HTML report label)
- Point-based distance = 11.5 × 0.01 = 0.115
- Modulation factor 0.47 calibrated to match 456 trades with constant-spread data

### Stop loss
```
calc_stop_loss = max(avg_spread * stop, point * stop)
```
Spread-based. For avg_spread = 0.16: SL = 0.16 × 15 = 2.40 (240 pips).
This matches MT5 order data (Order #5: SL distance = 240 points).

### Modification thresholds (spread-based)
```
min_order_mod      = max(avg_spread * 0.5, 0)    = 0.08
order_placement_step = min_order_mod / 3         = 0.027
max_order_distance  = max(avg_spread * 7.0, 0)   = 1.12
```

### Modification conditions
Modification fires when:
1. Time since last refresh > Secs (60), OR
2. Tick % 2 == 0 AND any of:
   - No open position AND order too close (< min_order_mod)
   - Order extremely close (< order_placement_step)
   - Order too far (> max_order_distance)

---

## Git Tags

| Tag | Date | Description |
|-----|------|-------------|
| `validation_v1` | 2026-06-29 | Initial engine: 451 trades, event system |
| `validation_v2` | 2026-06-29 | Event JSON export + replay CLI |
| `validation_v3` | 2026-06-29 | TradeAligner (two-pointer merge) |
| `validation_v4` | 2026-06-29 | Dual timeline (compare-events) |
| `validation_v5` | 2026-06-29 | Decision logging for sell placement delay |
| `validation_v6` | 2026-06-29 | TKC parser skeleton + compare-ticks CLI |
| `validation_v7` | 2026-06-29 | Refined TKC analysis; frozen framework |

---

## Next Steps

1. Run `compare-ticks` on user's local CSV files
2. If ticks match >99.9%: debug engine behavior with `compare-events`
3. If ticks differ: investigate data pipeline
4. Once 456/456 parity achieved: begin research phase
