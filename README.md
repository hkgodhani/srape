# Srape

**Systematic Research & Analysis Pipeline Engine** — a tick-level backtesting engine for XAUUSD (Gold) trading, built in Rust to replicate MetaTrader 5 Strategy Tester results with high fidelity.

Achieves **98.9% trade parity** (451/456 trades) against MT5's Strategy Tester on real Exness broker data.

## Architecture

```
srape/
├── crates/
│   ├── srape-core        # Domain types: Tick, Bar, Order, Trade, Position, Instrument
│   ├── srape-data        # DuckDB storage, Parquet ingestion, bar aggregation
│   ├── srape-strategy    # Strategy trait + PendingScalper EA implementation
│   ├── srape-execution   # Matching engine, broker, risk manager, event system
│   ├── srape-backtest    # Tick-by-tick backtest engine with event recording
│   ├── srape-validation  # MT5 report parser, trade comparator, TKC parser
│   ├── srape-analysis    # Performance analytics (placeholder)
│   ├── srape-dashboard   # Web dashboard (placeholder)
│   └── srape-cli         # CLI tools: ingest, backtest, validate, compare
└── download_ticks.py     # Exness historical tick data downloader
```

## Crate Overview

| Crate | Purpose |
|-------|---------|
| `srape-core` | Core domain types — `Tick`, `Bar`, `Order`, `Trade`, `Position`, `AccountState`, `Instrument`, `Intent` |
| `srape-data` | DuckDB-backed storage layer — tick ingestion from Parquet, bar aggregation (1s–1h), CSV export |
| `srape-strategy` | Strategy trait + `PendingScalper` — a pending-order scalping EA matching MT5's "High Frequency EA v2" |
| `srape-execution` | Event-driven execution model — `MatchingEngine`, `Broker`, `RiskManager`, event recording/sinking |
| `srape-backtest` | Core backtest loop — processes ticks, builds bars, feeds strategy, records full event timeline |
| `srape-validation` | MT5 HTML report parser, tick comparator, TKC file parser, trade alignment/comparison |
| `srape-cli` | Unified CLI — `ingest`, `bars`, `backtest`, `export-events`, `replay`, `diff-trades`, `compare-events`, `compare-ticks` |

## Prerequisites

- **Rust** 1.75+ (edition 2021)
- **Python 3.8+** (for tick data download)
- **DuckDB** (bundled via Cargo — no separate install needed)
- **Git** (with Git LFS recommended for large data files)

## Setup on a New System

### 1. Install Rust

```bash
# Linux / macOS
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"

# Verify
rustc --version
cargo --version
```

### 2. Clone the Repository

```bash
git clone https://github.com/hkgodhani/srape.git
cd srape
```

### 3. Build the Project

```bash
# Release build (optimized)
cargo build --release

# Or debug build (faster compilation)
cargo build
```

First build will take 2–5 minutes as it compiles DuckDB and all dependencies.

### 4. Download Historical Tick Data

```bash
# Install Python dependencies
pip install pandas pyarrow requests

# Download Exness XAUUSD ticks (2015–2026)
python download_ticks.py
```

This downloads Parquet files to `data/ticks/` organized as `data/ticks/{year}/{month}/`.

### 5. Ingest into DuckDB

```bash
# Ingest all Parquet files into the database
cargo run --release -- ingest -d data/ticks -b data/research.db -s XAUUSDm

# Check ingestion status
cargo run --release -- info -b data/research.db
```

### 6. Aggregate Bars

```bash
# Aggregate all timeframes (1s, 5s, 15s, 1m, 5m, 15m, 1h)
cargo run --release -- bars -t all -b data/research.db -s XAUUSDm

# Or a specific timeframe
cargo run --release -- bars -t 1m -b data/research.db -s XAUUSDm
```

### 7. Run Backtest

```bash
# Export event timeline for a specific day
cargo run --release -- export-events --day 2026-01-02 -b data/research.db

# Interactive tick-by-tick replay
cargo run --release -- replay --events /tmp/events.json
```

## CLI Reference

