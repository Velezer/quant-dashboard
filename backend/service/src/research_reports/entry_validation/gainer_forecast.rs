use super::*;
use crate::tokocrypto_storage::SOURCE;

#[path = "gainer_forecast_outcomes.rs"]
mod outcomes;

pub(super) fn settle_forecast_outcomes(
    connection: &Connection,
    directory: &str,
    scope: ForecastScope,
    now: i64,
) -> Result<usize, rusqlite::Error> {
    outcomes::settle_forecast_outcomes(connection, directory, scope, now)
}

pub(super) fn observed_outcomes(
    connection: &Connection,
    scope: ForecastScope,
) -> Result<Value, rusqlite::Error> {
    outcomes::observed_outcomes(connection, scope)
}

pub(super) const TOKOCRYPTO_FORECAST_TIMEFRAME: &str = "15m";
pub(super) const TOKOCRYPTO_FORECAST_PROTOCOL: &str =
    "tokocrypto_native_15m_momentum_10pct_target_next_24h_forecast_v4";
pub(super) const STOCKBIT_FORECAST_PROTOCOL: &str =
    "stockbit_yahoo_momentum_10pct_target_next_idx_session_return_forecast_v3";
pub(super) const STOCKBIT_LOSER_FORECAST_PROTOCOL: &str =
    "stockbit_yahoo_momentum_loser_10pct_target_next_idx_session_return_forecast_v1";

const FORECAST_HORIZON_NS: i64 = 24 * 60 * 60 * NANOS_PER_SECOND;
const FORECAST_TARGET_MOVE_PCT: f64 = 10.0;
const STOCKBIT_TIMEFRAME: &str = "1d";
const STOCKBIT_SOURCE: &str = "stockbit_regular_yfinance_fallback";
const STOCKBIT_MAX_BAR_AGE_NS: i64 = 5 * NANOS_PER_DAY;
const STOCKBIT_HISTORY_NS: i64 = 30 * NANOS_PER_DAY;
const MAX_STOCKBIT_TARGET_CANDLES: i64 = 32;
const STOCKBIT_SESSION_CLOSE_NS_AFTER_LOCAL_MIDNIGHT: i64 =
    16 * 60 * 60 * NANOS_PER_SECOND + 15 * 60 * NANOS_PER_SECOND;
const UNIVERSE_LIMIT: usize = 1_000;
const MIN_COVERAGE_PCT: usize = 80;
const MIN_COVERAGE_PAIRS: usize = 10;
const SHORTLIST_LIMIT: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ForecastScope {
    TokocryptoSpot,
    StockbitIdx,
    StockbitIdxLoser,
}

