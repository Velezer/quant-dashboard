use super::{
    api_error, has_json_content_type, read_post_body, respond_no_store, same_origin_request,
    RequestContext,
};
use crate::*;
use serde_json::{json, Value};
use std::sync::TryLockError;

const AURUM_EXCHANGE_ID: &str = "pluang";
const AURUM_PRODUCT_ID: &str = "pluang_commodities";
const AURUM_STORAGE_SYMBOL: &str = "XAUUSD-USD";
const AURUM_TIMEFRAME: &str = "15m";
const AURUM_BAR_DURATION_NS: i64 = 15 * quant_core::SECONDS_PER_MINUTE * NANOS_PER_SECOND;

pub(super) fn handle<'a>(request: RequestContext<'a>) -> Result<(), RequestContext<'a>> {
    if request.route != "/api/aurum/research" {
        return Err(request);
    }
    let RequestContext {
        stream,
        db,
        state,
        request_text,
        method,
        ..
    } = request;
    if method != "POST" {
        api_error(stream, "405 Method Not Allowed", "Use POST to run a gold baseline experiment.");
        return Ok(());
    }
    if !has_json_content_type(request_text) {
        api_error(stream, "415 Unsupported Media Type", "The research experiment requires application/json.");
        return Ok(());
    }
    if !same_origin_request(request_text) {
        api_error(stream, "403 Forbidden", "Run the research experiment from this dashboard origin.");
        return Ok(());
    }
    let payload: Value = match crate::wire::decode(&read_post_body(request_text)) {
        Ok(payload) => payload,
        Err(error) => {
            api_error(stream, "400 Bad Request", error);
            return Ok(());
        }
    };
    let Some(round_trip_cost_bps) = payload.get("round_trip_cost_bps").and_then(Value::as_f64)
    else {
        api_error(stream, "400 Bad Request", "Enter an all-in round-trip cost in basis points.");
        return Ok(());
    };
    if !round_trip_cost_bps.is_finite() || !(0.0..=250.0).contains(&round_trip_cost_bps) {
        api_error(stream, "400 Bad Request", "Round-trip costs must be between 0 and 250 basis points.");
        return Ok(());
    }
    let request_history_sync = payload
        .get("request_sync")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let _permit = match ENTRY_VALIDATION_WORK.try_lock() {
        Ok(permit) => permit,
        Err(TryLockError::Poisoned(error)) => error.into_inner(),
        Err(TryLockError::WouldBlock) => {
            api_error(stream, "503 Service Unavailable", "Another backtest is active. Retry the research experiment when it finishes.");
            return Ok(());
        }
    };
    let Some(connection) = (match open_market_history_for_symbol(db, AURUM_STORAGE_SYMBOL, false) {
        Ok(connection) => connection,
        Err(error) => {
            api_error(stream, "500 Internal Server Error", error);
            return Ok(());
        }
    }) else {
        if request_history_sync {
            queue_aurum_history_sync(stream, state);
        } else {
            respond_payload(stream, json!({
                "status": "no_history",
                "message": "No local XAUUSD history is stored yet. Load the registered 15-minute research history to continue.",
                "recovery_url": "/",
            }));
        }
        return Ok(());
    };

    let source = match selected_candle_source_for_product(
        &connection,
        AURUM_STORAGE_SYMBOL,
        AURUM_EXCHANGE_ID,
        AURUM_PRODUCT_ID,
        AURUM_TIMEFRAME,
    ) {
        Ok(Some(source)) => source,
        Ok(None) => {
            if request_history_sync {
                queue_aurum_history_sync(stream, state);
            } else {
                respond_payload(stream, json!({
                    "status": "no_history",
                    "message": "No local 15-minute XAUUSD research series is available yet.",
                    "recovery_url": "/",
                }));
            }
            return Ok(());
        }
        Err(error) => {
            api_error(stream, "500 Internal Server Error", error);
            return Ok(());
        }
    };
    let metadata = match load_product_candle_metadata(
        &connection,
        AURUM_STORAGE_SYMBOL,
        AURUM_EXCHANGE_ID,
        AURUM_PRODUCT_ID,
        AURUM_TIMEFRAME,
    ) {
        Ok(metadata) => metadata,
        Err(error) => {
            api_error(stream, "500 Internal Server Error", error);
            return Ok(());
        }
    };
    let candles = match load_series_candles_from_source_with_cap(
        &connection,
        AURUM_STORAGE_SYMBOL,
        AURUM_TIMEFRAME,
        aurum_research::MAX_AURUM_RESEARCH_BARS as i64,
        &source,
        MAX_AGGREGATION_SOURCE_CANDLES,
    ) {
        Ok(candles) => candles,
        Err(error) => {
            api_error(stream, "500 Internal Server Error", error);
            return Ok(());
        }
    };
    let current_time_ns = (now_secs() as i64).saturating_mul(NANOS_PER_SECOND);
    let candles = candles
        .into_iter()
        .filter(|bar| bar.time.saturating_add(AURUM_BAR_DURATION_NS) <= current_time_ns)
        .collect::<Vec<_>>();
    if request_history_sync && candles.len() < aurum_research::MIN_AURUM_EXPERIMENT_BARS {
        queue_aurum_history_sync(stream, state);
        return Ok(());
    }
    let mut result = match aurum_research::evaluate_aurum_baselines(&candles, round_trip_cost_bps) {
        Ok(result) => result,
        Err(error) => {
            api_error(stream, "400 Bad Request", error);
            return Ok(());
        }
    };
    let first_bar = candles.first();
    let latest_bar = candles.last();
    let age_seconds = latest_bar.map(|bar| {
        (current_time_ns.saturating_sub(bar.time.saturating_add(AURUM_BAR_DURATION_NS))
            / NANOS_PER_SECOND)
            .max(0)
    });
    let truncated = candles.len() == aurum_research::MAX_AURUM_RESEARCH_BARS;
    result["dataset"] = json!({
        "symbol": "XAUUSD",
        "storage_symbol": AURUM_STORAGE_SYMBOL,
        "exchange_id": AURUM_EXCHANGE_ID,
        "product_id": AURUM_PRODUCT_ID,
        "timeframe": AURUM_TIMEFRAME,
        "source": metadata["source"],
        "source_label": metadata["source_label"],
        "data_provider": metadata["data_provider"],
        "source_is_proxy": metadata["source_is_proxy"],
        "price_basis": metadata["price_basis"],
        "reference_symbol": if metadata["source_is_proxy"] == true { Value::from("GC=F") } else { Value::Null },
        "timezone": metadata["timezone"],
        "history_is_stale": metadata["is_stale"],
        "latest_error": metadata["error_reason"],
        "completed_bar_count": candles.len(),
        "sample_capped": truncated,
        "first_bar_time": first_bar.map(|bar| bar.time),
        "latest_completed_bar_time": latest_bar.map(|bar| bar.time.saturating_add(AURUM_BAR_DURATION_NS)),
        "latest_completed_bar_age_seconds": age_seconds,
        "checked_at": current_time_ns,
    });
    respond_payload(stream, result);
    Ok(())
}

