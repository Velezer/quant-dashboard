use super::*;

#[test]
fn explicit_aurum_sync_request_prioritizes_the_registered_15_minute_series() {
    let state = AppState::new(":memory:".to_string(), 900);

    assert!(prioritize_aurum_history_sync(state.as_ref()));

    let priority = state
        .take_chart_sync_priority()
        .expect("an explicit recovery request should queue chart history");
    assert_eq!(priority.storage_symbol, "XAUUSD-USD");
    assert_eq!(priority.timeframe, "15m");
    assert_eq!(priority.source_timeframe, "15m");
    assert_eq!(priority.history_bars, aurum_research::MAX_AURUM_RESEARCH_BARS);
}
