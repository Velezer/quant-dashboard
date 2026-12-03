use super::{Candle, NANOS_PER_DAY};
use serde::Serialize;
use serde_json::{json, Value};

pub(crate) const MAX_AURUM_RESEARCH_BARS: usize = 20_000;
const MIN_AURUM_EXPERIMENT_BARS: usize = 100;
const FAST_AVERAGE_BARS: usize = 10;
const SLOW_AVERAGE_BARS: usize = 30;
const BREAKOUT_LOOKBACK_BARS: usize = 20;
const MEAN_REVERSION_LOOKBACK_BARS: usize = 20;
const MEAN_REVERSION_ENTRY_Z_SCORE: f64 = 2.0;
const MEAN_REVERSION_EXIT_Z_SCORE: f64 = 0.5;
const TRAINING_SHARE_PCT: usize = 60;
const VALIDATION_SHARE_PCT: usize = 20;
const TEST_SHARE_PCT: usize = 20;
const TRADING_DAYS_PER_YEAR: f64 = 252.0;
const CALENDAR_DAYS_PER_YEAR: f64 = 365.2425;

#[derive(Clone, Copy)]
struct SplitRange {
    start_interval: usize,
    end_interval: usize,
}

#[derive(Serialize)]
struct SplitMetrics {
    intervals: usize,
    calendar_days: f64,
    closed_trades: usize,
    win_rate_pct: Option<f64>,
    expectancy_pct_per_trade: Option<f64>,
    average_win_pct: Option<f64>,
    average_loss_pct: Option<f64>,
    profit_factor: Option<f64>,
    total_return_pct: f64,
    cagr_pct: Option<f64>,
    max_drawdown_pct: f64,
    sharpe_ratio: Option<f64>,
    sortino_ratio: Option<f64>,
    calmar_ratio: Option<f64>,
    maximum_consecutive_losses: usize,
    turnover_units: f64,
    estimated_cost_paid_bps: f64,
}

struct Baseline {
    id: &'static str,
    name: &'static str,
    rule: &'static str,
    positions: Vec<i8>,
}