impl ForecastScope {
    pub(crate) fn from_id(scope_id: &str) -> Option<Self> {
        match scope_id {
            "tokocrypto_spot" => Some(Self::TokocryptoSpot),
            "stockbit_idx" => Some(Self::StockbitIdx),
            "stockbit_idx_loser" => Some(Self::StockbitIdxLoser),
            _ => None,
        }
    }

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::TokocryptoSpot => "tokocrypto_spot",
            Self::StockbitIdx => "stockbit_idx",
            Self::StockbitIdxLoser => "stockbit_idx_loser",
        }
    }

    pub(super) fn protocol(self) -> &'static str {
        match self {
            Self::TokocryptoSpot => TOKOCRYPTO_FORECAST_PROTOCOL,
            Self::StockbitIdx => STOCKBIT_FORECAST_PROTOCOL,
            Self::StockbitIdxLoser => STOCKBIT_LOSER_FORECAST_PROTOCOL,
        }
    }

    pub(super) fn scan_interval_seconds(self) -> i64 {
        let timeframe = match self {
            Self::TokocryptoSpot => TOKOCRYPTO_FORECAST_TIMEFRAME,
            Self::StockbitIdx | Self::StockbitIdxLoser => STOCKBIT_TIMEFRAME,
        };
        timeframe_duration_ns(timeframe).expect("supported forecast interval") / NANOS_PER_SECOND
    }

    pub(super) fn is_stockbit(self) -> bool {
        matches!(self, Self::StockbitIdx | Self::StockbitIdxLoser)
    }

    fn is_loser(self) -> bool {
        self == Self::StockbitIdxLoser
    }

    fn direction(self) -> &'static str {
        if self.is_loser() {
            "down"
        } else {
            "up"
        }
    }

    fn exchange_id(self) -> &'static str {
        match self {
            Self::TokocryptoSpot => "tokocrypto",
            Self::StockbitIdx | Self::StockbitIdxLoser => "stockbit",
        }
    }

    fn product_id(self) -> &'static str {
        match self {
            Self::TokocryptoSpot => "tokocrypto_spot",
            Self::StockbitIdx | Self::StockbitIdxLoser => "stockbit_regular",
        }
    }

    fn category_id(self) -> &'static str {
        match self {
            Self::TokocryptoSpot => "crypto_spot",
            Self::StockbitIdx | Self::StockbitIdxLoser => "idx_stock",
        }
    }

    fn source(self) -> &'static str {
        match self {
            Self::TokocryptoSpot => SOURCE,
            Self::StockbitIdx | Self::StockbitIdxLoser => STOCKBIT_SOURCE,
        }
    }

    fn history_interval(self) -> &'static str {
        match self {
            Self::TokocryptoSpot => TOKOCRYPTO_FORECAST_TIMEFRAME,
            Self::StockbitIdx | Self::StockbitIdxLoser => STOCKBIT_TIMEFRAME,
        }
    }

    fn price_basis(self) -> &'static str {
        match self {
            Self::TokocryptoSpot => "venue_native",
            Self::StockbitIdx | Self::StockbitIdxLoser => "yahoo_unadjusted",
        }
    }

    fn provider(self) -> &'static str {
        match self {
            Self::TokocryptoSpot => "tokocrypto",
            Self::StockbitIdx | Self::StockbitIdxLoser => "yfinance",
        }
    }

    fn timezone(self) -> &'static str {
        match self {
            Self::TokocryptoSpot => "UTC",
            Self::StockbitIdx | Self::StockbitIdxLoser => "Asia/Jakarta",
        }
    }

    fn model(self) -> &'static str {
        match self {
            Self::TokocryptoSpot => "Naive 24h momentum screen with a target projection floor",
            Self::StockbitIdx => "Naive next-session momentum screen with a target projection floor",
            Self::StockbitIdxLoser => "Naive next-session downside momentum screen with a target threshold",
        }
    }

    fn target_move_pct(self) -> Option<f64> {
        Some(if self.is_loser() {
            -FORECAST_TARGET_MOVE_PCT
        } else {
            FORECAST_TARGET_MOVE_PCT
        })
    }

    fn target(self) -> &'static str {
        match self {
            Self::TokocryptoSpot => "Next 24h close-to-close return (%)",
            Self::StockbitIdx | Self::StockbitIdxLoser => {
                "Next available IDX session close-to-close return (%)"
            }
        }
    }

    pub(super) fn forecast_direction(self) -> &'static str {
        self.direction()
    }

    fn description(self) -> String {
        match self {
            Self::TokocryptoSpot => format!(
                "After each completed native 15m candle, projects the previous 24h close-to-close return into the next 24h and lists only projections of at least +{FORECAST_TARGET_MOVE_PCT:.0}%. This is an unvalidated momentum screen, not a probability that price will reach the target."
            ),
            Self::StockbitIdx => format!(
                "Projects the latest completed session close-to-close return into the next available IDX session and lists only projections of at least +{FORECAST_TARGET_MOVE_PCT:.0}%. This is an unvalidated momentum screen, not a probability that price will reach the target. History is the Yahoo Finance unadjusted research proxy, not Stockbit broker prices."
            ),
            Self::StockbitIdxLoser => format!(
                "Projects the latest completed session close-to-close return into the next available IDX session and lists only projections of at most -{FORECAST_TARGET_MOVE_PCT:.0}%. This is an unvalidated downside momentum screen, not a probability that price will reach the target. History is the Yahoo Finance unadjusted research proxy, not Stockbit broker prices."
            ),
        }
    }
}

#[derive(serde::Serialize)]
struct Candidate {
    instrument_id: String,
    symbol: String,
    venue_symbol: String,
    quote_currency: String,
    forecast_return_pct: f64,
    source_family: &'static str,
    data_provider: &'static str,
    price_basis: &'static str,
    reference_bar_time: i64,
    reference_close: f64,
    trade_plan: Option<ResearchTradePlan>,
}

#[derive(serde::Serialize)]
struct ResearchTradePlan {
    status: &'static str,
    side: &'static str,
    entry_price: f64,
    stop_loss_price: f64,
    take_profit_price: f64,
    risk_reward_ratio: f64,
    atr: f64,
    atr_period: usize,
    horizon: &'static str,
    execution_status: &'static str,
}