| Command | Description | Example |
|---------|-------------|---------|
| `ingest` | Ingest Parquet tick files into DuckDB | `cargo run --release -- ingest -d data/ticks -b data/research.db` |
| `files` | List and summarize tick files | `cargo run --release -- files -d data/ticks` |
| `info` | Show DuckDB ingestion summary | `cargo run --release -- info -b data/research.db` |
| `bars` | Aggregate tick data into OHLC bars | `cargo run --release -- bars -t 1m -b data/research.db` |
| `backtest` | Run backtest from config (WIP) | `cargo run --release -- backtest -c config.toml` |
| `export-events` | Export full event log as JSON | `cargo run --release -- export-events --day 2026-01-02` |
| `replay` | Interactive tick-by-tick replay | `cargo run --release -- replay --events /tmp/events.json` |
| `diff-trades` | Compare Rust vs MT5 trades | `cargo run --release -- diff-trades --mt5-report report.html` |
| `compare-events` | Side-by-side MT5 vs Rust timeline | `cargo run --release -- compare-events --mt5-report ... --events ...` |
| `compare-ticks` | Detailed tick-level CSV comparison | `cargo run --release -- compare-ticks --reference ref.csv --candidate cand.csv` |
| `validate tkc` | Parse MT5 .tkc tick cache files | `cargo run --release -- validate tkc --tkc file.tkc` |
| `validate trades` | Parse and compare MT5 HTML reports | `cargo run --release -- validate trades --mt5-report report.html` |
| `validate ticks` | Query/export DuckDB ticks | `cargo run --release -- validate ticks --start 2026-01-02 --end 2026-01-02` |

## Strategy: PendingScalper

The `PendingScalper` replicates MT5's "High Frequency EA v2" behavior:

- **Entry**: Places pending buy/sell stop orders at a delta-based distance from current price
- **Distance formula**: `max(delta * point, avg_spread * delta * 0.47)`
- **Stop loss**: `max(avg_spread * stop, point * stop)` (spread-adaptive)
- **Trailing stop**: Dynamic ratio-based or fixed-point scalp trailing
- **Order management**: Modifies pending orders every 60s or when spread conditions change
- **Session filter**: Active only during configurable trading hours (default 07:00–20:00)

### Default Parameters

```toml
delta = 11.5
stop = 15
max_distance = 7.0
max_trailing = 21
trail_type = 0
tsl_trigger_points = 15
tsl_points = 10
secs = 60
fixed_lot = 0.01
start_hour = 7
end_hour = 20
order_modification_factor = 3
min_order_distance = 0.5
```

## Data Pipeline

```
Exness Parquet files → DuckDB (ticks table) → Bar aggregation → Backtest engine
                                                    ↓
MT5 .tkc files → TKC parser → CSV export → Tick comparison
MT5 HTML report → Report parser → Trade comparison
```

### Supported Bar Timeframes

| Timeframe | Table | Bucket |
|-----------|-------|--------|
| 1s | `bars_1s` | 1 second |
| 5s | `bars_5s` | 5 seconds |
| 15s | `bars_15s` | 15 seconds |
| 1m | `bars_1m` | 1 minute |
| 5m | `bars_5m` | 5 minutes |
| 15m | `bars_15m` | 15 minutes |
| 1h | `bars_1h` | 1 hour |

## Validation Status

**Current: 451 / 456 trades (98.9% parity)**

| Metric | MT5 | Rust |
|--------|-----|------|
| Trades (2026-01-02) | 456 | 451 |
| Ticks processed | — | 382,166 |
| Win rate | — | 3.1% |

### Known Differences

1. **Pending order placement delay** (~10s) — Rust blocks new sells while a sell position exists; MT5 bypasses via `TotalSellCount` check
2. **Constant spread** — DuckDB ticks have 0.16 spread (99.9% of ticks); real XAUUSD varies 0.02–0.50

### Validation Tools

