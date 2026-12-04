use super::*;
use crate::main_test_support::{remove_temporary_database, temporary_database_path};

fn schedule_database() -> Connection {
    let connection = Connection::open_in_memory().unwrap();
    connection
        .execute_batch(
            "ATTACH DATABASE ':memory:' AS app;
             CREATE TABLE app.gainer_forecast_schedule (
                 scope_id TEXT PRIMARY KEY, protocol_id TEXT NOT NULL, forecast_cutoff INTEGER NOT NULL,
                 status TEXT NOT NULL, attempt_count INTEGER NOT NULL, last_attempt_at INTEGER NOT NULL,
                 next_attempt_at INTEGER NOT NULL, last_error TEXT NOT NULL, result_json TEXT NOT NULL,
                 universe_json TEXT NOT NULL, updated_at INTEGER NOT NULL
             );
             CREATE TABLE app.gainer_forecast_runs (
                 scope_id TEXT NOT NULL,protocol_id TEXT NOT NULL,forecast_cutoff INTEGER NOT NULL,
                 computed_at INTEGER NOT NULL,status TEXT NOT NULL,result_json TEXT NOT NULL,
                 PRIMARY KEY(scope_id,protocol_id,forecast_cutoff)
             );
             CREATE TABLE app.gainer_forecast_predictions (
                 scope_id TEXT NOT NULL,protocol_id TEXT NOT NULL,forecast_cutoff INTEGER NOT NULL,
                 instrument_id TEXT NOT NULL,rank INTEGER NOT NULL,source TEXT NOT NULL,
                 reference_bar_time INTEGER NOT NULL,reference_close REAL NOT NULL,
                 predicted_return_pct REAL NOT NULL,target_bar_time INTEGER,
                 realized_return_pct REAL,maximum_high_return_pct REAL,minimum_low_return_pct REAL,
                 created_at INTEGER NOT NULL,settled_at INTEGER,
                 PRIMARY KEY(scope_id,protocol_id,forecast_cutoff,instrument_id)
             );",
        )
        .unwrap();
    connection
}

fn schedule(scope: ForecastScope, cutoff: i64, now: i64, attempt_count: usize) -> ForecastSchedule {
    ForecastSchedule {
        scope_id: scope.id().to_owned(),
        protocol_id: scope.protocol().to_owned(),
        forecast_cutoff: cutoff,
        status: "running".to_owned(),
        attempt_count,
        last_attempt_at: now,
        next_attempt_at: 0,
        last_error: String::new(),
        result_json: "{}".to_owned(),
        universe_json: "[]".to_owned(),
    }
}

fn local_day_start(weekday: i64) -> i64 {
    let day_index = (weekday - 4).rem_euclid(7) + 70;
    day_index * SECONDS_PER_DAY - JAKARTA_OFFSET_SECONDS
}

#[test]
fn tokocrypto_scans_start_one_minute_after_each_aligned_fifteen_minute_close() {
    let scope = ForecastScope::TokocryptoSpot;
    let interval = 15 * 60;
    assert_eq!(scope.scan_interval_seconds(), interval);
    assert_eq!(window_cutoff(scope, interval - 1), 0);
    assert_eq!(window_cutoff(scope, interval), interval);
    assert_eq!(first_attempt_at_for_scope(scope, interval), interval + 60);
    assert_eq!(next_window_attempt_at(scope, interval), 2 * interval + 60);
}

#[test]
fn stockbit_scans_use_jakarta_daily_windows_and_skip_sunday_and_monday_duplicates() {
    let scope = ForecastScope::StockbitIdx;
    let tuesday = local_day_start(2);
    let saturday = local_day_start(6);
    let sunday = local_day_start(0);
    let monday = local_day_start(1);
    assert_eq!(window_cutoff(scope, tuesday + 600), tuesday);
    assert_eq!(window_cutoff(scope, saturday + 600), saturday);
    assert_eq!(window_cutoff(scope, sunday + 600), saturday);
    assert_eq!(window_cutoff(scope, monday + 600), saturday);
    assert_eq!(
        first_attempt_at_for_scope(scope, tuesday),
        tuesday + 8 * 60 * 60
    );
    assert_eq!(next_window_attempt_at(scope, saturday), tuesday + 8 * 60 * 60);
    assert!(!stockbit_window_passed(saturday, sunday + 8 * 60 * 60));
    assert!(!stockbit_window_passed(saturday, monday + 15 * 60 * 60));
    assert!(stockbit_window_passed(saturday, monday + 16 * 60 * 60));
    assert!(!stockbit_window_passed(tuesday, tuesday + 15 * 60 * 60));
    assert!(stockbit_window_passed(tuesday, tuesday + 16 * 60 * 60));
}

