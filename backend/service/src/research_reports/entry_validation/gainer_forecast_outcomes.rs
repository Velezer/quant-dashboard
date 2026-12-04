use super::*;

pub(super) fn next_stockbit_target_candle(
    market: &Connection,
    symbol: &str,
    reference_bar_time: i64,
    now: i64,
) -> Result<Option<(i64, f64, f64, f64)>, rusqlite::Error> {
    let from_time = reference_bar_time
        .saturating_mul(NANOS_PER_SECOND)
        .saturating_add(1);
    let to_time = now
        .saturating_mul(NANOS_PER_SECOND)
        .min(from_time.saturating_add(MAX_STOCKBIT_TARGET_CANDLES * NANOS_PER_DAY));
    let bars = load_series_candles_from_source_between_with_cap(
        market,
        symbol,
        STOCKBIT_TIMEFRAME,
        MAX_STOCKBIT_TARGET_CANDLES,
        STOCKBIT_SOURCE,
        MAX_AGGREGATION_SOURCE_CANDLES,
        from_time,
        to_time,
    )?;
    Ok(bars.into_iter().find_map(|bar| {
        (valid_candle(&bar)
            && bar.time.saturating_add(STOCKBIT_SESSION_CLOSE_NS_AFTER_LOCAL_MIDNIGHT) <= to_time)
        .then_some((bar.time, bar.close, bar.high, bar.low))
    }))
}

fn tokocrypto_target_outcome(
    market: &Connection,
    symbol: &str,
    forecast_cutoff: i64,
    reference_close: f64,
    now: i64,
) -> Result<Option<(i64, f64, f64, f64)>, rusqlite::Error> {
    let horizon_seconds = FORECAST_HORIZON_NS / NANOS_PER_SECOND;
    if now < forecast_cutoff.saturating_add(horizon_seconds) {
        return Ok(None);
    }
    let from_time = forecast_cutoff.saturating_mul(NANOS_PER_SECOND);
    let to_time = forecast_cutoff
        .saturating_add(horizon_seconds)
        .saturating_mul(NANOS_PER_SECOND);
    let bar_ns = timeframe_duration_ns(TOKOCRYPTO_FORECAST_TIMEFRAME)
        .expect("Tokocrypto forecast interval");
    let required_bars = horizon_seconds / (bar_ns / NANOS_PER_SECOND);
    let bars = load_candles_from_source_between(
        market,
        symbol,
        TOKOCRYPTO_FORECAST_TIMEFRAME,
        required_bars,
        SOURCE,
        from_time,
        to_time,
    )?;
    if bars.len() != required_bars as usize
        || bars.iter().enumerate().any(|(index, bar)| {
            bar.time != from_time.saturating_add(index as i64 * bar_ns) || !valid_candle(bar)
        })
    {
        return Ok(None);
    }
    let Some(target_bar) = bars.last() else {
        return Ok(None);
    };
    let maximum_high = bars
        .iter()
        .map(|bar| bar.high)
        .max_by(f64::total_cmp)
        .unwrap_or_default();
    let minimum_low = bars
        .iter()
        .map(|bar| bar.low)
        .min_by(f64::total_cmp)
        .unwrap_or_default();
    let realized_return_pct = (target_bar.close / reference_close - 1.0) * 100.0;
    let maximum_high_return_pct = (maximum_high / reference_close - 1.0) * 100.0;
    let minimum_low_return_pct = (minimum_low / reference_close - 1.0) * 100.0;
    if realized_return_pct.is_finite()
        && maximum_high_return_pct.is_finite()
        && minimum_low_return_pct.is_finite()
    {
        Ok(Some((
            target_bar.time,
            realized_return_pct,
            maximum_high_return_pct,
            minimum_low_return_pct,
        )))
    } else {
        Ok(None)
    }
}