pub(crate) fn evaluate_aurum_baselines(
    candles: &[Candle],
    round_trip_cost_bps: f64,
) -> Result<Value, String> {
    if !round_trip_cost_bps.is_finite() || !(0.0..=250.0).contains(&round_trip_cost_bps) {
        return Err("round-trip costs must be between 0 and 250 basis points".into());
    }
    validate_market_sample(candles)?;
    if candles.len() < MIN_AURUM_EXPERIMENT_BARS {
        return Ok(json!({
            "status": "insufficient_history",
            "bar_count": candles.len(),
            "minimum_bars": MIN_AURUM_EXPERIMENT_BARS,
            "recovery_url": "/",
            "message": format!(
                "At least {MIN_AURUM_EXPERIMENT_BARS} completed 15-minute bars are required to produce the three chronological research splits."
            ),
        }));
    }
    if candles.len() > MAX_AURUM_RESEARCH_BARS {
        return Err(format!(
            "the research sample exceeds the {MAX_AURUM_RESEARCH_BARS}-bar processing limit"
        ));
    }

    let interval_count = candles.len().saturating_sub(1);
    let training_end = interval_count * TRAINING_SHARE_PCT / 100;
    let validation_end = training_end + interval_count * VALIDATION_SHARE_PCT / 100;
    if training_end == 0 || validation_end <= training_end || validation_end >= interval_count {
        return Err("the stored history is too short for chronological split evaluation".into());
    }

    let splits = [
        (
            "training",
            SplitRange {
                start_interval: 0,
                end_interval: training_end,
            },
        ),
        (
            "validation",
            SplitRange {
                start_interval: training_end,
                end_interval: validation_end,
            },
        ),
        (
            "test",
            SplitRange {
                start_interval: validation_end,
                end_interval: interval_count,
            },
        ),
    ];
    let baselines = build_baselines(candles);
    let mut results = Vec::with_capacity(baselines.len());
    let mut test_duration_days = 0.0;
    let mut minimum_test_trade_count = usize::MAX;

    for baseline in baselines {
        let training = evaluate_split(candles, &baseline.positions, splits[0].1, round_trip_cost_bps);
        let validation = evaluate_split(candles, &baseline.positions, splits[1].1, round_trip_cost_bps);
        let test = evaluate_split(candles, &baseline.positions, splits[2].1, round_trip_cost_bps);
        test_duration_days = test_duration_days.max(test.calendar_days);
        if baseline.id != "flat" {
            minimum_test_trade_count = minimum_test_trade_count.min(test.closed_trades);
        }
        results.push(json!({
            "id": baseline.id,
            "name": baseline.name,
            "rule": baseline.rule,
            "training": training,
            "validation": validation,
            "test": test,
        }));
    }

    let test_sample_sufficient = test_duration_days >= quant_core::MIN_EVIDENCE_SAMPLE_DAYS as f64
        && minimum_test_trade_count >= quant_core::MIN_EVIDENCE_SAMPLE_TRADES;
    Ok(json!({
        "status": "ok",
        "sample": {
            "bar_count": candles.len(),
            "first_bar_time": candles.first().map(|bar| bar.time),
            "latest_bar_time": candles.last().map(|bar| bar.time),
            "calendar_days": span_days(candles, 0, candles.len() - 1),
            "intervals_over_30_minutes": candles.windows(2)
                .filter(|pair| pair[1].time.saturating_sub(pair[0].time) > 30 * 60 * 1_000_000_000)
                .count(),
        },
        "assumptions": {
            "round_trip_cost_bps": round_trip_cost_bps,
            "one_way_cost_bps": round_trip_cost_bps / 2.0,
            "training_share_pct": TRAINING_SHARE_PCT,
            "validation_share_pct": VALIDATION_SHARE_PCT,
            "test_share_pct": TEST_SHARE_PCT,
            "execution": "Signals use a completed bar and enter or change position at the next bar open.",
            "exposure": "A normalized 1x strategy-equity curve holds +1, -1, or 0 exposure and compounds bar returns. This is not account sizing, contract-level margin, or a position recommendation.",
            "cost_method": "The user-entered all-in round-trip cost is charged half on each side of a position change.",
            "split_method": "Chronological 60/20/20 intervals. Each split starts and ends flat; indicators may use earlier bars for warm-up.",
            "daily_ratios": "Sharpe and Sortino use observed UTC daily marks with 252-period annualization; gaps and closed-market intervals are not forward-filled.",
        },
        "evidence_gate": {
            "status": "exploratory_only",
            "test_sample_sufficient": test_sample_sufficient,
            "minimum_test_calendar_days": quant_core::MIN_EVIDENCE_SAMPLE_DAYS,
            "minimum_test_trades_per_baseline": quant_core::MIN_EVIDENCE_SAMPLE_TRADES,
            "observed_test_calendar_days": test_duration_days,
            "fewest_test_trades": minimum_test_trade_count,
            "promoted_strategy": Value::Null,
            "reason": "This experiment does not tune or promote a strategy. Repeatedly inspecting the test split and changing rules contaminates it; independent review, cost stress, walk-forward checks, and adequate holdout evidence are still required.",
        },
        "results": results,
        "limitations": [
            "Returns use stored OHLC open prices and user-entered assumed costs; historical bid/ask, commissions, financing, swaps, futures rolls, and latency are not available in this experiment.",
            "GC=F is a labeled research proxy for the registered Pluang Commodities XAUUSD product, not a Pluang quote or venue-native execution evidence.",
            "No trade-level aggressor side, order book, point-in-time macro vintages, calibrated probabilities, or event-driven margin/liquidation model is connected.",
            "The 60/20/20 test split is exploratory, not a locked untouched holdout. No strategy is promoted or presented as a live signal.",
            "The normalized strategy-equity curve stops at zero after a 100% loss; this is not an exchange margin or liquidation model, and intrabar closeout is not simulated.",
        ],
    }))
}

