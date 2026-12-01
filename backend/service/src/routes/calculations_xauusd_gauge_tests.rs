use super::{
    completed_gauge_age_seconds, completed_gauge_candles, completed_gauge_data_is_stale,
    freshness_threshold_seconds, Candle, NANOS_PER_SECOND,
};

fn candle(time: i64, close: f64) -> Candle {
    Candle {
        time,
        open: close,
        high: close,
        low: close,
        close,
        volume: 1.0,
        dss: None,
        trigger: None,
        gradient: None,
        accel: None,
        indicators: None,
    }
}

#[test]
fn xauusd_gauge_freshness_uses_the_completed_scoring_candle() {
    let current_time_ns = 1_800_000_000_000_000_000_i64;
    let old_completed = candle(
        current_time_ns - 2 * 3_600 * NANOS_PER_SECOND,
        4_200.0,
    );
    let current_forming = candle(current_time_ns, 5_001.0);
    let candles = vec![old_completed, current_forming];
    let completed = completed_gauge_candles(&candles, current_time_ns);
    let age_seconds = completed_gauge_age_seconds(&completed, current_time_ns);

    assert_eq!(completed.len(), 1);
    assert_eq!(completed.last().map(|bar| bar.close), Some(4_200.0));
    assert_eq!(age_seconds, Some(2 * 3_600));
    assert!(completed_gauge_data_is_stale(
        age_seconds,
        "XAUUSD-USD",
        "15m"
    ));
}

#[test]
fn xauusd_gauge_marks_missing_completed_history_stale() {
    let current_time_ns = 1_800_000_000_000_000_000_i64;
    let forming = candle(current_time_ns, 5_001.0);
    let candles = [forming];
    let completed = completed_gauge_candles(&candles, current_time_ns);
    let age_seconds = completed_gauge_age_seconds(&completed, current_time_ns);

    assert!(completed.is_empty());
    assert_eq!(age_seconds, None);
    assert!(completed_gauge_data_is_stale(
        age_seconds,
        "XAUUSD-USD",
        "15m"
    ));
}

#[test]
fn xauusd_gauge_reuses_the_15m_staleness_threshold() {
    let threshold = freshness_threshold_seconds("XAUUSD-USD", "15m");

    assert!(!completed_gauge_data_is_stale(
        Some(threshold),
        "XAUUSD-USD",
        "15m"
    ));
    assert!(completed_gauge_data_is_stale(
        Some(threshold + 1),
        "XAUUSD-USD",
        "15m"
    ));
}