#[derive(Default)]
struct Coverage {
    forecasted: usize,
    missing_or_stale: usize,
    invalid_history: usize,
    read_errors: usize,
}

struct ForecastValue {
    return_pct: f64,
    reference_bar_time: i64,
    reference_close: f64,
    trade_plan: Option<ResearchTradePlan>,
}

enum InstrumentForecast {
    Forecasted(ForecastValue),
    MissingOrStale,
    InvalidHistory,
}

fn minimum_forecast_count(eligible: usize) -> usize {
    MIN_COVERAGE_PAIRS.max((eligible * MIN_COVERAGE_PCT).div_ceil(100))
}

pub(super) fn forecast_universe(
    connection: &Connection,
    scope: ForecastScope,
) -> Result<Vec<Value>, rusqlite::Error> {
    match scope {
        ForecastScope::TokocryptoSpot => store::verified_gainer_universe(connection, UNIVERSE_LIMIT),
        ForecastScope::StockbitIdx | ForecastScope::StockbitIdxLoser => {
            store::verified_stockbit_gainer_universe(connection, UNIVERSE_LIMIT)
        }
    }
}

pub(super) fn gainer_forecast_for_scope_at(
    directory: &str,
    scope: ForecastScope,
    cutoff: i64,
    instruments: &[Value],
) -> Result<Value, rusqlite::Error> {
    let mut coverage = Coverage::default();
    let mut candidates = Vec::new();
    for instrument in instruments {
        match forecast_instrument(directory, scope, instrument, cutoff) {
            Ok(InstrumentForecast::Forecasted(value)) => {
                coverage.forecasted += 1;
                candidates.push(candidate(scope, instrument, value));
            }
            Ok(InstrumentForecast::MissingOrStale) => coverage.missing_or_stale += 1,
            Ok(InstrumentForecast::InvalidHistory) => coverage.invalid_history += 1,
            Err(_) => coverage.read_errors += 1,
        }
    }
    Ok(forecast_payload(scope, cutoff, instruments.len(), coverage, candidates))
}

pub(super) fn scheduled_payload(scope: ForecastScope) -> Value {
    json!({
        "scope_id": scope.id(),
        "exchange_id": scope.exchange_id(),
        "product_id": scope.product_id(),
        "asset_category_id": scope.category_id(),
        "protocol_id": scope.protocol(),
        "status": "SCHEDULED",
        "forecast_direction": scope.forecast_direction(),
        "target_kind": if scope == ForecastScope::TokocryptoSpot { "calendar_24h" } else { "next_idx_session" },
        "forecast_target": scope.target(),
        "forecast_horizon_seconds": if scope == ForecastScope::TokocryptoSpot { Some(FORECAST_HORIZON_NS / NANOS_PER_SECOND) } else { None },
        "source_family": scope.source(),
        "data_provider": scope.provider(),
        "price_basis": scope.price_basis(),
        "model": scope.model(),
        "model_description": scope.description(),
        "validation_status": "UNVALIDATED_RESEARCH",
        "target_move_pct": scope.target_move_pct(),
        "candidates": [],
        "provisional_candidate": null,
        "other_provisional_candidates": [],
    })
}