fn validate_market_sample(candles: &[Candle]) -> Result<(), String> {
    for candle in candles {
        if candle.time <= 0
            || ![candle.open, candle.high, candle.low, candle.close, candle.volume]
                .into_iter()
                .all(f64::is_finite)
            || candle.open <= 0.0
            || candle.high <= 0.0
            || candle.low <= 0.0
            || candle.close <= 0.0
            || candle.volume < 0.0
            || candle.high < candle.open.max(candle.close)
            || candle.low > candle.open.min(candle.close)
            || candle.high < candle.low
        {
            return Err("the stored sample contains a malformed OHLCV bar".into());
        }
    }
    if candles.windows(2).any(|pair| pair[0].time >= pair[1].time) {
        return Err("the stored sample is not strictly chronological".into());
    }
    Ok(())
}

fn build_baselines(candles: &[Candle]) -> Vec<Baseline> {
    let flat = vec![0; candles.len()];
    let mut buy_and_hold = vec![0; candles.len()];
    buy_and_hold.iter_mut().skip(1).for_each(|position| *position = 1);
    vec![
        Baseline {
            id: "flat",
            name: "No position",
            rule: "Remain in cash throughout each split; reference baseline for zero exposure and transaction costs.",
            positions: flat,
        },
        Baseline {
            id: "buy_and_hold",
            name: "Buy and hold",
            rule: "Hold one long notional unit within each split; reset flat at split boundaries.",
            positions: buy_and_hold,
        },
        Baseline {
            id: "moving_average",
            name: "SMA crossover",
            rule: "Long when the 10-bar close average is above the 30-bar average; short when below; signals act at the next open.",
            positions: moving_average_positions(candles),
        },
        Baseline {
            id: "breakout",
            name: "20-bar channel breakout",
            rule: "Enter long above the previous 20-bar high or short below the previous 20-bar low; hold until the opposite breakout.",
            positions: breakout_positions(candles),
        },
        Baseline {
            id: "mean_reversion",
            name: "20-bar mean reversion",
            rule: "Fade a close at least 2 standard deviations from the previous 20-bar mean; exit when the absolute z-score returns within 0.5.",
            positions: mean_reversion_positions(candles),
        },
        Baseline {
            id: "dss_bressert",
            name: "DSS Bressert",
            rule: "With PDS 10, EMA 9, trigger 5, and 20/80 zones, enter on an upward DSS/trigger cross at or below 20 or downward cross at or above 80; exit on the opposite crossover.",
            positions: dss_bressert_positions(candles),
        },
    ]
}

fn moving_average_positions(candles: &[Candle]) -> Vec<i8> {
    let mut positions = vec![0; candles.len()];
    let mut active_position = 0;
    for interval in 1..candles.len() {
        let signal_index = interval - 1;
        if signal_index + 1 >= SLOW_AVERAGE_BARS {
            let fast = average_close(candles, signal_index + 1 - FAST_AVERAGE_BARS, signal_index + 1);
            let slow = average_close(candles, signal_index + 1 - SLOW_AVERAGE_BARS, signal_index + 1);
            if fast > slow {
                active_position = 1;
            } else if fast < slow {
                active_position = -1;
            }
        }
        positions[interval] = active_position;
    }
    positions
}

fn breakout_positions(candles: &[Candle]) -> Vec<i8> {
    let mut positions = vec![0; candles.len()];
    let mut active_position = 0;
    for interval in 1..candles.len() {
        let signal_index = interval - 1;
        if signal_index >= BREAKOUT_LOOKBACK_BARS {
            let lookback = &candles[signal_index - BREAKOUT_LOOKBACK_BARS..signal_index];
            let prior_high = lookback.iter().map(|bar| bar.high).fold(f64::NEG_INFINITY, f64::max);
            let prior_low = lookback.iter().map(|bar| bar.low).fold(f64::INFINITY, f64::min);
            if candles[signal_index].close > prior_high {
                active_position = 1;
            } else if candles[signal_index].close < prior_low {
                active_position = -1;
            }
        }
        positions[interval] = active_position;
    }
    positions
}