#[test]
fn pending_stockbit_window_is_migrated_to_the_earlier_first_scan() {
    let connection = schedule_database();
    let scope = ForecastScope::StockbitIdx;
    let cutoff = local_day_start(2);
    let now = cutoff + 12 * 60 * 60;
    let mut saved = schedule(scope, cutoff, 0, 0);
    saved.status = "scheduled".to_owned();
    saved.next_attempt_at = cutoff + 14 * 60 * 60;
    save_schedule(&connection, &saved, now).unwrap();

    refresh_stockbit_first_attempt(&connection, scope, &mut saved, now).unwrap();

    assert_eq!(saved.next_attempt_at, now);
    assert_eq!(load_schedule(&connection, scope).unwrap().unwrap().next_attempt_at, now);
}

#[test]
fn scheduled_cutoff_is_converted_to_nanoseconds_for_candle_reads() {
    let cutoff_seconds = 1_800_000_000;
    assert_eq!(
        forecast_cutoff_nanoseconds(cutoff_seconds).unwrap(),
        1_800_000_000_000_000_000
    );
    assert!(forecast_cutoff_nanoseconds(i64::MAX).is_err());
}

#[test]
fn insufficient_coverage_persists_a_bounded_retry_time() {
    let connection = schedule_database();
    let scope = ForecastScope::TokocryptoSpot;
    let cutoff = 1_800_000_000;
    let now = cutoff + FORECAST_CLOSE_GRACE_SECONDS;
    finish_attempt(
        &connection,
        schedule(scope, cutoff, now, 2),
        scope,
        Ok(json!({ "status": "INSUFFICIENT_COVERAGE" })),
        now,
    )
    .unwrap();
    let saved = load_schedule(&connection, scope).unwrap().unwrap();
    assert_eq!(saved.status, "waiting_for_coverage");
    assert_eq!(saved.next_attempt_at, now + COVERAGE_RETRY_SECONDS);
    assert_eq!(saved.attempt_count, 2);
    assert_eq!(
        serde_json::from_str::<Value>(&saved.result_json).unwrap()["status"],
        "INSUFFICIENT_COVERAGE"
    );
}

#[test]
fn previously_persisted_coverage_wait_is_shortened_to_the_new_retry_cadence() {
    let connection = schedule_database();
    let scope = ForecastScope::TokocryptoSpot;
    let now = 1_800_000_000;
    let mut saved_schedule = schedule(scope, now - 30, now - 30, 1);
    saved_schedule.status = "waiting_for_coverage".to_owned();
    saved_schedule.next_attempt_at = now + 15 * 60;
    save_schedule(&connection, &saved_schedule, now - 30).unwrap();

    refresh_waiting_coverage_retry(&connection, &mut saved_schedule, now).unwrap();

    let refreshed = load_schedule(&connection, scope).unwrap().unwrap();
    assert_eq!(refreshed.next_attempt_at, now + 30);
    assert_eq!(refreshed.status, "waiting_for_coverage");
}

#[test]
fn due_forecast_is_not_deferred_while_signal_scan_is_running() {
    let path = temporary_database_path("forecast-during-signal-scan");
    let scope = ForecastScope::TokocryptoSpot;
    let now = now_secs().min(i64::MAX as u64) as i64;
    let cutoff = window_cutoff(scope, now);
    let connection = open_db_minimal(&path).unwrap();
    let mut saved = schedule(scope, cutoff, 0, 0);
    saved.status = "scheduled".to_owned();
    saved.next_attempt_at = now;
    save_schedule(&connection, &saved, now).unwrap();
    drop(connection);

    let state = AppState::new(path.clone(), DEFAULT_SCAN_INTERVAL_MINUTES * 60);
    state.is_scanning.store(true, Ordering::Relaxed);
    scheduled_forecast_tick_at(&state, scope, now).unwrap();

    let connection = open_db_minimal(&path).unwrap();
    let saved = load_schedule(&connection, scope).unwrap().unwrap();
    assert_eq!(saved.attempt_count, 1);
    assert_ne!(saved.status, "scheduled");
    drop(connection);
    remove_temporary_database(&path);
    remove_temporary_database(&crate::database::app_database_path(&path));
}