pub(super) fn store_forecast_run(
    connection: &Connection,
    scope: ForecastScope,
    cutoff_seconds: i64,
    payload: &Value,
    computed_at: i64,
) -> Result<(), rusqlite::Error> {
    let encoded = serde_json::to_string(payload)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
    let status = payload.get("status").and_then(Value::as_str).unwrap_or("ERROR");
    connection.execute(
        "INSERT INTO app.gainer_forecast_runs
            (scope_id,protocol_id,forecast_cutoff,computed_at,status,result_json)
         VALUES(?1,?2,?3,?4,?5,?6)
         ON CONFLICT(scope_id,protocol_id,forecast_cutoff) DO UPDATE SET
            computed_at=excluded.computed_at,status=excluded.status,result_json=excluded.result_json
         WHERE gainer_forecast_runs.status='INSUFFICIENT_COVERAGE'
            OR excluded.status<>'INSUFFICIENT_COVERAGE'",
        params![scope.id(), scope.protocol(), cutoff_seconds, computed_at, status, encoded],
    )?;
    let is_provisional = status == "INSUFFICIENT_COVERAGE";
    if status == "NO_TARGET_CANDIDATES" {
        connection.execute(
            "DELETE FROM app.gainer_forecast_predictions
             WHERE scope_id=?1 AND protocol_id=?2 AND forecast_cutoff=?3
               AND settled_at IS NULL",
            params![scope.id(), scope.protocol(), cutoff_seconds],
        )?;
        return Ok(());
    }
    let candidates = if status == "READY" {
        payload
            .get("candidates")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    } else if is_provisional {
        payload
            .get("provisional_candidate")
            .and_then(Value::as_object)
            .cloned()
            .map(Value::Object)
            .into_iter()
            .collect()
    } else {
        return Ok(());
    };
    if candidates.is_empty() {
        if is_provisional {
            connection.execute(
                "DELETE FROM app.gainer_forecast_predictions
                 WHERE scope_id=?1 AND protocol_id=?2 AND forecast_cutoff=?3
                   AND settled_at IS NULL",
                params![scope.id(), scope.protocol(), cutoff_seconds],
            )?;
        }
        return Ok(());
    }
    // A forecast window has one selected top pick. Replace its pending row as
    // coverage improves so settlement evaluates the final published ranking.
    connection.execute(
        "DELETE FROM app.gainer_forecast_predictions
         WHERE scope_id=?1 AND protocol_id=?2 AND forecast_cutoff=?3
           AND rank=1 AND settled_at IS NULL",
        params![scope.id(), scope.protocol(), cutoff_seconds],
    )?;
    for (index, candidate) in candidates.iter().enumerate() {
        let instrument_id = text(candidate, "instrument_id");
        let reference_bar_time = candidate
            .get("reference_bar_time")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let reference_close = candidate
            .get("reference_close")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let predicted_return_pct = candidate
            .get("forecast_return_pct")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let rank = if is_provisional {
            1
        } else {
            i64::try_from(index + 1).unwrap_or(i64::MAX)
        };
        if instrument_id.is_empty()
            || reference_bar_time <= 0
            || !reference_close.is_finite()
            || reference_close <= 0.0
            || !predicted_return_pct.is_finite()
        {
            continue;
        }
        let target_bar_time = (scope == ForecastScope::TokocryptoSpot).then(|| {
            cutoff_seconds + FORECAST_HORIZON_NS / NANOS_PER_SECOND
                - timeframe_duration_ns(TOKOCRYPTO_FORECAST_TIMEFRAME).unwrap_or(NANOS_PER_SECOND)
                    / NANOS_PER_SECOND
        });
        connection.execute(
            "INSERT OR IGNORE INTO app.gainer_forecast_predictions
                (scope_id,protocol_id,forecast_cutoff,instrument_id,rank,source,
                 reference_bar_time,reference_close,predicted_return_pct,target_bar_time,created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                scope.id(), scope.protocol(), cutoff_seconds, instrument_id,
                rank, scope.source(),
                reference_bar_time, reference_close, predicted_return_pct,
                target_bar_time, computed_at,
            ],
        )?;
    }
    Ok(())
}

fn candidate(scope: ForecastScope, instrument: &Value, value: ForecastValue) -> Candidate {
    Candidate {
        instrument_id: text(instrument, "instrument_id").to_owned(),
        symbol: text(instrument, "symbol").to_owned(),
        venue_symbol: text(instrument, "venue_symbol").to_owned(),
        quote_currency: text(instrument, "quote_currency").to_owned(),
        forecast_return_pct: value.return_pct,
        source_family: scope.source(),
        data_provider: scope.provider(),
        price_basis: scope.price_basis(),
        reference_bar_time: value.reference_bar_time / NANOS_PER_SECOND,
        reference_close: value.reference_close,
        trade_plan: value.trade_plan,
    }
}

