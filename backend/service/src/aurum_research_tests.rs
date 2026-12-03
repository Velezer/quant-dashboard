use super::*;
use serde_json::json;

const BAR_DURATION_NS: i64 = 15 * quant_core::SECONDS_PER_MINUTE * quant_core::NANOS_PER_SECOND;

fn candle(index: usize, close: f64) -> Candle {
    Candle {
        time: 1_700_000_000_000_000_000_i64 + index as i64 * BAR_DURATION_NS,
        open: close,
        high: close * 1.002,
        low: close * 0.998,
        close,
        volume: 1.0,
        dss: None,
        trigger: None,
        gradient: None,
        accel: None,
        indicators: None,
    }
}

fn rising_sample(count: usize) -> Vec<Candle> {
    (0..count)
        .map(|index| candle(index, 2_000.0 + index as f64 * 0.1))
        .collect()
}

#[test]
fn baseline_experiment_reports_fixed_models_and_chronological_splits() {
    let candles = rising_sample(2_001);
    let result = evaluate_aurum_baselines(&candles, 8.0).unwrap();

    assert_eq!(result["status"], "ok");
    assert_eq!(result["results"].as_array().unwrap().len(), 6);
    assert_eq!(result["results"][0]["id"], "flat");
    assert_eq!(result["results"][1]["id"], "buy_and_hold");
    assert_eq!(result["results"][2]["id"], "moving_average");
    assert_eq!(result["results"][3]["id"], "breakout");
    assert_eq!(result["results"][4]["id"], "mean_reversion");
    assert_eq!(result["results"][5]["id"], "dss_bressert");

    let intervals = candles.len() - 1;
    let training = result["results"][1]["training"]["intervals"].as_u64().unwrap() as usize;
    let validation = result["results"][1]["validation"]["intervals"].as_u64().unwrap() as usize;
    let test = result["results"][1]["test"]["intervals"].as_u64().unwrap() as usize;
    assert_eq!(training + validation + test, intervals);
    assert!((training as f64 / intervals as f64 - 0.6).abs() < 0.001);
    assert!((validation as f64 / intervals as f64 - 0.2).abs() < 0.001);
    assert!((test as f64 / intervals as f64 - 0.2).abs() < 0.001);
    assert_eq!(result["evidence_gate"]["status"], "exploratory_only");
    assert_eq!(result["evidence_gate"]["test_sample_sufficient"], false);
    assert!(result["evidence_gate"]["promoted_strategy"].is_null());
}

#[test]
fn moving_average_and_breakout_signals_do_not_read_future_bars() {
    let candles = rising_sample(200);
    let original_sma = moving_average_positions(&candles);
    let original_breakout = breakout_positions(&candles);
    let mut altered = candles.clone();
    for bar in altered.iter_mut().skip(120) {
        bar.close *= 0.5;
        bar.low *= 0.5;
        bar.high *= 0.5;
    }
    let altered_sma = moving_average_positions(&altered);
    let altered_breakout = breakout_positions(&altered);

    assert_eq!(&original_sma[..=120], &altered_sma[..=120]);
    assert_eq!(&original_breakout[..=120], &altered_breakout[..=120]);
}

#[test]
fn dss_bressert_signals_do_not_read_future_bars() {
    let candles = rising_sample(200);
    let original = dss_bressert_positions(&candles);
    let mut altered = candles.clone();
    for bar in altered.iter_mut().skip(120) {
        bar.close *= 0.5;
        bar.low *= 0.5;
        bar.high *= 0.5;
    }

    assert_eq!(&original[..=120], &dss_bressert_positions(&altered)[..=120]);
}

#[test]
fn round_trip_cost_is_charged_at_entry_and_exit() {
    let candles = vec![candle(0, 100.0), candle(1, 110.0), candle(2, 121.0)];
    let positions = vec![0, 1, 1];
    let split = SplitRange {
        start_interval: 1,
        end_interval: 2,
    };
    let gross = evaluate_split(&candles, &positions, split, 0.0);
    let net = evaluate_split(&candles, &positions, split, 20.0);

    assert!(gross.total_return_pct > net.total_return_pct);
    assert_eq!(net.closed_trades, 1);
    assert_eq!(net.estimated_cost_paid_bps, 20.0);
}

#[test]
fn falling_prices_create_positive_short_return_after_costs() {
    let candles = vec![candle(0, 100.0), candle(1, 110.0), candle(2, 100.0)];
    let positions = vec![0, -1, -1];
    let metrics = evaluate_split(
        &candles,
        &positions,
        SplitRange {
            start_interval: 1,
            end_interval: 2,
        },
        10.0,
    );

    assert!(metrics.total_return_pct > 0.0);
    assert_eq!(metrics.closed_trades, 1);
    assert_eq!(metrics.win_rate_pct, Some(100.0));
}

#[test]
fn insufficient_history_and_invalid_market_samples_fail_closed() {
    let short = rising_sample(MIN_AURUM_EXPERIMENT_BARS - 1);
    let short_result = evaluate_aurum_baselines(&short, 5.0).unwrap();
    assert_eq!(short_result["status"], "insufficient_history");
    assert_eq!(short_result["recovery_url"], "/");

    let mut invalid = rising_sample(2);
    invalid[1].high = invalid[1].low - 1.0;
    assert_eq!(
        validate_market_sample(&invalid).unwrap_err(),
        "the stored sample contains a malformed OHLCV bar"
    );
    assert!(evaluate_aurum_baselines(&invalid, 5.0).is_err());
}

#[test]
fn cost_assumption_rejects_nonfinite_or_out_of_range_values() {
    let candles = rising_sample(MIN_AURUM_EXPERIMENT_BARS);
    assert!(evaluate_aurum_baselines(&candles, -0.1).is_err());
    assert!(evaluate_aurum_baselines(&candles, 250.1).is_err());
    assert!(evaluate_aurum_baselines(&candles, f64::NAN).is_err());
}

#[test]
fn split_metrics_preserve_flat_baseline_as_zero_return() {
    let candles = rising_sample(10);
    let metrics = evaluate_split(
        &candles,
        &vec![0; candles.len()],
        SplitRange {
            start_interval: 0,
            end_interval: candles.len() - 1,
        },
        10.0,
    );
    let serialized = serde_json::to_value(metrics).unwrap();

    assert_eq!(serialized["total_return_pct"], json!(0.0));
    assert_eq!(serialized["closed_trades"], json!(0));
    assert!(serialized["win_rate_pct"].is_null());
}