#[test]
fn exhausted_stockbit_coverage_retries_wait_until_the_next_session_window() {
    let connection = schedule_database();
    let scope = ForecastScope::StockbitIdx;
    let cutoff = local_day_start(6);
    let now = cutoff + FORECAST_CLOSE_GRACE_SECONDS + 4 * COVERAGE_RETRY_SECONDS;
    finish_attempt(
        &connection,
        schedule(scope, cutoff, now, MAX_FORECAST_ATTEMPTS_PER_WINDOW),
        scope,
        Ok(json!({ "status": "INSUFFICIENT_COVERAGE" })),
        now,
    )
    .unwrap();
    let saved = load_schedule(&connection, scope).unwrap().unwrap();
    assert_eq!(saved.status, "complete");
    assert_eq!(saved.next_attempt_at, next_window_attempt_at(scope, cutoff));
}

#[test]
fn universe_is_frozen_at_first_attempt_and_reused_for_retries() {
    let connection = schedule_database();
    connection.execute_batch(
        "CREATE TABLE app.instruments (
             instrument_id TEXT,exchange_id TEXT,product_id TEXT,asset_category_id TEXT,
             symbol TEXT,storage_symbol TEXT,venue_verified INTEGER,listing_status TEXT,
             venue_symbol TEXT,quote_currency TEXT,underlying_symbol TEXT,price_source_policy TEXT,
             execution_supported INTEGER,is_active INTEGER
         );
         CREATE TABLE instrument_exclusions (
             exchange_id TEXT,asset_category_id TEXT,symbol TEXT,is_active INTEGER
         );
         INSERT INTO app.instruments VALUES(
             'stockbit.stockbit_regular.bbca','stockbit','stockbit_regular','idx_stock',
             'BBCA','BBCA.JK',1,'public_listed_snapshot','BBCA.JK','IDR','BBCA',
             'research_proxy',0,1
         );"
    ).unwrap();
    let scope = ForecastScope::StockbitIdx;
    let now = 1_800_000_000;
    let mut saved_schedule = schedule(scope, now, now, 0);
    saved_schedule.universe_json = "null".to_owned();

    let first = ensure_universe_snapshot(&connection, &mut saved_schedule, scope, now).unwrap();
    assert_eq!(first.len(), 1);
    connection.execute("UPDATE app.instruments SET is_active=0", []).unwrap();
    let retry = ensure_universe_snapshot(&connection, &mut saved_schedule, scope, now + 900).unwrap();
    assert_eq!(retry, first);
}

#[test]
fn empty_stockbit_universe_is_refreshed_after_registry_populates() {
    let connection = schedule_database();
    connection.execute_batch(
        "CREATE TABLE app.instruments (
             instrument_id TEXT,exchange_id TEXT,product_id TEXT,asset_category_id TEXT,
             symbol TEXT,storage_symbol TEXT,venue_verified INTEGER,listing_status TEXT,
             venue_symbol TEXT,quote_currency TEXT,underlying_symbol TEXT,price_source_policy TEXT,
             execution_supported INTEGER,is_active INTEGER
         );
         CREATE TABLE instrument_exclusions (
             exchange_id TEXT,asset_category_id TEXT,symbol TEXT,is_active INTEGER
         );"
    ).unwrap();
    let scope = ForecastScope::StockbitIdx;
    let now = 1_800_000_000;
    let mut saved = schedule(scope, now, now, 1);
    saved.universe_json = "[]".to_owned();

    assert!(ensure_universe_snapshot(&connection, &mut saved, scope, now)
        .unwrap()
        .is_empty());
    connection.execute(
        "INSERT INTO app.instruments VALUES(
            'stockbit.stockbit_regular.bbca','stockbit','stockbit_regular','idx_stock',
            'BBCA','BBCA.JK',1,'public_listed_snapshot','BBCA.JK','IDR','BBCA',
            'research_proxy',0,1
         )",
        [],
    ).unwrap();

    let refreshed = ensure_universe_snapshot(&connection, &mut saved, scope, now + 60).unwrap();

    assert_eq!(refreshed.len(), 1);
    assert_eq!(refreshed[0]["symbol"], "BBCA");
}