fn forecast_payload(
    scope: ForecastScope,
    cutoff: i64,
    eligible: usize,
    coverage: Coverage,
    mut candidates: Vec<Candidate>,
) -> Value {
    candidates.retain(|candidate| candidate.forecast_return_pct.is_finite());
    candidates.sort_by(|a, b| {
        let returns = if scope.is_loser() {
            a.forecast_return_pct.total_cmp(&b.forecast_return_pct)
        } else {
            b.forecast_return_pct.total_cmp(&a.forecast_return_pct)
        };
        returns
            .then_with(|| a.symbol.cmp(&b.symbol))
            .then_with(|| a.instrument_id.cmp(&b.instrument_id))
    });
    if let Some(target_move_pct) = scope.target_move_pct() {
        candidates.retain(|candidate| {
            if scope.is_loser() {
                candidate.forecast_return_pct <= target_move_pct
            } else {
                candidate.forecast_return_pct >= target_move_pct
            }
        });
    }
    let minimum_forecasted = minimum_forecast_count(eligible);
    let (status, candidates, provisional_candidate, other_provisional_candidates) =
        if coverage.forecasted < minimum_forecasted {
            let mut ranked_covered = candidates.into_iter();
            let provisional_candidate = ranked_covered.next();
            let other_provisional_candidates =
                ranked_covered.take(SHORTLIST_LIMIT.saturating_sub(1)).collect::<Vec<_>>();
            (
                "INSUFFICIENT_COVERAGE",
                Vec::new(),
                provisional_candidate,
                other_provisional_candidates,
            )
        } else if candidates.is_empty() && scope.target_move_pct().is_some() {
            ("NO_TARGET_CANDIDATES", Vec::new(), None, Vec::new())
        } else {
            candidates.truncate(SHORTLIST_LIMIT);
            ("READY", candidates, None, Vec::new())
        };
    let horizon_seconds = match scope {
        ForecastScope::TokocryptoSpot => Some(FORECAST_HORIZON_NS / NANOS_PER_SECOND),
        ForecastScope::StockbitIdx | ForecastScope::StockbitIdxLoser => None,
    };
    let forecast_until = (scope == ForecastScope::TokocryptoSpot)
        .then_some((cutoff + FORECAST_HORIZON_NS) / NANOS_PER_SECOND);
    json!({
        "scope_id": scope.id(),
        "exchange_id": scope.exchange_id(),
        "product_id": scope.product_id(),
        "asset_category_id": scope.category_id(),
        "protocol_id": scope.protocol(),
        "status": status,
        "forecast_direction": scope.forecast_direction(),
        "as_of": cutoff / NANOS_PER_SECOND,
        "forecast_until": forecast_until,
        "target_kind": if scope == ForecastScope::TokocryptoSpot { "calendar_24h" } else { "next_idx_session" },
        "eligible_count": eligible,
        "forecasted_count": coverage.forecasted,
        "minimum_forecasted_count": minimum_forecasted,
        "missing_or_stale_count": coverage.missing_or_stale,
        "invalid_history_count": coverage.invalid_history,
        "read_error_count": coverage.read_errors,
        "model": scope.model(),
        "forecast_target": scope.target(),
        "forecast_horizon_seconds": horizon_seconds,
        "source_family": scope.source(),
        "data_provider": scope.provider(),
        "price_basis": scope.price_basis(),
        "model_description": scope.description(),
        "validation_status": "UNVALIDATED_RESEARCH",
        "target_move_pct": scope.target_move_pct(),
        "candidates": candidates,
        "provisional_candidate": provisional_candidate,
        "other_provisional_candidates": other_provisional_candidates,
    })
}

fn forecast_instrument(
    directory: &str,
    scope: ForecastScope,
    instrument: &Value,
    cutoff: i64,
) -> Result<InstrumentForecast, rusqlite::Error> {
    let symbol = text(instrument, "storage_symbol");
    let Some(connection) = open_market_history_for_symbol(directory, symbol, false)? else {
        return Ok(InstrumentForecast::MissingOrStale);
    };
    let market = connection.unchecked_transaction()?;
    let matches_instrument = forecast_source_metadata_matches(
        &market,
        scope,
        symbol,
        text(instrument, "instrument_id"),
    )?;
    if !matches_instrument {
        return Ok(InstrumentForecast::MissingOrStale);
    }
    let result = match scope {
        ForecastScope::TokocryptoSpot => forecast_tokocrypto_history(&market, symbol, cutoff),
        ForecastScope::StockbitIdx | ForecastScope::StockbitIdxLoser => {
            forecast_stockbit_history(&market, symbol, cutoff)
        }
    };
    market.commit()?;
    drop(connection);
    result
}