```bash
# Export events for a trading day
cargo run --release -- export-events --day 2026-01-02

# Side-by-side timeline comparison
cargo run --release -- compare-events \
  --mt5-report validation/gold/trades/ReportTester-128671368.html \
  --events /tmp/events.json \
  --start 07:15:00 --end 07:18:00

# Tick-level comparison between two CSV files
cargo run --release -- compare-ticks \
  --reference exness_20260102.csv \
  --candidate mt5_export_20260102.csv \
  --candidate-offset 330
```

## Project Structure

```
src/main.rs                      # Placeholder binary
crates/
  srape-core/
    src/
      tick.rs                    # Tick (time, ask, bid)
      bar.rs                     # Bar (OHLCV) + BarSize enum
      order.rs                   # Order, OrderSide, OrderType, OrderStatus
      trade.rs                   # Completed trade record
      position.rs                # Open position tracking + PnL
      account.rs                 # AccountState + equity curve
      instrument.rs              # Instrument specs (XAUUSD default)
      symbol_registry.rs         # Symbol → Instrument lookup
      intent.rs                  # Strategy → Execution intent enum
      execution_result.rs        # Fill result types
      error.rs                   # Core error types
    instruments.toml             # Instrument definitions
  srape-data/
    src/
      schema.rs                  # DuckDB schema (ticks, bars, trades, etc.)
      db.rs                      # Database operations + tick streaming
      ingest.rs                  # Parquet file discovery
      bars.rs                    # Bar aggregation logic
  srape-strategy/
    src/
      strategy.rs                # Strategy trait definition
      context.rs                 # Multi-timeframe bar context
      trail.rs                   # Trailing stop algorithms
      pending_scalper.rs         # PendingScalper EA (717 lines)
  srape-execution/
    src/
      execution_model.rs         # Fill price models (Ideal, Spread)
      matching_engine.rs         # Order matching + fill generation
      broker.rs                  # Position lifecycle management
      risk_manager.rs            # Risk checks (placeholder)
      event.rs                   # Event types (TickReceived, OrderPlaced, etc.)
      event_sink.rs              # Event recording + JSON export
  srape-backtest/
    src/
      engine.rs                  # Core backtest loop
      result.rs                  # BacktestResult metrics
      result_sink.rs             # Result persistence
    tests/
      real_ticks_test.rs         # Real data integration test
      reproduce_mt5.rs           # MT5 parity reproduction test
      integration.rs             # General integration tests
  srape-validation/
    src/
      tkc.rs                     # MT5 .tkc binary parser
      ticks.rs                   # Tick comparator (DuckDB vs MT5)
      trades/
        mod.rs                   # Trade validation module
        mt5_report.rs            # MT5 HTML report parser
        comparator.rs            # Trade-by-trade comparison
        aligner.rs               # Chronological trade alignment
  srape-cli/
    src/
      main.rs                    # CLI entry point (clap)
      export_events.rs           # Event export command
      replay_events.rs           # Interactive replay command
      diff_trades.rs             # Trade diff command
      compare_events.rs          # Dual timeline command
      compare_ticks.rs           # Tick comparison command
  srape-analysis/                # Performance analytics (WIP)
  srape-dashboard/               # Web dashboard (WIP)
```

## Configuration

### Instrument Definition (`crates/srape-core/instruments.toml`)

```toml
[XAUUSD]
symbol = "XAUUSD"
contract_size = 100.0
tick_size = 0.01
digits = 2
point = 0.01
min_lot = 0.01
max_lot = 100.0
lot_step = 0.01
quote_currency = "USD"
```

### Database Schema

DuckDB tables are auto-created on first `ingest` or `bars` command:

- `ticks` — Raw tick data (time, ask, bid, symbol)
- `bars_1s` through `bars_1h` — OHLCV bar tables
- `ingest_log` — Ingested file tracking
- `bar_log` — Aggregation tracking
- `trades` — Completed trade records
- `equity_curves` — Equity snapshots
- `walk_forward_results` — Walk-forward optimization
- `monte_carlo_results` — Monte Carlo simulations

## Running Tests

```bash
cargo test --workspace

# Run specific validation tests
cargo test --package srape-backtest
cargo test --package srape-core
```

## License

MIT