fn mean_reversion_positions(candles: &[Candle]) -> Vec<i8> {
    let mut positions = vec![0; candles.len()];
    let mut active_position = 0;
    for interval in 1..candles.len() {
        let signal_index = interval - 1;
        if signal_index >= MEAN_REVERSION_LOOKBACK_BARS {
            let mean = average_close(
                candles,
                signal_index - MEAN_REVERSION_LOOKBACK_BARS,
                signal_index,
            );
            let variance = candles[signal_index - MEAN_REVERSION_LOOKBACK_BARS..signal_index]
                .iter()
                .map(|bar| (bar.close - mean).powi(2))
                .sum::<f64>()
                / MEAN_REVERSION_LOOKBACK_BARS as f64;
            let deviation = variance.sqrt();
            if deviation > 0.0 {
                let z_score = (candles[signal_index].close - mean) / deviation;
                if z_score <= -MEAN_REVERSION_ENTRY_Z_SCORE {
                    active_position = 1;
                } else if z_score >= MEAN_REVERSION_ENTRY_Z_SCORE {
                    active_position = -1;
                } else if z_score.abs() <= MEAN_REVERSION_EXIT_Z_SCORE {
                    active_position = 0;
                }
            }
        }
        positions[interval] = active_position;
    }
    positions
}

fn dss_bressert_positions(candles: &[Candle]) -> Vec<i8> {
    let highs = candles.iter().map(|bar| bar.high).collect::<Vec<_>>();
    let lows = candles.iter().map(|bar| bar.low).collect::<Vec<_>>();
    let closes = candles.iter().map(|bar| bar.close).collect::<Vec<_>>();
    let dss = quant_core::calculate_dss(
        &highs,
        &lows,
        &closes,
        &quant_core::DssConfig {
            pds: 10,
            ema_len: 9,
            trigger_len: 5,
            oversold: 20.0,
            overbought: 80.0,
        },
    );
    let mut positions = vec![0; candles.len()];
    let mut active_position = 0;
    for interval in 1..candles.len() {
        let signal_index = interval - 1;
        if signal_index > 0 {
            let previous_dss = dss.dss[signal_index - 1];
            let previous_trigger = dss.trigger[signal_index - 1];
            let current_dss = dss.dss[signal_index];
            let current_trigger = dss.trigger[signal_index];
            if [previous_dss, previous_trigger, current_dss, current_trigger]
                .into_iter()
                .all(f64::is_finite)
            {
                let crossed_up = previous_dss <= previous_trigger && current_dss > current_trigger;
                let crossed_down = previous_dss >= previous_trigger && current_dss < current_trigger;
                if crossed_up && current_dss <= 20.0 {
                    active_position = 1;
                } else if crossed_down && current_dss >= 80.0 {
                    active_position = -1;
                } else if crossed_down && active_position > 0 {
                    active_position = 0;
                } else if crossed_up && active_position < 0 {
                    active_position = 0;
                }
            }
        }
        positions[interval] = active_position;
    }
    positions
}

fn average_close(candles: &[Candle], start: usize, end_exclusive: usize) -> f64 {
    candles[start..end_exclusive]
        .iter()
        .map(|bar| bar.close)
        .sum::<f64>()
        / (end_exclusive - start) as f64
}