fn forecast_source_metadata_matches(
    market: &Connection,
    scope: ForecastScope,
    symbol: &str,
    instrument_id: &str,
) -> Result<bool, rusqlite::Error> {
    let metadata_interval = if scope.is_stockbit() {
        preferred_storage_timeframe_from_source(
            market,
            symbol,
            STOCKBIT_TIMEFRAME,
            STOCKBIT_SOURCE,
        )?
    } else {
        scope.history_interval().to_owned()
    };
    market.query_row(
        "SELECT EXISTS(SELECT 1 FROM series
         WHERE symbol=?1 AND interval=?2 AND source=?3 AND exchange_id=?4
           AND product_id=?5 AND instrument_id=?6 AND data_provider=?7
           AND price_basis=?8 AND timezone=?9)",
        params![
            symbol,
            metadata_interval,
            scope.source(),
            scope.exchange_id(),
            scope.product_id(),
            instrument_id,
            scope.provider(),
            scope.price_basis(),
            scope.timezone(),
        ],
        |row| row.get(0),
    )
}

fn forecast_tokocrypto_history(
    market: &Connection,
    symbol: &str,
    cutoff: i64,
) -> Result<InstrumentForecast, rusqlite::Error> {
    let bar_ns = timeframe_duration_ns(TOKOCRYPTO_FORECAST_TIMEFRAME)
        .expect("Tokocrypto forecast interval");
    let horizon_bars = usize::try_from(FORECAST_HORIZON_NS / bar_ns)
        .expect("forecast horizon fits in memory");
    let required_bars = horizon_bars + 1;
    let required_history_ns = FORECAST_HORIZON_NS + bar_ns;
    let native = load_candles_from_source_between(
        market,
        symbol,
        TOKOCRYPTO_FORECAST_TIMEFRAME,
        required_bars as i64,
        SOURCE,
        cutoff - required_history_ns,
        cutoff,
    )?;
    if native.last().is_none_or(|bar| bar.time != cutoff - bar_ns) {
        return Ok(InstrumentForecast::MissingOrStale);
    }
    let bars = complete_tokocrypto_suffix(&native, cutoff, bar_ns, required_bars);
    if bars.len() <= horizon_bars {
        return Ok(InstrumentForecast::MissingOrStale);
    }
    if bars.iter().any(|bar| !valid_ohlcv(bar)) {
        return Ok(InstrumentForecast::InvalidHistory);
    }
    let end = bars.len() - 1;
    let reference = bars[end];
    let return_pct = forecast_return_pct(&bars, horizon_bars);
    Ok(return_pct.map_or(
        InstrumentForecast::InvalidHistory,
        |return_pct| {
            let atr = true_range_atr(
                &native
                    .iter()
                    .rev()
                    .take(horizon_bars)
                    .map(|bar| (bar.high, bar.low, bar.close))
                    .collect::<Vec<_>>(),
            );
            InstrumentForecast::Forecasted(ForecastValue {
                return_pct,
                reference_bar_time: reference.time,
                reference_close: reference.close,
                trade_plan: atr.and_then(|atr| {
                    make_research_plan(reference.close, return_pct, atr, horizon_bars, "24h")
                }),
            })
        },
    ))
}

fn forecast_stockbit_history(
    market: &Connection,
    symbol: &str,
    cutoff: i64,
) -> Result<InstrumentForecast, rusqlite::Error> {
    let bars = load_series_candles_from_source_between_with_cap(
        market,
        symbol,
        STOCKBIT_TIMEFRAME,
        20,
        STOCKBIT_SOURCE,
        MAX_AGGREGATION_SOURCE_CANDLES,
        cutoff - STOCKBIT_HISTORY_NS,
        cutoff,
    )?;
    if bars.len() < 2 {
        return Ok(InstrumentForecast::MissingOrStale);
    }
    let Some(latest) = bars.last() else {
        return Ok(InstrumentForecast::MissingOrStale);
    };
    if cutoff.saturating_sub(latest.time) > STOCKBIT_MAX_BAR_AGE_NS {
        return Ok(InstrumentForecast::MissingOrStale);
    }
    if bars.iter().any(|bar| !valid_candle(bar)) {
        return Ok(InstrumentForecast::InvalidHistory);
    }
    let previous = &bars[bars.len() - 2];
    let return_pct = (latest.close / previous.close - 1.0) * 100.0;
    if !return_pct.is_finite() {
        return Ok(InstrumentForecast::InvalidHistory);
    }
    let atr = true_range_atr(
        &bars
            .iter()
            .rev()
            .take(14)
            .map(|bar| (bar.high, bar.low, bar.close))
            .collect::<Vec<_>>(),
    );
    Ok(InstrumentForecast::Forecasted(ForecastValue {
        return_pct,
        reference_bar_time: latest.time,
        reference_close: latest.close,
        trade_plan: atr.and_then(|atr| {
            make_research_plan(latest.close, return_pct, atr, 14, "next IDX session")
        }),
    }))
}

