use super::{api_error, parse_query, respond, respond_no_store, RequestContext};
use crate::*;

fn completed_gauge_candles(candles: &[Candle], current_time_ns: i64) -> Vec<&Candle> {
    candles
        .iter()
        .filter(|bar| {
            bar.time
                .saturating_add(15 * quant_core::SECONDS_PER_MINUTE * NANOS_PER_SECOND)
                <= current_time_ns
        })
        .collect()
}

fn completed_gauge_age_seconds(
    completed_candles: &[&Candle],
    current_time_ns: i64,
) -> Option<i64> {
    completed_candles.last().map(|bar| {
        current_time_ns
            .saturating_sub(bar.time)
            .max(0)
            / NANOS_PER_SECOND
    })
}

fn completed_gauge_data_is_stale(
    age_seconds: Option<i64>,
    storage_symbol: &str,
    timeframe: &str,
) -> bool {
    age_seconds.map_or(true, |age| {
        age > freshness_threshold_seconds(storage_symbol, timeframe)
    })
}

#[cfg(test)]
#[path = "calculations_xauusd_gauge_tests.rs"]
mod xauusd_gauge_tests;

pub(super) fn load_calculation_chart_history(
    connection: &rusqlite::Connection,
    storage_symbol: &str,
    timeframe: &str,
    limit: i64,
    exchange: &str,
    product_id: &str,
    use_chart_reference_source: bool,
) -> Result<(Vec<Candle>, Value), rusqlite::Error> {
    let shared_chart_source = if use_chart_reference_source && !product_id.trim().is_empty() {
        selected_shared_chart_reference_source(
            connection,
            storage_symbol,
            exchange,
            product_id,
            timeframe,
        )
        .ok()
        .flatten()
    } else {
        None
    };
    let (candles, metadata) = if let Some(source) = shared_chart_source.as_deref() {
        (
            load_series_candles_from_source(connection, storage_symbol, timeframe, limit, source)?,
            load_series_metadata_from_source(
                connection,
                storage_symbol,
                timeframe,
                false,
                source,
            ),
        )
    } else if product_id.trim().is_empty() {
        (
            load_series_candles_for_exchange(
                connection,
                storage_symbol,
                timeframe,
                limit,
                exchange,
            )?,
            load_series_metadata_for_exchange(
                connection,
                storage_symbol,
                timeframe,
                false,
                exchange,
            ),
        )
    } else {
        (
            load_series_candles_for_product(
                connection,
                storage_symbol,
                timeframe,
                limit,
                exchange,
                product_id,
            )?,
            load_product_candle_metadata(
                connection,
                storage_symbol,
                exchange,
                product_id,
                timeframe,
            ),
        )
    };
    let mut freshness = metadata.unwrap_or_else(|error| {
        serde_json::json!({
            "exists": false,
            "requested_timeframe": timeframe,
            "storage_timeframe": timeframe,
            "is_stale": true,
            "warning": format!("Unable to read local history metadata: {error}"),
        })
    });
    if shared_chart_source.is_some() {
        freshness["chart_reference_notice"] = serde_json::json!(
            "Chart uses shared Spot reference candles for Spot and Futures; signal scores may use a different source."
        );
    }
    Ok((candles, freshness))
}