fn evaluate_split(
    candles: &[Candle],
    positions: &[i8],
    split: SplitRange,
    round_trip_cost_bps: f64,
) -> SplitMetrics {
    let one_way_cost_rate = round_trip_cost_bps / 20_000.0;
    let mut equity = 1.0;
    let mut peak_equity = 1.0;
    let mut maximum_drawdown = 0.0_f64;
    let mut previous_position = 0_i8;
    let mut trade_start_equity = None;
    let mut trade_returns = Vec::new();
    let mut daily_marks: Vec<(i64, f64)> = vec![(candles[split.start_interval].time.div_euclid(NANOS_PER_DAY), equity)];
    let mut turnover_units = 0.0;
    let mut estimated_cost_paid_bps = 0.0;
    let mut liquidated = false;

    for interval in split.start_interval..split.end_interval {
        let target_position = positions[interval];
        if target_position != previous_position {
            if previous_position != 0 {
                equity = apply_one_way_cost(equity, previous_position, one_way_cost_rate);
                turnover_units += f64::from(previous_position.abs());
                estimated_cost_paid_bps += round_trip_cost_bps / 2.0 * f64::from(previous_position.abs());
                record_drawdown(equity, &mut peak_equity, &mut maximum_drawdown);
                if let Some(start_equity) = trade_start_equity.take() {
                    trade_returns.push(if start_equity > 0.0 { equity / start_equity - 1.0 } else { -1.0 });
                }
            }
            if target_position != 0 {
                let start_equity = equity;
                equity = apply_one_way_cost(equity, target_position, one_way_cost_rate);
                trade_start_equity = Some(start_equity);
                turnover_units += f64::from(target_position.abs());
                estimated_cost_paid_bps += round_trip_cost_bps / 2.0 * f64::from(target_position.abs());
            }
            previous_position = target_position;
        }

        if target_position != 0 {
            let market_return = candles[interval + 1].open / candles[interval].open - 1.0;
            let equity_factor = 1.0 + f64::from(target_position) * market_return;
            if equity_factor <= 0.0 {
                equity = 0.0;
                liquidated = true;
                if trade_start_equity.take().is_some() {
                    trade_returns.push(-1.0);
                }
            } else {
                equity *= equity_factor;
            }
        }
        record_drawdown(equity, &mut peak_equity, &mut maximum_drawdown);
        let utc_day = candles[interval + 1].time.div_euclid(NANOS_PER_DAY);
        if daily_marks.last().is_some_and(|(day, _)| *day == utc_day) {
            if let Some((_, value)) = daily_marks.last_mut() {
                *value = equity;
            }
        } else {
            daily_marks.push((utc_day, equity));
        }
        if liquidated {
            break;
        }
    }

    if previous_position != 0 && !liquidated {
        equity = apply_one_way_cost(equity, previous_position, one_way_cost_rate);
        turnover_units += f64::from(previous_position.abs());
        estimated_cost_paid_bps += round_trip_cost_bps / 2.0 * f64::from(previous_position.abs());
        record_drawdown(equity, &mut peak_equity, &mut maximum_drawdown);
        if let Some(start_equity) = trade_start_equity.take() {
            trade_returns.push(if start_equity > 0.0 { equity / start_equity - 1.0 } else { -1.0 });
        }
        if let Some((_, value)) = daily_marks.last_mut() {
            *value = equity;
        }
    }

    let wins = trade_returns.iter().filter(|value| **value > 0.0).count();
    let losses = trade_returns.iter().filter(|value| **value < 0.0).count();
    let gross_wins = trade_returns.iter().filter(|value| **value > 0.0).sum::<f64>();
    let gross_losses = trade_returns.iter().filter(|value| **value < 0.0).map(|value| value.abs()).sum::<f64>();
    let mean_trade_return = mean(&trade_returns);
    let average_win = mean_of(&trade_returns, |value| *value > 0.0);
    let average_loss = mean_of(&trade_returns, |value| *value < 0.0);
    let test_start = candles[split.start_interval].time;
    let test_end = candles[split.end_interval].time;
    let calendar_days = span_days_from_times(test_start, test_end);
    let daily_returns = daily_marks
        .windows(2)
        .filter_map(|pair| (pair[0].1 > 0.0).then_some(pair[1].1 / pair[0].1 - 1.0))
        .collect::<Vec<_>>();
    let cagr = if calendar_days > 0.0 && equity > 0.0 {
        Some((equity.powf(CALENDAR_DAYS_PER_YEAR / calendar_days) - 1.0) * 100.0)
    } else {
        None
    };
    let drawdown_pct = maximum_drawdown * 100.0;
    let cagr_pct = cagr.filter(|value| value.is_finite());
    let maximum_consecutive_losses = maximum_loss_streak(&trade_returns);

    SplitMetrics {
        intervals: split.end_interval.saturating_sub(split.start_interval),
        calendar_days,
        closed_trades: trade_returns.len(),
        win_rate_pct: (!trade_returns.is_empty()).then_some(wins as f64 / trade_returns.len() as f64 * 100.0),
        expectancy_pct_per_trade: mean_trade_return.map(|value| value * 100.0),
        average_win_pct: average_win.map(|value| value * 100.0),
        average_loss_pct: average_loss.map(|value| value * 100.0),
        profit_factor: (gross_losses > 0.0).then_some(gross_wins / gross_losses),
        total_return_pct: (equity - 1.0) * 100.0,
        cagr_pct,
        max_drawdown_pct: drawdown_pct,
        sharpe_ratio: sharpe_ratio(&daily_returns),
        sortino_ratio: sortino_ratio(&daily_returns),
        calmar_ratio: cagr_pct.and_then(|value| (drawdown_pct > 0.0).then_some(value / drawdown_pct)),
        maximum_consecutive_losses,
        turnover_units,
        estimated_cost_paid_bps,
    }
}