fn true_range_atr(bars: &[(f64, f64, f64)]) -> Option<f64> {
    if bars.len() < 2 {
        return None;
    }
    let mut chronological = bars.to_vec();
    chronological.reverse();
    let mut ranges = Vec::with_capacity(bars.len());
    for (index, (high, low, close)) in chronological.iter().copied().enumerate() {
        if ![high, low, close].into_iter().all(f64::is_finite)
            || high < low
            || low <= 0.0
            || close <= 0.0
        {
            return None;
        }
        let previous = index.checked_sub(1).map(|i| chronological[i].2);
        let range = previous.map_or(high - low, |prior_close| {
            (high - low)
                .max((high - prior_close).abs())
                .max((low - prior_close).abs())
        });
        if !range.is_finite() || range <= 0.0 {
            return None;
        }
        ranges.push(range);
    }
    let value = ranges.iter().sum::<f64>() / ranges.len() as f64;
    (value.is_finite() && value > 0.0).then_some(value)
}

fn make_research_plan(
    entry: f64,
    projected_pct: f64,
    atr: f64,
    period: usize,
    horizon: &'static str,
) -> Option<ResearchTradePlan> {
    if !entry.is_finite()
        || entry <= atr
        || !projected_pct.is_finite()
        || projected_pct <= 0.0
        || !atr.is_finite()
        || atr <= 0.0
    {
        return None;
    }
    Some(ResearchTradePlan {
        status: "RESEARCH_ONLY",
        side: "LONG",
        entry_price: entry,
        stop_loss_price: entry - atr,
        take_profit_price: entry + 2.0 * atr,
        risk_reward_ratio: 2.0,
        atr,
        atr_period: period,
        horizon,
        execution_status: "NOT_EXECUTION_VALIDATED",
    })
}

fn valid_ohlcv(bar: &StrategyBar) -> bool {
    [bar.open, bar.high, bar.low, bar.close, bar.volume]
        .into_iter()
        .all(f64::is_finite)
        && [bar.open, bar.high, bar.low, bar.close]
            .into_iter()
            .all(|price| price > 0.0)
        && bar.high >= bar.open.max(bar.close)
        && bar.low <= bar.open.min(bar.close)
        && bar.volume >= 0.0
}

fn valid_candle(bar: &Candle) -> bool {
    [bar.open, bar.high, bar.low, bar.close, bar.volume]
        .into_iter()
        .all(f64::is_finite)
        && [bar.open, bar.high, bar.low, bar.close]
            .into_iter()
            .all(|price| price > 0.0)
        && bar.high >= bar.open.max(bar.close)
        && bar.low <= bar.open.min(bar.close)
        && bar.volume >= 0.0
}

fn forecast_return_pct(bars: &[StrategyBar], horizon_bars: usize) -> Option<f64> {
    let end = bars.len().checked_sub(1)?;
    let start = end.checked_sub(horizon_bars)?;
    let previous_close = bars.get(start)?.close;
    let latest_close = bars.get(end)?.close;
    if !previous_close.is_finite()
        || previous_close <= 0.0
        || !latest_close.is_finite()
        || latest_close <= 0.0
    {
        return None;
    }
    let return_pct = (latest_close / previous_close - 1.0) * 100.0;
    return_pct.is_finite().then_some(return_pct)
}

fn complete_tokocrypto_suffix(
    native: &[Candle],
    cutoff: i64,
    bar_ns: i64,
    required_bars: usize,
) -> Vec<StrategyBar> {
    if native.len() < required_bars {
        return Vec::new();
    }
    let suffix = &native[native.len() - required_bars..];
    let start = cutoff.saturating_sub(required_bars as i64 * bar_ns);
    if suffix.iter().enumerate().any(|(index, bar)| {
        bar.time != start.saturating_add(index as i64 * bar_ns) || !valid_candle(bar)
    }) {
        return Vec::new();
    }
    suffix
        .iter()
        .map(|bar| StrategyBar {
            time: bar.time,
            open: bar.open,
            high: bar.high,
            low: bar.low,
            close: bar.close,
            volume: bar.volume,
        })
        .collect()
}

#[cfg(test)]
#[path = "gainer_forecast_tests.rs"]
mod gainer_tests;