fn queue_aurum_history_sync(stream: std::net::TcpStream, state: &AppState) {
    if !prioritize_aurum_history_sync(state) {
        respond_payload(stream, json!({
            "status": "sync_unavailable",
            "message": "Market-data sync is currently disabled. Check the dashboard market-data controls and retry when provider sync is available.",
            "recovery_url": "/",
        }));
        return;
    }
    respond_payload(stream, json!({
        "status": "sync_queued",
        "message": "Queued the registered Pluang Commodities XAUUSD 15-minute history sync. The source is Yahoo Finance GC=F research-proxy data, not a Pluang quote.",
        "exchange_id": AURUM_EXCHANGE_ID,
        "product_id": AURUM_PRODUCT_ID,
        "symbol": AURUM_STORAGE_SYMBOL,
        "timeframe": AURUM_TIMEFRAME,
        "reference_symbol": "GC=F",
    }));
}

fn prioritize_aurum_history_sync(state: &AppState) -> bool {
    if !provider_sync_enabled() {
        return false;
    }
    state.prioritize_chart_sync(
        AURUM_STORAGE_SYMBOL,
        AURUM_TIMEFRAME,
        AURUM_TIMEFRAME,
        aurum_research::MAX_AURUM_RESEARCH_BARS,
    );
    true
}

fn respond_payload(stream: std::net::TcpStream, payload: Value) {
    respond_no_store(stream, crate::wire::encode(&payload).unwrap_or_default(), "200 OK");
}

#[cfg(test)]
#[path = "aurum_research_tests.rs"]
mod tests;