pub(super) fn handle<'a>(request: RequestContext<'a>) -> Result<(), RequestContext<'a>> {
    let RequestContext {
        stream,
        db,
        path,
        route,
        ..
    } = request;
    let query = parse_query(path);
    if route == "/api/compute/xauusd-gauge"
        && (query.symbol != "XAUUSD"
            || !query.venue.eq_ignore_ascii_case("pluang")
            || query.product_id != "pluang_commodities"
            || query.storage_symbol != "XAUUSD-USD"
            || query.asset_class != "commodity_derivative"
            || query.timeframe != "15m")
    {
        api_error(
            stream,
            "400 Bad Request",
            "the XAUUSD gauge requires the registered Pluang Commodities 15m research series",
        );
        return Ok(());
    }
    if route == "/api/compute/risk" {
        let (entry_price, stop_loss) = match (query.entry_price, query.stop_loss) {
            (Some(entry), Some(stop)) if entry > 0.0 && stop > 0.0 => (entry, stop),
            _ => {
                api_error(
                    stream,
                    "400 Bad Request",
                    "entry_price and stop_loss are required and must be positive",
                );
                return Ok(());
            }
        };
        let request = PositionSizeRequest {
            venue: query.venue.clone(),
            entry_price,
            stop_loss,
            asset_class: query.asset_class.clone(),
            direction: query.direction.clone(),
            equity: query.initial_equity,
            available_cash: query.available_cash,
            atr: query.atr,
            leverage: query.leverage,
            win_rate: query.win_rate,
            payoff: query.payoff,
            sizing_model: query.sizing_model.clone(),
            current_equity: query.current_equity,
            peak_equity: query.peak_equity,
        };
        let result = calculate_position_size(&request);
        respond(
            stream,
            crate::wire::encode(&serde_json::json!({
                "status": "ok",
                "service": "rust_quant_engine",
                "version": SERVICE_VERSION,
                "symbol": query.symbol,
                "venue": query.venue,
                "asset_class": query.asset_class,
                "request": request,
                "position_size": result,
                "explainability": [
                    "Risk budget is computed from equity and the configured sizing model.",
                    "Physical quantity is quantized to venue rules before final approval.",
                    "Futures liquidation price and stop-loss ordering are checked before approval.",
                    "This endpoint uses no fabricated funding, mark price, or order-book data."
                ]
            }))
            .unwrap_or_default(),
            "200 OK",
        );
        return Ok(());
    }
    if query.symbol.is_empty() {
        api_error(stream, "400 Bad Request", "symbol is required");
        return Ok(());
    }
    let connection = match open_db_minimal(db) {
        Ok(connection) => connection,
        Err(error) => {
            api_error(stream, "400 Bad Request", error);
            return Ok(());
        }
    };
    let storage_symbol = if query.storage_symbol.trim().is_empty() {
        match resolve_candle_storage_symbol(
            &connection,
            &query.venue,
            &query.symbol,
            Some(&query.asset_class),
        ) {
            Ok(symbol) => symbol,
            Err(error) => {
                api_error(stream, "500 Internal Server Error", error);
                return Ok(());
            }
        }
    } else {
        match resolve_registered_candle_storage_symbol(
            &connection,
            &query.venue,
            &query.product_id,
            &query.storage_symbol,
        ) {
            Ok(Some(symbol)) => symbol,
            Ok(None) => {
                api_error(
                    stream,
                    "400 Bad Request",
                    "storage_symbol is not an active registered ticker for this app",
                );
                return Ok(());
            }
            Err(error) => {
                api_error(stream, "500 Internal Server Error", error);
                return Ok(());
            }
        }
    };
    let market_connection = match open_market_history_for_symbol(db, &storage_symbol, false) {
        Ok(connection) => connection,
        Err(error) => {
            api_error(stream, "503 Service Unavailable", error);
            return Ok(());
        }
    };
    let market_connection = market_connection.as_ref();
    let is_daily_tsmom = matches!(
        query.strategy.as_str(),
        "idx_stockbit_time_series_momentum_swing" | "stockbit_tsmom_swing"
    );
    let minimum_signal_history_bars = quant_core::NadarayaWatsonEnvelopeConfig::default()
        .minimum_endpoint_envelope_bars()
        .max(if is_daily_tsmom { 253 } else { 0 }) as i64;
    let load_limit = if route == "/api/chart/candles" || route == "/api/compute/indicators" {
        MAX_CANDLES
    } else if route == "/api/compute/xauusd-gauge" {
        query
            .limit
            .clamp(quant_core::ENTRY_SCORE_MINIMUM_HISTORY_BARS as i64, 500)
    } else if route == "/api/compute/signals" {
        query
            .limit
            .max(minimum_signal_history_bars)
            .min(MAX_CANDLES)
    } else {
        query.limit
    };

    // Chart reads are local-only. Provider access belongs to the explicit
    // scan/refresh flow so a chart cannot block on a network retry or mutate
    // its own history while the user is changing timeframes. The returned
    // series metadata exposes the precise last bar, age, and sync failure.
    let (mut candles, freshness) = if let Some(market_connection) = market_connection {
        match load_calculation_chart_history(
            market_connection,
            &storage_symbol,
            &query.timeframe,
            load_limit,
            &query.venue,
            &query.product_id,
            route == "/api/chart/candles" || route == "/api/compute/indicators",
        ) {
            Ok(history) => history,
            Err(error) => {
                api_error(stream, "503 Service Unavailable", error);
                return Ok(());
            }
        }
    } else {
        (
            Vec::new(),
            serde_json::json!({
                "exists": false,
                "requested_timeframe": query.timeframe,
                "storage_timeframe": query.timeframe,
                "is_stale": true,
                "warning": "Ticker history database is missing",
                "recovery": "Use the retry action after market history is restored",
            }),
        )
    };

    if route == "/api/compute/signals" {
        if matches!(
            query.strategy.as_str(),
            "idx_stockbit_time_series_momentum_swing" | "stockbit_tsmom_swing"
        ) && query.timeframe != "1d"
        {
            api_error(
                stream,
                "400 Bad Request",
                "Stockbit 12–1 month momentum research requires daily candles",
            );
            return Ok(());
        }
        if matches!(
            query.strategy.as_str(),
            "idx_stockbit_opening_range_momentum" | "stockbit_orb_momentum"
        ) && query.timeframe != "15m"
        {
            api_error(
                stream,
                "400 Bad Request",
                "Stockbit opening-range momentum research requires 15m candles",
            );
            return Ok(());
        }
        if matches!(
            query.strategy.as_str(),
            "idx_stockbit_first_half_hour_momentum"
                | "stockbit_first_half_hour_momentum"
                | "idx_stockbit_time_of_day_momentum"
                | "stockbit_time_of_day_momentum"
        ) && query.timeframe != "15m"
        {
            api_error(
                stream,
                "400 Bad Request",
                "Stockbit intraday momentum research requires 15m candles",
            );
            return Ok(());
        }
        if is_pintu_golden_cross_strategy(&query.strategy)
            && query.timeframe != PINTU_GOLDEN_CROSS_TIMEFRAME
        {
            api_error(
                stream,
                "400 Bad Request",
                "Pintu Futures 15m golden-cross research with 1h DSS oversold in the prior 24 hours, recent 15m DSS extreme turn, bullish MSS, and 3R minimum requires 15m candles",
            );
            return Ok(());
        }
        let bars: Vec<_> = candles
            .iter()
            .map(|candle| StrategyBar {
                time: candle.time,
                open: candle.open,
                high: candle.high,
                low: candle.low,
                close: candle.close,
                volume: candle.volume,
            })
            .collect();
        let signals = match query.strategy.as_str() {
            "pintu_futures_day_trade" | "pintu" | "pintu_futures" => {
                generate_pintu_signals(&bars, PintuStrategyConfig::default())
            }
            strategy if is_pintu_golden_cross_strategy(strategy) => {
                generate_pintu_golden_cross_signals(&bars, PintuGoldenCrossConfig::default())
            }
            strategy if is_tokocrypto_confluence_strategy(strategy) => {
                generate_tokocrypto_confluence_signals(&bars, TokocryptoConfluenceConfig::default())
            }
            "idx_stockbit_day_trade" | "stockbit" | "idx" => {
                generate_idx_signals(&bars, IdxStrategyConfig::default())
            }
            "idx_stockbit_swing" | "stockbit_swing" => {
                generate_idx_signals(&bars, IdxStrategyConfig::swing())
            }
            "idx_stockbit_time_series_momentum_swing" | "stockbit_tsmom_swing" => {
                generate_idx_time_series_momentum_signals(
                    &bars,
                    IdxTimeSeriesMomentumConfig::default(),
                )
            }
            "idx_stockbit_opening_range_momentum" | "stockbit_orb_momentum" => {
                generate_idx_opening_range_signals(&bars, IdxOpeningRangeConfig::default())
            }
            "idx_stockbit_first_half_hour_momentum" | "stockbit_first_half_hour_momentum" => {
                generate_idx_first_half_hour_momentum_signals(
                    &bars,
                    IdxIntradayMomentumConfig::default(),
                )
            }
            "idx_stockbit_time_of_day_momentum" | "stockbit_time_of_day_momentum" => {
                generate_idx_time_of_day_momentum_signals(
                    &bars,
                    IdxIntradayMomentumConfig::default(),
                )
            }
            "multibagger" | "stockbit_multibagger" => {
                generate_idx_signals(&bars, IdxStrategyConfig::default())
            }
            strategy => {
                api_error(
                    stream,
                    "400 Bad Request",
                    format!("unsupported strategy: {strategy}"),
                );
                return Ok(());
            }
        };
        respond(
            stream,
            crate::wire::encode(&serde_json::json!({
                "service": "rust_quant_engine",
                "version": SERVICE_VERSION,
                "symbol": query.symbol,
                "timeframe": query.timeframe,
                "strategy": query.strategy,
                "count": signals.len(),
                "signals": signals,
            }))
            .unwrap_or_default(),
            "200 OK",
        );
        return Ok(());
    }
    let indicator_settings = ChartIndicatorSettings::default();
    if route == "/api/compute/indicators" {
        attach_dss(&mut candles, &query.dss);
        indicator_settings.attach(&mut candles);
    }
    let response_limit = if route == "/api/compute/xauusd-gauge" {
        load_limit
    } else {
        query.limit
    };
    trim_candles(&mut candles, response_limit);

    if route == "/api/chart/candles" && candles.len() < MIN_CHART_CANDLES {
        let mut response = freshness;
        if let Some(object) = response.as_object_mut() {
            object.insert("status".into(), serde_json::json!("insufficient_data"));
            object.insert(
                "warning".into(),
                serde_json::json!(format!(
                    "At least {MIN_CHART_CANDLES} chronological candles are required to render a chart"
                )),
            );
        }
        respond(
            stream,
            crate::wire::encode(&serde_json::json!({
                "service": "rust_quant_engine",
                "version": SERVICE_VERSION,
                "symbol": query.symbol,
                "timeframe": query.timeframe,
                "storage_mode": "sqlite_local_history",
                "status": "insufficient_data",
                "provider_sync_allowed": provider_sync_enabled(),
                "provider_sync_by_exchange": provider_sync_by_exchange(),
                "provider_fallback_by_exchange": provider_fallback_by_exchange(),
                "series": response,
                "count": candles.len(),
                "candles": super::chart_market_bars(&candles),
            }))
            .unwrap_or_default(),
            "200 OK",
        );
        return Ok(());
    }

    if route == "/api/compute/xauusd-gauge" {
        let minimum_history_bars = quant_core::ENTRY_SCORE_MINIMUM_HISTORY_BARS;
        let current_time_ns = (now_secs() as i64).saturating_mul(NANOS_PER_SECOND);
        let completed_candles = completed_gauge_candles(&candles, current_time_ns);
        let bars = completed_candles
            .iter()
            .map(|candle| StrategyBar {
                time: candle.time,
                open: candle.open,
                high: candle.high,
                low: candle.low,
                close: candle.close,
                volume: candle.volume,
            })
            .collect::<Vec<_>>();
        let score = if bars.len() >= minimum_history_bars {
            quant_core::combined_entry_score(&bars, quant_core::FOUR_INDICATOR_EQUAL_WEIGHTS)
                .filter(|score| score.total_score.is_finite())
        } else {
            None
        };
        let components = score.as_ref().map(|score| {
            score
                .components
                .iter()
                .map(|component| {
                    serde_json::json!({
                        "indicator": component.indicator,
                        "state": component.state,
                        "points": component.points,
                        "weight_points": component.weight_points,
                        "weighted_points": component.weighted_points,
                        "value": component.value,
                    })
                })
                .collect::<Vec<_>>()
        });
        let direction = score.as_ref().map_or("NEUTRAL", |score| {
            quant_core::entry_score_direction(
                score.total_score,
                quant_core::SIX_INDICATOR_MINIMUM_SCORE_OUT_OF_60,
                true,
            )
            .unwrap_or("NEUTRAL")
        });
        let score_json = score.as_ref().map(|score| {
            serde_json::json!({
                "value": score.total_score,
                "minimum_directional_score": quant_core::SIX_INDICATOR_MINIMUM_SCORE_OUT_OF_60,
                "scale_min": -quant_core::SIX_INDICATOR_SCORE_SCALE_MAX,
                "scale_max": quant_core::SIX_INDICATOR_SCORE_SCALE_MAX,
                "direction": direction,
                "components": components,
            })
        });
        let status = if score.is_some() {
            "ok"
        } else if bars.len() < minimum_history_bars && !completed_candles.is_empty() {
            "insufficient_data"
        } else {
            "unavailable"
        };
        let source_sync_failed = freshness["last_error"]
            .as_str()
            .is_some_and(|message| !message.trim().is_empty());
        let latest_completed_bar_age_seconds =
            completed_gauge_age_seconds(&completed_candles, current_time_ns);
        let completed_data_is_stale = completed_gauge_data_is_stale(
            latest_completed_bar_age_seconds,
            &storage_symbol,
            &query.timeframe,
        );
        let data_status = if completed_data_is_stale {
            "stale"
        } else if source_sync_failed {
            "sync_error"
        } else {
            "current"
        };
        respond_no_store(
            stream,
            crate::wire::encode(&serde_json::json!({
                "service": "rust_quant_engine",
                "version": SERVICE_VERSION,
                "status": status,
                "data_status": data_status,
                "symbol": query.symbol,
                "timeframe": query.timeframe,
                "storage_mode": "sqlite_local_history",
                "instrument": "Pluang Commodities XAUUSD",
                "reference_symbol": "GC=F",
                "reference_provider": "Yahoo Finance",
                "reference_type": "research_proxy",
                "validation_status": "UNVALIDATED",
                "model": {
                    "id": quant_core::ENTRY_SCORE_MODEL_ID,
                    "minimum_history_bars": minimum_history_bars,
                    "score_scale_min": -quant_core::SIX_INDICATOR_SCORE_SCALE_MAX,
                    "score_scale_max": quant_core::SIX_INDICATOR_SCORE_SCALE_MAX,
                    "minimum_directional_score": quant_core::SIX_INDICATOR_MINIMUM_SCORE_OUT_OF_60,
                },
                "score": score_json,
                "bars_used": bars.len(),
                "latest_completed_bar_age_seconds": latest_completed_bar_age_seconds,
                "latest_completed_bar_time": completed_candles.last().map(|bar| {
                    bar.time.saturating_add(
                        15 * quant_core::SECONDS_PER_MINUTE * NANOS_PER_SECOND,
                    )
                }),
                "latest_price": completed_candles.last().map(|bar| bar.close),
                "series": freshness,
                "checked_at": current_time_ns,
                "warning": if status == "unavailable" && completed_candles.is_empty() {
                    Some("No completed 15-minute GC=F research candles are available yet.")
                } else if status == "insufficient_data" {
                    Some("At least 50 completed 15-minute candles are required for this score.")
                } else if status == "unavailable" {
                    Some("The combined score could not be calculated from the stored candles.")
                } else {
                    None
                },
            }))
            .unwrap_or_default(),
            "200 OK",
        );
        return Ok(());
    }

    if route == "/api/compute/indicators" {
        let points: Vec<_> = candles
            .iter()
            .map(|candle| {
                serde_json::json!({
                    "time": candle.time,
                    "dss": candle.dss,
                    "trigger": candle.trigger,
                    "gradient": candle.gradient,
                    "indicators": &candle.indicators,
                })
            })
            .collect();
        respond(
            stream,
            crate::wire::encode(&serde_json::json!({
                "service": "rust_quant_engine",
                "version": SERVICE_VERSION,
                "symbol": query.symbol,
                "timeframe": query.timeframe,
                "storage_mode": "sqlite_local_history",
                "provider_sync_allowed": provider_sync_enabled(),
                "provider_sync_by_exchange": provider_sync_by_exchange(),
                "provider_fallback_by_exchange": provider_fallback_by_exchange(),
                "series": freshness,
                "count": points.len(),
                "config": query.dss,
                "indicator_config": indicator_settings.metadata(),
                "points": points,
            }))
            .unwrap_or_default(),
            "200 OK",
        );
    } else {
        respond(
            stream,
            crate::wire::encode(&serde_json::json!({
                "service": "rust_quant_engine",
                "version": SERVICE_VERSION,
                "symbol": query.symbol,
                "timeframe": query.timeframe,
                "storage_mode": "sqlite_local_history",
                "provider_sync_allowed": provider_sync_enabled(),
                "provider_sync_by_exchange": provider_sync_by_exchange(),
                "provider_fallback_by_exchange": provider_fallback_by_exchange(),
                "series": freshness,
                "count": candles.len(),
                "candles": super::chart_market_bars(&candles),
            }))
            .unwrap_or_default(),
            "200 OK",
        );
    }
    Ok(())
}
