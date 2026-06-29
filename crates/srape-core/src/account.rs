use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountSnapshot {
    pub time: DateTime<Utc>,
    pub balance: f64,
    pub equity: f64,
    pub margin: f64,
    pub free_margin: f64,
    pub unrealized_pnl: f64,
    pub drawdown_pct: f64,
    pub drawdown_peak: f64,
}

impl AccountSnapshot {
    pub fn new(
        time: DateTime<Utc>,
        balance: f64,
        equity: f64,
        margin: f64,
        free_margin: f64,
        unrealized_pnl: f64,
        drawdown_pct: f64,
        drawdown_peak: f64,
    ) -> Self {
        Self {
            time,
            balance,
            equity,
            margin,
            free_margin,
            unrealized_pnl,
            drawdown_pct,
            drawdown_peak,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountState {
    pub initial_balance: f64,
    pub balance: f64,
    pub equity: f64,
    pub margin: f64,
    pub free_margin: f64,
    pub unrealized_pnl: f64,
    pub peak_equity: f64,
    pub max_drawdown: f64,
    pub max_drawdown_pct: f64,
    pub floating_profit: f64,
    pub margin_level: f64,
    pub total_commission: f64,
    pub total_swap: f64,
    pub total_trades: u64,
    pub total_wins: u64,
    pub total_losses: u64,
}

impl AccountState {
    pub fn new(initial_balance: f64) -> Self {
        Self {
            initial_balance,
            balance: initial_balance,
            equity: initial_balance,
            margin: 0.0,
            free_margin: initial_balance,
            unrealized_pnl: 0.0,
            peak_equity: initial_balance,
            max_drawdown: 0.0,
            max_drawdown_pct: 0.0,
            floating_profit: 0.0,
            margin_level: 0.0,
            total_commission: 0.0,
            total_swap: 0.0,
            total_trades: 0,
            total_wins: 0,
            total_losses: 0,
        }
    }

    pub fn update_equity(&mut self, unrealized_pnl: f64) {
        self.unrealized_pnl = unrealized_pnl;
        self.floating_profit = unrealized_pnl;
        self.equity = self.balance + unrealized_pnl;
        if self.equity > self.peak_equity {
            self.peak_equity = self.equity;
        }
        let dd = self.peak_equity - self.equity;
        if dd > self.max_drawdown {
            self.max_drawdown = dd;
            self.max_drawdown_pct = (dd / self.peak_equity) * 100.0;
        }
        self.margin_level = if self.margin > 0.0 {
            self.equity / self.margin
        } else {
            0.0
        };
    }

    pub fn snapshot(&self, time: DateTime<Utc>) -> AccountSnapshot {
        AccountSnapshot::new(
            time,
            self.balance,
            self.equity,
            self.margin,
            self.free_margin,
            self.unrealized_pnl,
            self.max_drawdown_pct,
            self.max_drawdown,
        )
    }

    pub fn record_trade_result(&mut self, profit: f64) {
        self.balance += profit;
        self.total_trades += 1;
        if profit > 0.0 {
            self.total_wins += 1;
        } else {
            self.total_losses += 1;
        }
    }
}