#[test]
fn exhausted_empty_stockbit_universe_waits_for_listing_recovery() {
    let connection = schedule_database();
    let scope = ForecastScope::StockbitIdx;
    let cutoff = local_day_start(6);
    let now = cutoff + FORECAST_CLOSE_GRACE_SECONDS + 4 * COVERAGE_RETRY_SECONDS;
    let mut saved = schedule(scope, cutoff, now, MAX_FORECAST_ATTEMPTS_PER_WINDOW);
    saved.status = "complete".to_owned();
    saved.last_attempt_at = now - 24 * 60 * 60;
    saved.universe_json = "[]".to_owned();
    saved.next_attempt_at = next_window_attempt_at(scope, cutoff);
    save_schedule(&connection, &saved, now).unwrap();

    let requeued = requeue_empty_stockbit_universe(&connection, scope, saved, now).unwrap();

    assert_eq!(requeued.status, "scheduled");
    assert_eq!(requeued.attempt_count, 0);
    assert_eq!(requeued.next_attempt_at, now + FORECAST_ERROR_RETRY_SECONDS);

    let mut after_coverage_refresh = requeued.clone();
    refresh_waiting_coverage_retry(&connection, &mut after_coverage_refresh, now).unwrap();

    assert_eq!(after_coverage_refresh.status, "scheduled");
    assert_eq!(
        after_coverage_refresh.next_attempt_at,
        now + FORECAST_ERROR_RETRY_SECONDS
    );
}

#[test]
fn scan_error_is_saved_with_a_retry_and_a_utf8_safe_size_limit() {
    let connection = schedule_database();
    let scope = ForecastScope::TokocryptoSpot;
    let cutoff = 1_800_000_000;
    let now = cutoff + FORECAST_CLOSE_GRACE_SECONDS;
    finish_attempt(
        &connection,
        schedule(scope, cutoff, now, 1),
        scope,
        Err("é".repeat(300)),
        now,
    )
    .unwrap();
    let saved = load_schedule(&connection, scope).unwrap().unwrap();
    assert_eq!(saved.status, "error");
    assert_eq!(saved.next_attempt_at, now + FORECAST_ERROR_RETRY_SECONDS);
    assert!(saved.last_error.len() <= MAX_FORECAST_ERROR_BYTES);
    assert_eq!(saved.last_error.chars().count(), 250);
}

#[test]
fn latest_result_includes_scope_schedule_and_observed_outcomes() {
    let connection = schedule_database();
    let scope = ForecastScope::TokocryptoSpot;
    let result = json!({
        "status":"INSUFFICIENT_COVERAGE",
        "scope_id":"tokocrypto_spot",
        "protocol_id":scope.protocol(),
        "target_kind":"calendar_24h",
        "forecast_target":"Next 24h close-to-close return (%)",
        "forecast_horizon_seconds":86400,
        "source_family":"tokocrypto_native",
        "data_provider":"tokocrypto",
        "price_basis":"venue_native",
        "as_of":1_800_000_000,
        "forecast_until":1_800_086_400,
        "eligible_count":20,
        "forecasted_count":10,
        "minimum_forecasted_count":16,
        "model":"Naive 24h momentum screen with a target projection floor",
        "target_move_pct":10.0,
        "model_description":"Unvalidated research.",
        "candidates":[]
    });
    connection.execute(
        "INSERT INTO app.gainer_forecast_schedule
             VALUES(?1,?2,1800000000,'waiting_for_coverage',2,1800000100,
                    1800001000,'',?3,'[]',1800000100)",
        params![scope.id(), scope.protocol(), serde_json::to_string(&result).unwrap()],
    ).unwrap();

    let latest = gainer_forecast_latest(&connection, scope).unwrap();
    assert_eq!(latest["scope_id"], "tokocrypto_spot");
    assert_eq!(latest["status"], "INSUFFICIENT_COVERAGE");
    assert_eq!(latest["schedule"]["status"], "waiting_for_coverage");
    assert_eq!(latest["schedule"]["attempt_count"], 2);
    assert_eq!(latest["schedule"]["max_attempts_per_window"], 15);
    assert_eq!(latest["schedule"]["next_scan_at"], 1_800_001_000);
    assert_eq!(latest["observed_outcomes"]["sample_count"], 0);
}

