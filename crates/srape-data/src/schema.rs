use anyhow::Result;
use duckdb::Connection;

pub fn create_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS ticks (
            time    TIMESTAMP WITH TIME ZONE NOT NULL,
            ask     DOUBLE NOT NULL,
            bid     DOUBLE NOT NULL,
            symbol  VARCHAR NOT NULL DEFAULT 'XAUUSDm'
        );
        CREATE INDEX IF NOT EXISTS idx_ticks_time ON ticks (time);

        CREATE TABLE IF NOT EXISTS bars_1s (
            time    TIMESTAMP WITH TIME ZONE NOT NULL,
            open    DOUBLE NOT NULL,
            high    DOUBLE NOT NULL,
            low     DOUBLE NOT NULL,
            close   DOUBLE NOT NULL,
            volume  BIGINT NOT NULL,
            symbol  VARCHAR NOT NULL DEFAULT 'XAUUSDm'
        );
        CREATE INDEX IF NOT EXISTS idx_bars_1s_time ON bars_1s (time);

        CREATE TABLE IF NOT EXISTS bars_5s (
            time    TIMESTAMP WITH TIME ZONE NOT NULL,
            open    DOUBLE NOT NULL,
            high    DOUBLE NOT NULL,
            low     DOUBLE NOT NULL,
            close   DOUBLE NOT NULL,
            volume  BIGINT NOT NULL,
            symbol  VARCHAR NOT NULL DEFAULT 'XAUUSDm'
        );
        CREATE INDEX IF NOT EXISTS idx_bars_5s_time ON bars_5s (time);

        CREATE TABLE IF NOT EXISTS bars_15s (
            time    TIMESTAMP WITH TIME ZONE NOT NULL,
            open    DOUBLE NOT NULL,
            high    DOUBLE NOT NULL,
            low     DOUBLE NOT NULL,
            close   DOUBLE NOT NULL,
            volume  BIGINT NOT NULL,
            symbol  VARCHAR NOT NULL DEFAULT 'XAUUSDm'
        );
        CREATE INDEX IF NOT EXISTS idx_bars_15s_time ON bars_15s (time);

        CREATE TABLE IF NOT EXISTS bars_1m (
            time    TIMESTAMP WITH TIME ZONE NOT NULL,
            open    DOUBLE NOT NULL,
            high    DOUBLE NOT NULL,
            low     DOUBLE NOT NULL,
            close   DOUBLE NOT NULL,
            volume  BIGINT NOT NULL,
            symbol  VARCHAR NOT NULL DEFAULT 'XAUUSDm'
        );
        CREATE INDEX IF NOT EXISTS idx_bars_1m_time ON bars_1m (time);

        CREATE TABLE IF NOT EXISTS bars_5m (
            time    TIMESTAMP WITH TIME ZONE NOT NULL,
            open    DOUBLE NOT NULL,
            high    DOUBLE NOT NULL,
            low     DOUBLE NOT NULL,
            close   DOUBLE NOT NULL,
            volume  BIGINT NOT NULL,
            symbol  VARCHAR NOT NULL DEFAULT 'XAUUSDm'
        );
        CREATE INDEX IF NOT EXISTS idx_bars_5m_time ON bars_5m (time);

        CREATE TABLE IF NOT EXISTS bars_15m (
            time    TIMESTAMP WITH TIME ZONE NOT NULL,
            open    DOUBLE NOT NULL,
            high    DOUBLE NOT NULL,
            low     DOUBLE NOT NULL,
            close   DOUBLE NOT NULL,
            volume  BIGINT NOT NULL,
            symbol  VARCHAR NOT NULL DEFAULT 'XAUUSDm'
        );
        CREATE INDEX IF NOT EXISTS idx_bars_15m_time ON bars_15m (time);

        CREATE TABLE IF NOT EXISTS bars_1h (
            time    TIMESTAMP WITH TIME ZONE NOT NULL,
            open    DOUBLE NOT NULL,
            high    DOUBLE NOT NULL,
            low     DOUBLE NOT NULL,
            close   DOUBLE NOT NULL,
            volume  BIGINT NOT NULL,
            symbol  VARCHAR NOT NULL DEFAULT 'XAUUSDm'
        );
        CREATE INDEX IF NOT EXISTS idx_bars_1h_time ON bars_1h (time);

        CREATE TABLE IF NOT EXISTS trades (
            id              VARCHAR PRIMARY KEY,
            position_id     VARCHAR,
            side            VARCHAR NOT NULL,
            open_time       TIMESTAMP WITH TIME ZONE NOT NULL,
            close_time      TIMESTAMP WITH TIME ZONE NOT NULL,
            open_price      DOUBLE NOT NULL,
            close_price     DOUBLE NOT NULL,
            volume          DOUBLE NOT NULL,
            gross_profit    DOUBLE NOT NULL,
            net_profit      DOUBLE NOT NULL,
            commission      DOUBLE NOT NULL DEFAULT 0.0,
            swap            DOUBLE NOT NULL DEFAULT 0.0,
            pips            DOUBLE NOT NULL,
            mfe_pips        DOUBLE NOT NULL DEFAULT 0.0,
            mae_pips        DOUBLE NOT NULL DEFAULT 0.0,
            duration_secs   BIGINT NOT NULL DEFAULT 0,
            spread_avg      DOUBLE NOT NULL DEFAULT 0.0,
            exit_reason     VARCHAR NOT NULL DEFAULT 'unknown',
            magic_number    INTEGER NOT NULL DEFAULT 0,
            comment         VARCHAR,
            strategy_name   VARCHAR NOT NULL DEFAULT 'default',
            param_set_id    VARCHAR,
            regime          VARCHAR
        );
        CREATE INDEX IF NOT EXISTS idx_trades_open_time ON trades (open_time);

        CREATE TABLE IF NOT EXISTS equity_curves (
            time            TIMESTAMP WITH TIME ZONE NOT NULL,
            balance         DOUBLE NOT NULL,
            equity          DOUBLE NOT NULL,
            margin          DOUBLE NOT NULL DEFAULT 0.0,
            free_margin     DOUBLE NOT NULL DEFAULT 0.0,
            unrealized_pnl  DOUBLE NOT NULL DEFAULT 0.0,
            drawdown_pct    DOUBLE NOT NULL DEFAULT 0.0,
            backtest_id     VARCHAR NOT NULL
        );

        CREATE TABLE IF NOT EXISTS walk_forward_results (
            id              VARCHAR PRIMARY KEY,
            train_start     DATE NOT NULL,
            train_end       DATE NOT NULL,
            test_start      DATE NOT NULL,
            test_end        DATE NOT NULL,
            params_json     VARCHAR NOT NULL,
            train_metrics_json VARCHAR NOT NULL,
            test_metrics_json  VARCHAR NOT NULL,
            created_at      TIMESTAMP WITH TIME ZONE DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS monte_carlo_results (
            id              VARCHAR PRIMARY KEY,
            backtest_id     VARCHAR NOT NULL,
            simulation_id   INTEGER NOT NULL,
            net_profit      DOUBLE NOT NULL,
            max_drawdown    DOUBLE NOT NULL,
            max_drawdown_pct DOUBLE NOT NULL,
            profit_factor   DOUBLE NOT NULL,
            sharpe_ratio    DOUBLE NOT NULL,
            num_trades      INTEGER NOT NULL,
            params_json     VARCHAR
        );

        CREATE TABLE IF NOT EXISTS optimizations (
            id              VARCHAR PRIMARY KEY,
            created_at      TIMESTAMP WITH TIME ZONE DEFAULT CURRENT_TIMESTAMP,
            strategy_name   VARCHAR NOT NULL,
            params_json     VARCHAR NOT NULL,
            metrics_json    VARCHAR NOT NULL,
            train_start     DATE,
            train_end       DATE,
            test_start      DATE,
            test_end        DATE
        );

        CREATE TABLE IF NOT EXISTS sensitivity_results (
            id              VARCHAR PRIMARY KEY,
            backtest_id     VARCHAR NOT NULL,
            parameter_name  VARCHAR NOT NULL,
            parameter_value DOUBLE NOT NULL,
            net_profit      DOUBLE NOT NULL,
            profit_factor   DOUBLE NOT NULL,
            max_drawdown    DOUBLE NOT NULL,
            num_trades      INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS bar_log (
            timeframe   VARCHAR NOT NULL,
            symbol      VARCHAR NOT NULL,
            time_min    TIMESTAMP WITH TIME ZONE NOT NULL,
            time_max    TIMESTAMP WITH TIME ZONE NOT NULL,
            num_bars    BIGINT NOT NULL,
            created_at  TIMESTAMP WITH TIME ZONE DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (timeframe, symbol, time_min, time_max)
        );

        CREATE TABLE IF NOT EXISTS ingest_log (
            file_path   VARCHAR PRIMARY KEY,
            symbol      VARCHAR NOT NULL,
            year        INTEGER NOT NULL,
            month       INTEGER NOT NULL,
            num_ticks   BIGINT NOT NULL,
            time_min    TIMESTAMP WITH TIME ZONE,
            time_max    TIMESTAMP WITH TIME ZONE,
            ingested_at TIMESTAMP WITH TIME ZONE DEFAULT CURRENT_TIMESTAMP
        );
        ",
    )?;
    Ok(())
}