pub(super) fn settle_forecast_outcomes(
    connection: &Connection,
    directory: &str,
    scope: ForecastScope,
    now: i64,
) -> Result<usize, rusqlite::Error> {
    const MAX_OUTCOMES_PER_TICK: usize = 100;
    let pending = {
        let mut statement = connection.prepare(
            "SELECT forecast_cutoff,instrument_id,reference_bar_time,reference_close
             FROM app.gainer_forecast_predictions
             WHERE scope_id=?1 AND protocol_id=?2 AND settled_at IS NULL
             ORDER BY forecast_cutoff,instrument_id LIMIT ?3",
        )?;
        let rows = statement.query_map(
            params![scope.id(), scope.protocol(), MAX_OUTCOMES_PER_TICK as i64],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, f64>(3)?,
                ))
            },
        )?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let mut settled = 0;
    for (forecast_cutoff, instrument_id, reference_bar_time, reference_close) in pending {
        let storage_symbol: Option<String> = connection
            .query_row(
                "SELECT storage_symbol FROM app.instruments WHERE instrument_id=?1",
                [&instrument_id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(storage_symbol) = storage_symbol else {
            continue;
        };
        let Some(market) = open_market_history_for_symbol(directory, &storage_symbol, false)? else {
            continue;
        };
        if !forecast_source_metadata_matches(&market, scope, &storage_symbol, &instrument_id)? {
            continue;
        }
        let outcome = if scope == ForecastScope::TokocryptoSpot {
            tokocrypto_target_outcome(
                &market,
                &storage_symbol,
                forecast_cutoff,
                reference_close,
                now,
            )?
        } else {
            next_stockbit_target_candle(&market, &storage_symbol, reference_bar_time, now)?.map(
                |(target_bar_time_ns, target_close, target_high, target_low)| {
                    (
                        target_bar_time_ns,
                        (target_close / reference_close - 1.0) * 100.0,
                        (target_high / reference_close - 1.0) * 100.0,
                        (target_low / reference_close - 1.0) * 100.0,
                    )
                },
            )
        };
        let Some((
            target_bar_time_ns,
            realized_return_pct,
            maximum_high_return_pct,
            minimum_low_return_pct,
        )) = outcome
        else {
            continue;
        };
        if !realized_return_pct.is_finite()
            || !maximum_high_return_pct.is_finite()
            || !minimum_low_return_pct.is_finite()
        {
            continue;
        }
        connection.execute(
            "UPDATE app.gainer_forecast_predictions
             SET target_bar_time=?1,realized_return_pct=?2,maximum_high_return_pct=?3,
                 minimum_low_return_pct=?4,settled_at=?5
             WHERE scope_id=?6 AND protocol_id=?7 AND forecast_cutoff=?8
               AND instrument_id=?9 AND settled_at IS NULL",
            params![
                target_bar_time_ns / NANOS_PER_SECOND,
                realized_return_pct,
                maximum_high_return_pct,
                minimum_low_return_pct,
                now,
                scope.id(),
                scope.protocol(),
                forecast_cutoff,
                instrument_id,
            ],
        )?;
        settled += 1;
    }
    Ok(settled)
}

pub(super) fn observed_outcomes(
    connection: &Connection,
    scope: ForecastScope,
) -> Result<Value, rusqlite::Error> {
    let (count, average_return, positive_count, latest_settled_at): (
        i64,
        Option<f64>,
        i64,
        Option<i64>,
    ) = connection.query_row(
        "SELECT COUNT(*),AVG(realized_return_pct),
                SUM(CASE WHEN realized_return_pct>0 THEN 1 ELSE 0 END),MAX(settled_at)
         FROM app.gainer_forecast_predictions
         WHERE scope_id=?1 AND protocol_id=?2 AND settled_at IS NOT NULL",
        params![scope.id(), scope.protocol()],
        |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get::<_, Option<i64>>(2)?.unwrap_or(0),
                row.get(3)?,
            ))
        },
    )?;
    let (top_count, top_average, top_positive_count, top_latest_settled_at): (
        i64,
        Option<f64>,
        i64,
        Option<i64>,
    ) = connection.query_row(
        "SELECT COUNT(*),AVG(realized_return_pct),
                SUM(CASE WHEN realized_return_pct>0 THEN 1 ELSE 0 END),MAX(settled_at)
         FROM app.gainer_forecast_predictions
         WHERE scope_id=?1 AND protocol_id=?2 AND rank=1 AND settled_at IS NOT NULL",
        params![scope.id(), scope.protocol()],
        |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get::<_, Option<i64>>(2)?.unwrap_or(0),
                row.get(3)?,
            ))
        },
    )?;
    let (target_observation_count, target_hit_count, average_target_excursion_return_pct) =
        if let Some(target_move_pct) = scope.target_move_pct() {
            if scope.is_loser() {
                connection.query_row(
                    "SELECT COUNT(minimum_low_return_pct),
                            SUM(CASE WHEN minimum_low_return_pct<=?3 THEN 1 ELSE 0 END),
                            AVG(minimum_low_return_pct)
                     FROM app.gainer_forecast_predictions
                     WHERE scope_id=?1 AND protocol_id=?2 AND rank=1 AND settled_at IS NOT NULL
                       AND minimum_low_return_pct IS NOT NULL",
                    params![scope.id(), scope.protocol(), target_move_pct],
                    |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, Option<i64>>(1)?.unwrap_or(0),
                            row.get::<_, Option<f64>>(2)?,
                        ))
                    },
                )?
            } else {
                connection.query_row(
                    "SELECT COUNT(maximum_high_return_pct),
                            SUM(CASE WHEN maximum_high_return_pct>=?3 THEN 1 ELSE 0 END),
                            AVG(maximum_high_return_pct)
                     FROM app.gainer_forecast_predictions
                     WHERE scope_id=?1 AND protocol_id=?2 AND rank=1 AND settled_at IS NOT NULL
                       AND maximum_high_return_pct IS NOT NULL",
                    params![scope.id(), scope.protocol(), target_move_pct],
                    |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, Option<i64>>(1)?.unwrap_or(0),
                            row.get::<_, Option<f64>>(2)?,
                        ))
                    },
                )?
            }
        } else {
            (0, 0, None)
        };
    let mean_minimum_low_return_pct: Option<f64> = if scope.is_loser() {
        connection.query_row(
            "SELECT AVG(minimum_low_return_pct) FROM app.gainer_forecast_predictions
             WHERE scope_id=?1 AND protocol_id=?2 AND rank=1 AND settled_at IS NOT NULL
               AND minimum_low_return_pct IS NOT NULL",
            params![scope.id(), scope.protocol()],
            |row| row.get(0),
        )?
    } else {
        None
    };
    Ok(json!({
        "sample_count": count,
        "mean_realized_return_pct": average_return,
        "positive_return_rate_pct": (count > 0).then_some(positive_count as f64 * 100.0 / count as f64),
        "latest_settled_at": latest_settled_at,
        "top_candidate_sample_count": top_count,
        "top_candidate_mean_realized_return_pct": top_average,
        "top_candidate_positive_return_rate_pct": (top_count > 0)
            .then_some(top_positive_count as f64 * 100.0 / top_count as f64),
        "top_candidate_latest_settled_at": top_latest_settled_at,
        "target_move_pct": scope.target_move_pct(),
        "top_candidate_target_observation_count": target_observation_count,
        "top_candidate_target_hit_count": target_hit_count,
        "top_candidate_target_hit_rate_pct": (target_observation_count > 0)
            .then_some(target_hit_count as f64 * 100.0 / target_observation_count as f64),
        "top_candidate_mean_maximum_high_return_pct": if scope.is_loser() {
            None
        } else {
            average_target_excursion_return_pct
        },
        "top_candidate_mean_minimum_low_return_pct": mean_minimum_low_return_pct,
        "status": "PROSPECTIVE_RESEARCH",
    }))
}
