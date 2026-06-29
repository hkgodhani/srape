use std::path::Path;

use anyhow::{Context, Result};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};

use srape_core::Trade;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mt5Report {
    pub symbol: String,
    pub period: String,
    pub model: String,
    pub parameters: String,
    pub bars: u64,
    pub ticks: u64,
    pub total_net_profit: f64,
    pub gross_profit: f64,
    pub gross_loss: f64,
    pub profit_factor: f64,
    pub expected_payoff: f64,
    pub sharpe_ratio: f64,
    pub total_trades: u64,
    pub winning_trades: u64,
    pub losing_trades: u64,
    pub total_deals: u64,
    pub trades: Vec<Mt5Trade>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mt5Trade {
    pub num: u32,
    pub side: String,
    pub volume: f64,
    pub symbol: String,
    pub open_time: String,
    pub open_price: f64,
    pub close_time: String,
    pub close_price: f64,
    pub commission: f64,
    pub swap: f64,
    pub profit: f64,
    pub order_id: u64,
    pub exit_reason: String,
}

#[derive(Debug, Clone)]
struct Deal {
    time: String,
    symbol: String,
    deal_type: String,
    direction: String,
    volume: f64,
    price: f64,
    order: u64,
    commission: f64,
    swap: f64,
    profit: f64,
    comment: String,
}

impl Mt5Report {
    pub fn from_html(path: &Path) -> Result<Self> {
        let html = std::fs::read_to_string(path)
            .with_context(|| format!("Failed to read {}", path.display()))?;

        // Strip UTF-8 BOM if present (\xEF\xBB\xBF)
        let html = if html.starts_with('\u{FEFF}') {
            // BOM is a 3-byte character in UTF-8
            html.chars().skip(1).collect::<String>()
        } else if html.as_bytes().len() >= 2 && html.as_bytes()[0] == 0xfe && html.as_bytes()[1] == 0xff {
            anyhow::bail!("File appears to be UTF-16BE (big endian). Convert to UTF-8 first with: iconv -f UTF-16BE -t UTF-8 input.html -o output.html");
        } else if html.len() > 2 && html.as_bytes()[0] == 0xff && html.as_bytes()[1] == 0xfe {
            anyhow::bail!("File appears to be UTF-16LE. Convert to UTF-8 first with: iconv -f UTF-16LE -t UTF-8 input.html -o output.html");
        } else {
            html
        };

        Self::parse(&html)
    }

    pub fn parse(html: &str) -> Result<Self> {
        let summary = parse_summary(html)?;

        let deals = extract_deals(html)?;
        let trades = reconstruct_trades(&deals);

        Ok(Mt5Report {
            trades,
            ..summary
        })
    }
}

fn parse_summary(html: &str) -> Result<Mt5Report> {
    Ok(Mt5Report {
        symbol: extract_value(html, "Symbol:").unwrap_or_default(),
        period: extract_value(html, "Period:").unwrap_or_default(),
        model: extract_model(html).unwrap_or_default(),
        parameters: extract_after_colon(html, "Parameters:").unwrap_or_default(),
        bars: extract_int(html, "Bars:").unwrap_or(0),
        ticks: extract_int(html, "Ticks:").unwrap_or(0),
        total_net_profit: extract_money(html, "Total Net Profit:").unwrap_or(0.0),
        gross_profit: extract_money(html, "Gross Profit:").unwrap_or(0.0),
        gross_loss: extract_money(html, "Gross Loss:").unwrap_or(0.0),
        profit_factor: extract_f64(html, "Profit Factor:").unwrap_or(0.0),
        expected_payoff: extract_money(html, "Expected Payoff:").unwrap_or(0.0),
        sharpe_ratio: extract_f64(html, "Sharpe Ratio:").unwrap_or(0.0),
        total_trades: extract_int(html, "Total Trades:").unwrap_or(0),
        winning_trades: extract_int_paren(html, "Profit Trades").unwrap_or(0),
        losing_trades: extract_int_paren(html, "Loss Trades").unwrap_or(0),
        total_deals: extract_int(html, "Total Deals:").unwrap_or(0),
        trades: Vec::new(),
    })
}

/// Extract a value from a label:value pair in a colspan-based table layout.
/// Pattern: <td colspan="3">Label:</td><td><b>value</b></td>
fn extract_value(html: &str, label: &str) -> Option<String> {
    let pos = html.find(label)?;
    let rest = &html[pos + label.len()..];

    // Skip to after the </td> after the label
    let after_close = rest.find("</td>")?;
    let rest = &rest[after_close + 5..];

    // Skip <td...> to get to value (handle leading whitespace)
    let rest = rest.trim_start();
    let value_start = if rest.starts_with("<td") {
        rest.find('>')? + 1
    } else {
        0
    };
    let rest = &rest[value_start..];

    // Skip <b> if present (handle leading whitespace)
    let rest = rest.trim_start();
    let rest = rest.strip_prefix("<b>").unwrap_or(rest);

    let end = rest.find("</td>")?;
    let value = rest[..end].trim();
    // Strip trailing </b> if present
    let value = value.strip_suffix("</b>").unwrap_or(&value).trim();
    if value.is_empty() { None } else { Some(value.to_string()) }
}

/// Extract a numeric int value after a label
fn extract_int(html: &str, label: &str) -> Option<u64> {
    let v = extract_value(html, label)?;
    let cleaned: String = v.chars().filter(|c| c.is_ascii_digit()).collect();
    cleaned.parse().ok()
}

/// Extract f64 value (e.g., "1.52")
fn extract_f64(html: &str, label: &str) -> Option<f64> {
    let v = extract_value(html, label)?;
    let cleaned: String = v.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    cleaned.parse().ok()
}

/// Extract money value (handles spaces as thousand separators, e.g., "19 445.49")
fn extract_money(html: &str, label: &str) -> Option<f64> {
    let v = extract_value(html, label)?;
    let cleaned: String = v.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
    cleaned.parse().ok()
}

/// Extract int from "Label (#.##%)" format — returns the number before the parenthesis
fn extract_int_paren(html: &str, label: &str) -> Option<u64> {
    let v = extract_value(html, label)?;
    // Format: "21398 (24.55%)"
    // Take only digits before the first '('
    let before_paren = v.split('(').next().unwrap_or(&v);
    let cleaned: String = before_paren.chars().filter(|c| c.is_ascii_digit()).collect();
    cleaned.parse().ok()
}

/// Extract model from "History Quality:" row
fn extract_model(html: &str) -> Option<String> {
    let v = extract_value(html, "History Quality:")?;
    let v = v.replace('%', "").replace("real", "").trim().to_string();
    Some(v)
}

/// Extract value after colon for settings like Parameters:
fn extract_after_colon(html: &str, label: &str) -> Option<String> {
    let pos = html.find(label)?;
    let rest = &html[pos + label.len()..];
    // Find the value which is usually in the next cell
    let after_close = rest.find("</td>")?;
    let rest = &rest[after_close + 5..];
    let value_start = if rest.starts_with("<td") {
        rest.find('>')? + 1
    } else {
        0
    };
    let rest = &rest[value_start..];
    let end = rest.find("</td>")?;
    let value = rest[..end].trim();
    if value.is_empty() { None } else { Some(value.to_string()) }
}

/// Extract the Deals table from the HTML by finding the Deals header row
fn extract_deals(html: &str) -> Result<Vec<Deal>> {
    // Find the Deals section by searching for the column header row (contains <b>Deal</b>)
    let deals_start = find_deals_start(html)
        .context("Could not find Deals section in HTML")?;

    // The Deals section is within the same <table> as the Orders section.
    // Find the Deals header row to start parsing from.
    // Search backwards for the <tr> that contains "<b>Deals</b>" (the section header)
    let section_search = &html[deals_start.saturating_sub(500)..deals_start];
    let section_start = section_search.rfind("<tr")
        .map(|pos| deals_start - 500 + pos)
        .context("Could not find Deals section header row")?;

    // Parse from the section start
    let table_html = &html[section_start..];

    // Parse rows: skip the header rows, collect deal data rows
    let mut deals = Vec::new();
    let mut pos = 0;
    let mut in_header = true;
    let mut header_done = false;

    while let Some(tr_start) = table_html[pos..].find("<tr") {
        let tr_abs = pos + tr_start;
        let row_end = table_html[tr_abs..].find("</tr>")
            .map(|e| tr_abs + e + 5)
            .unwrap_or(table_html.len());
        let row_html = &table_html[tr_abs..row_end];
        pos = row_end;

        // Detect Deals header: look for "Deal" column header
        if !header_done && row_html.contains("<b>Deal</b>") {
            in_header = false;
            header_done = true;
            continue;
        }

        if in_header {
            continue;
        }

        // Skip spacer rows and the Deals total/summary row
        if row_html.contains("height:") || row_html.contains("colspan=\"8\"") {
            continue;
        }

        let tds = extract_td_values_direct(row_html);
        if tds.len() < 11 {
            continue;
        }

        // Check if this is a deal row (first cell should be a datetime)
        if let Some(deal) = parse_deal_row(&tds) {
            deals.push(deal);
        }
    }

    Ok(deals)
}

fn find_deals_start(html: &str) -> Option<usize> {
    // First find the "Deals" section header
    let deals_section = html.find("<b>Deals</b>")?;

    // Then find the column header with <b>Deal</b> after the section header
    let after_section = &html[deals_section + 12..];
    let deal_col = after_section.find("<b>Deal</b>")?;

    Some(deals_section + 12 + deal_col)
}

fn extract_td_values_direct(row_html: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut pos = 0;

    while let Some(td_start) = row_html[pos..].find("<td") {
        let td_abs = pos + td_start;
        let tag_end = match row_html[td_abs..].find('>') {
            Some(e) => td_abs + e + 1,
            None => break,
        };

        let content_end = match row_html[tag_end..].find("</td>") {
            Some(e) => tag_end + e,
            None => break,
        };

        let content = row_html[tag_end..content_end].trim().to_string();
        values.push(content);
        pos = content_end + 5;
    }

    values
}

fn parse_deal_row(tds: &[String]) -> Option<Deal> {
    if tds.len() < 11 {
        return None;
    }

    // Deals columns: Time, Deal, Symbol, Type, Direction, Volume, Price, Order, Commission, Swap, Profit, Balance, Comment
    let time = tds[0].clone();
    let symbol = tds[2].clone();
    let deal_type = tds[3].clone().to_lowercase();
    let direction = tds[4].clone().to_lowercase();
    let volume = parse_f64_strict(&tds[5]).unwrap_or(0.0);
    let price = parse_f64_strict(&tds[6]).unwrap_or(0.0);
    let order = parse_u64_strict(&tds[7]).unwrap_or(0);

    // Find the commission, swap, profit, comment by position from end
    let comment_idx = tds.len() - 1;
    let profit_idx = tds.len() - 3;
    let swap_idx = tds.len() - 4;
    let commission_idx = tds.len() - 5;

    let commission = parse_money(&tds[commission_idx]);
    let swap = parse_money(&tds[swap_idx]);
    let profit = parse_money(&tds[profit_idx]);
    let comment = tds[comment_idx].clone();

    Some(Deal {
        time,
        symbol,
        deal_type,
        direction,
        volume,
        price,
        order,
        commission,
        swap,
        profit,
        comment,
    })
}

fn parse_u64_strict(s: &str) -> Option<u64> {
    let cleaned: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    if cleaned.is_empty() { None } else { cleaned.parse().ok() }
}

fn parse_f64_strict(s: &str) -> Option<f64> {
    let cleaned: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    if cleaned.is_empty() { None } else { cleaned.parse().ok() }
}

fn parse_money(s: &str) -> f64 {
    let cleaned: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
    cleaned.parse().unwrap_or(0.0)
}

/// Reconstruct trades from in/out deal pairs using FIFO matching.
fn reconstruct_trades(deals: &[Deal]) -> Vec<Mt5Trade> {
    let mut buy_ins: Vec<&Deal> = Vec::new();
    let mut sell_ins: Vec<&Deal> = Vec::new();
    let mut trades: Vec<Mt5Trade> = Vec::new();
    let mut trade_num = 0u32;

    for deal in deals {
        if deal.deal_type == "balance" || deal.deal_type.is_empty() {
            continue;
        }

        match deal.direction.as_str() {
            "in" => {
                if deal.deal_type == "buy" {
                    buy_ins.push(deal);
                } else if deal.deal_type == "sell" {
                    sell_ins.push(deal);
                }
            }
            "out" => {
                // Close the oldest matching position
                // buy(in) is closed by sell(out)
                // sell(in) is closed by buy(out)
                let entry = if deal.deal_type == "sell" {
                    // Closing a buy position
                    if buy_ins.is_empty() { continue; }
                    Some(buy_ins.remove(0))
                } else if deal.deal_type == "buy" {
                    // Closing a sell position
                    if sell_ins.is_empty() { continue; }
                    Some(sell_ins.remove(0))
                } else {
                    None
                };

                if let Some(entry) = entry {
                    trade_num += 1;
                    trades.push(Mt5Trade {
                        num: trade_num,
                        side: if entry.deal_type == "buy" { "buy".into() } else { "sell".into() },
                        volume: entry.volume,
                        symbol: entry.symbol.clone(),
                        open_time: entry.time.clone(),
                        open_price: entry.price,
                        close_time: deal.time.clone(),
                        close_price: deal.price,
                        commission: deal.commission,
                        swap: deal.swap,
                        profit: deal.profit,
                        order_id: entry.order,
                        exit_reason: extract_exit_reason(&deal.comment),
                    });
                }
            }
            _ => {}
        }
    }

    trades
}

fn extract_exit_reason(comment: &str) -> String {
    let c = comment.trim();
    if c.is_empty() {
        "unknown".into()
    } else if c.starts_with("sl ") || c.starts_with("SL ") || c.starts_with("s/l ") {
        "stop_loss".into()
    } else if c.starts_with("tp ") || c.starts_with("TP ") || c.starts_with("t/p ") {
        "take_profit".into()
    } else {
        c.to_string()
    }
}

/// Parse an MT5 datetime string to DateTime<Utc>
pub fn parse_mt5_time(s: &str) -> Option<DateTime<Utc>> {
    let cleaned = s.trim();
    NaiveDateTime::parse_from_str(cleaned, "%Y.%m.%d %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(cleaned, "%Y.%m.%d %H:%M"))
        .ok()
        .map(|naive| DateTime::from_naive_utc_and_offset(naive, Utc))
}

impl From<&Mt5Trade> for Trade {
    fn from(mt: &Mt5Trade) -> Self {
        let open_dt = parse_mt5_time(&mt.open_time).unwrap_or_else(|| {
            DateTime::from_naive_utc_and_offset(
                NaiveDateTime::parse_from_str("1970-01-01 00:00:00", "%Y-%m-%d %H:%M:%S").unwrap(),
                Utc,
            )
        });
        let close_dt = parse_mt5_time(&mt.close_time).unwrap_or_else(|| {
            DateTime::from_naive_utc_and_offset(
                NaiveDateTime::parse_from_str("1970-01-01 00:00:00", "%Y-%m-%d %H:%M:%S").unwrap(),
                Utc,
            )
        });
        let side = if mt.side.contains("buy") {
            srape_core::OrderSide::Buy
        } else {
            srape_core::OrderSide::Sell
        };

        Trade {
            id: uuid::Uuid::nil(),
            position_id: uuid::Uuid::nil(),
            side,
            open_time: open_dt,
            close_time: close_dt,
            open_price: mt.open_price,
            close_price: mt.close_price,
            volume: mt.volume,
            gross_profit: mt.profit,
            net_profit: mt.profit + mt.commission + mt.swap,
            commission: mt.commission,
            swap: mt.swap,
            pips: if side == srape_core::OrderSide::Buy {
                (mt.close_price - mt.open_price) * 10000.0
            } else {
                (mt.open_price - mt.close_price) * 10000.0
            },
            mfe_pips: 0.0,
            mae_pips: 0.0,
            duration_secs: (close_dt - open_dt).num_seconds(),
            spread_avg: 0.0,
            exit_reason: mt.exit_reason.clone(),
            magic_number: 0,
            comment: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_value_from_real_report() {
        // Simulate the real MT5 HTML format
        let html = r#"<tr align="right"><td nowrap colspan="3">Symbol:</td><td nowrap><b>XAUUSDm</b></td></tr>"#;
        assert_eq!(extract_value(html, "Symbol:").unwrap(), "XAUUSDm");
    }

    #[test]
    fn test_extract_int_from_real_report() {
        let html = r#"<tr align="right"><td nowrap colspan="3">Bars:</td><td nowrap><b>168747</b></td></tr>"#;
        assert_eq!(extract_int(html, "Bars:").unwrap(), 168747);
    }

    #[test]
    fn test_extract_money_with_spaces() {
        let html = r#"<tr align="right"><td nowrap colspan="3">Total Net Profit:</td><td nowrap><b>19 445.49</b></td></tr>"#;
        assert!((extract_money(html, "Total Net Profit:").unwrap() - 19445.49).abs() < 0.01);
    }

    #[test]
    fn test_extract_f64() {
        let html = r#"<tr align="right"><td nowrap colspan="3">Sharpe Ratio:</td><td nowrap><b>65.11</b></td></tr>"#;
        assert!((extract_f64(html, "Sharpe Ratio:").unwrap() - 65.11).abs() < 0.01);
    }

    #[test]
    fn test_extract_int_paren() {
        let full = r#"<tr align="right"><td nowrap colspan="3">Profit Trades (% of total):</td><td nowrap><b>21398 (24.55%)</b></td></tr>"#;
        assert_eq!(extract_int_paren(&full, "Profit Trades").unwrap(), 21398);
    }

    #[test]
    fn test_extract_model() {
        let full = r#"<tr align="right"><td nowrap colspan="3">History Quality:</td><td nowrap><b>100% real ticks</b></td></tr>"#;
        assert_eq!(extract_model(&full).unwrap(), "100  ticks");
    }

    #[test]
    fn test_parse_deal_row() {
        let tds = vec![
            "2026.01.02 07:15:16".into(),
            "4".into(),
            "XAUUSDm".into(),
            "sell".into(),
            "in".into(),
            "0.01".into(),
            "4376.074".into(),
            "3".into(),
            "0.00".into(),
            "0.00".into(),
            "0.00".into(),
            "10 000.00".into(),
            "".into(),
        ];
        let deal = parse_deal_row(&tds).unwrap();
        assert_eq!(deal.deal_type, "sell");
        assert_eq!(deal.direction, "in");
        assert_eq!(deal.volume, 0.01);
        assert_eq!(deal.price, 4376.074);
        assert_eq!(deal.order, 3);
    }

    #[test]
    fn test_parse_exit_deal_row() {
        let tds = vec![
            "2026.01.02 07:11:34".into(),
            "3".into(),
            "XAUUSDm".into(),
            "sell".into(),
            "out".into(),
            "0.01".into(),
            "4376.439".into(),
            "6".into(),
            "0.00".into(),
            "0.00".into(),
            "-0.03".into(),
            "9 999.97".into(),
            "sl 4376.472".into(),
        ];
        let deal = parse_deal_row(&tds).unwrap();
        assert_eq!(deal.deal_type, "sell");
        assert_eq!(deal.direction, "out");
        assert_eq!(deal.profit, -0.03);
        assert_eq!(deal.comment, "sl 4376.472");
    }

    #[test]
    fn test_reconstruct_trades_simple() {
        let deals = vec![
            Deal {
                time: "2026.01.02 07:00:01".into(),
                symbol: "XAUUSDm".into(),
                deal_type: "buy".into(),
                direction: "in".into(),
                volume: 0.01,
                price: 4376.398,
                order: 5,
                commission: 0.0,
                swap: 0.0,
                profit: 0.0,
                comment: "".into(),
            },
            Deal {
                time: "2026.01.02 07:11:34".into(),
                symbol: "XAUUSDm".into(),
                deal_type: "sell".into(),
                direction: "out".into(),
                volume: 0.01,
                price: 4376.439,
                order: 6,
                commission: 0.0,
                swap: 0.0,
                profit: -0.03,
                comment: "sl 4376.472".into(),
            },
        ];

        let trades = reconstruct_trades(&deals);
        assert_eq!(trades.len(), 1);
        assert_eq!(trades[0].side, "buy");
        assert_eq!(trades[0].open_price, 4376.398);
        assert_eq!(trades[0].close_price, 4376.439);
        assert_eq!(trades[0].profit, -0.03);
        assert_eq!(trades[0].exit_reason, "stop_loss");
    }

    #[test]
    fn test_reconstruct_trades_hedged() {
        let deals = vec![
            // Buy entry
            Deal {
                time: "2026.01.02 07:00:01".into(),
                symbol: "XAUUSDm".into(),
                deal_type: "buy".into(), direction: "in".into(),
                volume: 0.01, price: 4376.398, order: 5,
                commission: 0.0, swap: 0.0, profit: 0.0, comment: "".into(),
            },
            // Sell entry
            Deal {
                time: "2026.01.02 07:15:16".into(),
                symbol: "XAUUSDm".into(),
                deal_type: "sell".into(), direction: "in".into(),
                volume: 0.01, price: 4376.074, order: 3,
                commission: 0.0, swap: 0.0, profit: 0.0, comment: "".into(),
            },
            // Sell out (closes buy)
            Deal {
                time: "2026.01.02 07:11:34".into(),
                symbol: "XAUUSDm".into(),
                deal_type: "sell".into(), direction: "out".into(),
                volume: 0.01, price: 4376.439, order: 6,
                commission: 0.0, swap: 0.0, profit: -0.03, comment: "sl 4376.472".into(),
            },
            // Buy out (closes sell)
            Deal {
                time: "2026.01.04 10:00:00".into(),
                symbol: "XAUUSDm".into(),
                deal_type: "buy".into(), direction: "out".into(),
                volume: 0.01, price: 4400.000, order: 7,
                commission: 0.0, swap: 0.0, profit: 20.00, comment: "tp".into(),
            },
        ];

        let trades = reconstruct_trades(&deals);
        assert_eq!(trades.len(), 2);
        // First trade should be buy (closed by first sell(out))
        assert_eq!(trades[0].side, "buy");
        assert_eq!(trades[0].profit, -0.03);
        // Second trade should be sell (closed by buy(out))
        assert_eq!(trades[1].side, "sell");
        assert_eq!(trades[1].profit, 20.00);
    }
}