#[test]
fn insufficient_coverage_records_the_current_provisional_top_pick() {
    let connection = schedule_database();
    let scope = ForecastScope::StockbitIdx;
    let cutoff = 1_800_000_000;
    let provisional = |symbol: &str, return_pct: f64| {
        json!({
            "status":"INSUFFICIENT_COVERAGE",
            "provisional_candidate":{
                "instrument_id":format!("stockbit.stockbit_regular.{}",symbol.to_lowercase()),
                "forecast_return_pct":return_pct,
                "reference_bar_time":cutoff - 86_400,
                "reference_close":100.0
            }
        })
    };

    store_forecast_run(&connection, scope, cutoff, &provisional("AREA", 12.0), cutoff).unwrap();
    store_forecast_run(&connection, scope, cutoff, &provisional("BBCA", 8.0), cutoff + 60).unwrap();

    let saved: (String, i64, f64) = connection
        .query_row(
            "SELECT instrument_id,rank,predicted_return_pct
             FROM app.gainer_forecast_predictions
             WHERE scope_id=?1 AND forecast_cutoff=?2 AND settled_at IS NULL",
            params![scope.id(), cutoff],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(saved, ("stockbit.stockbit_regular.bbca".to_owned(), 1, 8.0));
}

#[test]
fn observed_outcomes_report_selected_top_pick_separately_from_top_five() {
    let connection = schedule_database();
    let scope = ForecastScope::StockbitIdx;
    connection.execute(
        "INSERT INTO app.gainer_forecast_predictions
            (scope_id,protocol_id,forecast_cutoff,instrument_id,rank,source,
             reference_bar_time,reference_close,predicted_return_pct,realized_return_pct,
             maximum_high_return_pct,created_at,settled_at)
         VALUES(?1,?2,1800000000,'stockbit.stockbit_regular.area',1,?3,
                1799913600,100.0,12.0,5.0,12.5,1800000000,1800100000),
               (?1,?2,1800000000,'stockbit.stockbit_regular.bbca',2,?3,
                1799913600,100.0,9.0,-2.0,8.0,1800000000,1800100000)",
        params![scope.id(), scope.protocol(), "stockbit_regular_yfinance_fallback"],
    ).unwrap();

    let outcomes = observed_outcomes(&connection, scope).unwrap();

    assert_eq!(outcomes["sample_count"], 2);
    assert_eq!(outcomes["positive_return_rate_pct"], 50.0);
    assert_eq!(outcomes["top_candidate_sample_count"], 1);
    assert_eq!(outcomes["top_candidate_mean_realized_return_pct"], 5.0);
    assert_eq!(outcomes["top_candidate_positive_return_rate_pct"], 100.0);
    assert_eq!(outcomes["top_candidate_target_observation_count"], 1);
    assert_eq!(outcomes["top_candidate_target_hit_count"], 1);
    assert_eq!(outcomes["top_candidate_target_hit_rate_pct"], 100.0);
    assert_eq!(outcomes["top_candidate_mean_maximum_high_return_pct"], 12.5);
}

#[test]
fn missing_scope_schedule_returns_a_due_time_without_fabricating_a_forecast() {
    let connection = schedule_database();
    let latest = gainer_forecast_latest(&connection, ForecastScope::StockbitIdx).unwrap();
    assert_eq!(latest["scope_id"], "stockbit_idx");
    assert_eq!(latest["status"], "SCHEDULED");
    assert!(latest["as_of"].is_null());
    assert!(latest["candidates"].as_array().unwrap().is_empty());
    assert_eq!(latest["schedule"]["status"], "scheduled");
    assert!(latest["schedule"]["next_scan_at"].as_i64().unwrap() > 0);
}