fn apply_one_way_cost(equity: f64, position: i8, one_way_cost_rate: f64) -> f64 {
    (equity * (1.0 - f64::from(position.abs()) * one_way_cost_rate)).max(0.0)
}

fn record_drawdown(equity: f64, peak_equity: &mut f64, maximum_drawdown: &mut f64) {
    *peak_equity = (*peak_equity).max(equity);
    if *peak_equity > 0.0 {
        *maximum_drawdown = maximum_drawdown.max(1.0 - equity / *peak_equity);
    }
}

fn span_days(candles: &[Candle], start: usize, end: usize) -> f64 {
    span_days_from_times(candles[start].time, candles[end].time)
}

fn span_days_from_times(start: i64, end: i64) -> f64 {
    end.saturating_sub(start).max(0) as f64 / NANOS_PER_DAY as f64
}

fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

fn mean_of(values: &[f64], predicate: impl Fn(&f64) -> bool) -> Option<f64> {
    let selected = values.iter().filter(|value| predicate(value)).copied().collect::<Vec<_>>();
    mean(&selected)
}

fn sharpe_ratio(daily_returns: &[f64]) -> Option<f64> {
    if daily_returns.len() < 2 {
        return None;
    }
    let average = mean(daily_returns)?;
    let variance = daily_returns.iter().map(|value| (value - average).powi(2)).sum::<f64>()
        / (daily_returns.len() - 1) as f64;
    let deviation = variance.sqrt();
    (deviation > 0.0).then_some(average / deviation * TRADING_DAYS_PER_YEAR.sqrt())
}

fn sortino_ratio(daily_returns: &[f64]) -> Option<f64> {
    if daily_returns.len() < 2 {
        return None;
    }
    let average = mean(daily_returns)?;
    let downside = daily_returns.iter().map(|value| value.min(0.0).powi(2)).sum::<f64>()
        / daily_returns.len() as f64;
    let downside_deviation = downside.sqrt();
    (downside_deviation > 0.0)
        .then_some(average / downside_deviation * TRADING_DAYS_PER_YEAR.sqrt())
}

fn maximum_loss_streak(trade_returns: &[f64]) -> usize {
    let mut maximum = 0;
    let mut current = 0;
    for trade_return in trade_returns {
        if *trade_return < 0.0 {
            current += 1;
            maximum = maximum.max(current);
        } else {
            current = 0;
        }
    }
    maximum
}

#[cfg(test)]
#[path = "aurum_research_tests.rs"]
mod tests;
