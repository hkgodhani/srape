use srape_core::{AccountSnapshot, Instrument, Trade};

#[derive(Debug, Clone)]
pub enum EquitySampling {
    EveryTick,
    EveryNTicks(u64),
    EveryMinute,
    EveryHour,
}

impl Default for EquitySampling {
    fn default() -> Self {
        EquitySampling::EveryMinute
    }
}

#[derive(Debug, Clone)]
pub struct BacktestConfig {
    pub instrument: Instrument,
    pub equity_sampling: EquitySampling,
}

impl BacktestConfig {
    pub fn new(instrument: Instrument) -> Self {
        Self {
            instrument,
            equity_sampling: EquitySampling::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Diagnostics {
    pub total_ticks: u64,
    pub total_spread_paid: f64,
    pub total_slippage: f64,
    pub avg_spread: f64,
    pub max_spread: f64,
    pub rejected_orders: u64,
    pub cancelled_pendings: u64,
}

impl Default for Diagnostics {
    fn default() -> Self {
        Self {
            total_ticks: 0,
            total_spread_paid: 0.0,
            total_slippage: 0.0,
            avg_spread: 0.0,
            max_spread: 0.0,
            rejected_orders: 0,
            cancelled_pendings: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BacktestMetrics {
    pub total_trades: u64,
    pub winners: u64,
    pub losers: u64,
    pub win_rate: f64,
    pub net_profit: f64,
    pub gross_profit: f64,
    pub gross_loss: f64,
    pub profit_factor: f64,
    pub max_drawdown: f64,
    pub max_drawdown_pct: f64,
    pub avg_holding_time_secs: f64,
    pub avg_mae_pips: f64,
    pub avg_mfe_pips: f64,
    pub avg_profit: f64,
    pub avg_winner: f64,
    pub avg_loser: f64,
    pub expectancy: f64,
    pub max_consecutive_wins: u64,
    pub max_consecutive_losses: u64,
    pub largest_winner: f64,
    pub largest_loser: f64,
    pub calmar_ratio: f64,
    pub recovery_factor: f64,
    pub sharpe_ratio: f64,
    pub sortino_ratio: f64,
    pub ulcer_index: f64,
    pub exposure_pct: f64,
    pub avg_spread_paid: f64,
}

impl BacktestMetrics {
    pub fn compute(trades: &[Trade], equity: &[AccountSnapshot]) -> Self {
        let total_trades = trades.len() as u64;
        let winners = trades.iter().filter(|t| t.win()).count() as u64;
        let losers = trades.iter().filter(|t| t.loss()).count() as u64;
        let win_rate = if total_trades > 0 { winners as f64 / total_trades as f64 } else { 0.0 };

        let net_profit: f64 = trades.iter().map(|t| t.net_profit).sum();
        let gross_profit: f64 = trades.iter().filter(|t| t.win()).map(|t| t.net_profit).sum();
        let gross_loss: f64 = trades.iter().filter(|t| t.loss()).map(|t| t.net_profit.abs()).sum();
        let profit_factor = if gross_loss > 0.0 { gross_profit / gross_loss } else { gross_profit.max(0.0) };

        let max_drawdown = equity.iter().map(|e| e.drawdown_peak).fold(0.0_f64, |a, b| a.max(b));
        let max_drawdown_pct = equity.iter().map(|e| e.drawdown_pct).fold(0.0_f64, |a, b| a.max(b));

        let avg_holding_time_secs = if total_trades > 0 {
            trades.iter().map(|t| t.duration_secs as f64).sum::<f64>() / total_trades as f64
        } else { 0.0 };

        let avg_mae_pips = if total_trades > 0 {
            trades.iter().map(|t| t.mae_pips).sum::<f64>() / total_trades as f64
        } else { 0.0 };

        let avg_mfe_pips = if total_trades > 0 {
            trades.iter().map(|t| t.mfe_pips).sum::<f64>() / total_trades as f64
        } else { 0.0 };

        let avg_profit = if total_trades > 0 { net_profit / total_trades as f64 } else { 0.0 };
        let avg_winner = if winners > 0 { gross_profit / winners as f64 } else { 0.0 };
        let avg_loser = if losers > 0 { gross_loss / losers as f64 } else { 0.0 };

        let expectancy = if total_trades > 0 {
            (win_rate * avg_winner) - ((1.0 - win_rate) * avg_loser)
        } else { 0.0 };

        let (max_consecutive_wins, max_consecutive_losses) = {
            let mut cur_w = 0u64;
            let mut cur_l = 0u64;
            let mut max_w = 0u64;
            let mut max_l = 0u64;
            for t in trades {
                if t.win() {
                    cur_w += 1;
                    cur_l = 0;
                    if cur_w > max_w { max_w = cur_w; }
                } else {
                    cur_l += 1;
                    cur_w = 0;
                    if cur_l > max_l { max_l = cur_l; }
                }
            }
            (max_w, max_l)
        };

        let largest_winner = trades.iter().filter(|t| t.win()).map(|t| t.net_profit).fold(0.0_f64, |a, b| a.max(b));
        let largest_loser = trades.iter().filter(|t| t.loss()).map(|t| t.net_profit.abs()).fold(0.0_f64, |a, b| a.max(b));

        let calmar_ratio = if max_drawdown_pct > 0.0 {
            net_profit / (max_drawdown_pct / 100.0 * equity.first().map_or(1.0, |e| e.balance))
        } else { 0.0 };

        let _peak = equity.first().map_or(1.0, |e| e.balance + max_drawdown);
        let recovery_factor = if max_drawdown > 0.0 { net_profit / max_drawdown } else { net_profit.signum() };

        let (sharpe_ratio, sortino_ratio, ulcer_index) = compute_risk_ratios(equity);
        let exposure_pct = if total_trades > 0 { 100.0 } else { 0.0 };
        let avg_spread_paid = if total_trades > 0 {
            trades.iter().map(|t| t.spread_avg).sum::<f64>() / total_trades as f64
        } else { 0.0 };

        Self {
            total_trades, winners, losers, win_rate,
            net_profit, gross_profit, gross_loss, profit_factor,
            max_drawdown, max_drawdown_pct,
            avg_holding_time_secs, avg_mae_pips, avg_mfe_pips,
            avg_profit, avg_winner, avg_loser, expectancy,
            max_consecutive_wins, max_consecutive_losses,
            largest_winner, largest_loser,
            calmar_ratio, recovery_factor,
            sharpe_ratio, sortino_ratio, ulcer_index,
            exposure_pct, avg_spread_paid,
        }
    }
}

fn compute_risk_ratios(equity: &[AccountSnapshot]) -> (f64, f64, f64) {
    if equity.len() < 2 {
        return (0.0, 0.0, 0.0);
    }

    let mut returns = Vec::with_capacity(equity.len() - 1);
    for w in equity.windows(2) {
        let prev = w[0].equity;
        let curr = w[1].equity;
        if prev > 0.0 {
            returns.push((curr - prev) / prev);
        }
    }

    if returns.is_empty() {
        return (0.0, 0.0, 0.0);
    }

    let n = returns.len() as f64;
    let mean: f64 = returns.iter().sum::<f64>() / n;
    let variance: f64 = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (n - 1.0);
    let std_dev = variance.sqrt();

    let downside: f64 = returns.iter()
        .filter(|r| **r < 0.0)
        .map(|r| (r - mean).powi(2))
        .sum::<f64>() / (n - 1.0);
    let downside_dev = downside.sqrt();

    let ulcer = {
        let mut max_so_far = equity[0].equity;
        let mut sum_sq = 0.0;
        for e in equity {
            if e.equity > max_so_far { max_so_far = e.equity; }
            let dd = (max_so_far - e.equity) / max_so_far;
            sum_sq += dd * dd;
        }
        (sum_sq / n).sqrt()
    };

    let sharpe = if std_dev > 0.0 { mean / std_dev * (252.0_f64).sqrt() } else { 0.0 };
    let sortino = if downside_dev > 0.0 { mean / downside_dev * (252.0_f64).sqrt() } else { 0.0 };

    (sharpe, sortino, ulcer)
}

#[derive(Debug, Clone)]
pub struct BacktestResult {
    pub trades: Vec<Trade>,
    pub equity: Vec<AccountSnapshot>,
    pub metrics: BacktestMetrics,
    pub events: Option<Vec<srape_execution::event::Event>>,
    pub diagnostics: Diagnostics,
}
