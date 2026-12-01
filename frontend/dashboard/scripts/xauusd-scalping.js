const gaugeRefreshIntervalMs = 60_000;
const gaugeRequestTimeoutMs = 20_000;
const gaugeTimeFormat = new Intl.DateTimeFormat('en-GB', {
    timeZone: 'Asia/Jakarta',
    dateStyle: 'medium',
    timeStyle: 'medium',
});

const gaugeUrl = '/api/compute/xauusd-gauge?symbol=XAUUSD&exchange=pluang&product_id=pluang_commodities&storage_symbol=XAUUSD-USD&asset_class=commodity_derivative&timeframe=15m&limit=500';
const gaugeBias = document.getElementById('direction-gauge-bias');
const gaugeScore = document.getElementById('direction-gauge-score');
const gaugeStatus = document.getElementById('direction-gauge-status');
const gaugeDataState = document.getElementById('direction-gauge-data-state');
const gaugeSource = document.getElementById('direction-gauge-source');
const gaugeLastBar = document.getElementById('direction-gauge-last-bar');
const gaugeAge = document.getElementById('direction-gauge-age');
const gaugeLastCheck = document.getElementById('direction-gauge-last-check');
const gaugeComponents = document.getElementById('direction-gauge-components');
const gaugeNeedle = document.getElementById('gauge-needle');
const gaugeRefreshButton = document.getElementById('refresh-direction-gauge');

let gaugeLastCheckedAt = 0;
let gaugeRequestPending = false;

function formatWibTimestamp(date) {
    if (!(date instanceof Date) || Number.isNaN(date.getTime())) return 'Unavailable';
    return `${gaugeTimeFormat.format(date)} WIB`;
}

function nanosecondsToDate(value) {
    const nanoseconds = Number(value);
    if (!Number.isFinite(nanoseconds) || nanoseconds <= 0) return null;
    const date = new Date(nanoseconds / 1_000_000);
    return Number.isNaN(date.getTime()) ? null : date;
}

function formatSigned(value) {
    if (value === null || value === undefined || value === '') return '—';
    const number = Number(value);
    if (!Number.isFinite(number)) return '—';
    const rounded = number.toFixed(1);
    return number > 0 ? `+${rounded}` : rounded;
}

function formatAge(seconds) {
    if (seconds === null || seconds === undefined || seconds === '') return 'Unavailable';
    const age = Number(seconds);
    if (!Number.isFinite(age) || age < 0) return 'Unavailable';
    if (age < 60) return `${Math.floor(age)} sec`;
    if (age < 3600) return `${Math.floor(age / 60)} min`;
    if (age < 86_400) return `${Math.floor(age / 3600)} hr ${Math.floor((age % 3600) / 60)} min`;
    return `${Math.floor(age / 86_400)} days ${Math.floor((age % 86_400) / 3600)} hr`;
}

function setGaugeState(state, message) {
    gaugeDataState.dataset.state = state;
    gaugeDataState.textContent = state.toUpperCase().replaceAll('_', ' ');
    gaugeStatus.dataset.state = state;
    gaugeStatus.textContent = message;
}

function clearScore() {
    gaugeBias.textContent = '--';
    gaugeBias.dataset.direction = 'neutral';
    gaugeScore.textContent = 'Score unavailable';
    gaugeNeedle.setAttribute('transform', 'rotate(0 120 120)');
    gaugeComponents.replaceChildren();
}

function renderComponents(components) {
    gaugeComponents.replaceChildren();
    if (!Array.isArray(components)) return;

    for (const component of components) {
        const item = document.createElement('li');
        const name = document.createElement('span');
        const contribution = document.createElement('strong');
        const state = document.createElement('small');
        name.textContent = component.indicator || 'Indicator';
        contribution.textContent = `${formatSigned(component.weighted_points)} pts`;
        state.textContent = String(component.state || 'Unavailable').replaceAll('_', ' ');
        item.append(name, contribution, state);
        gaugeComponents.append(item);
    }
}

function renderGauge(payload) {
    gaugeSource.textContent = `${payload.reference_symbol || 'GC=F'} · ${payload.reference_provider || 'Yahoo Finance'} research proxy`;

    const series = payload.series || {};
    const hasCompletedBarTime = Object.prototype.hasOwnProperty.call(payload, 'latest_completed_bar_time');
    const hasCompletedBarAge = Object.prototype.hasOwnProperty.call(payload, 'latest_completed_bar_age_seconds');
    const candleDate = nanosecondsToDate(hasCompletedBarTime ? payload.latest_completed_bar_time : series.last_ts);
    gaugeLastBar.textContent = formatWibTimestamp(candleDate);
    if (candleDate) gaugeLastBar.dateTime = candleDate.toISOString();
    else gaugeLastBar.removeAttribute('datetime');
    gaugeAge.textContent = formatAge(hasCompletedBarAge
        ? payload.latest_completed_bar_age_seconds
        : series.age_seconds ?? series.market_data_age_seconds);
    const sourceIsStale = payload.data_status !== undefined
        ? payload.data_status === 'stale'
        : series.is_stale === true;
    const sourceSyncFailed = payload.data_status !== undefined
        ? payload.data_status === 'sync_error'
        : Boolean(series.last_error);

    const checkedAt = nanosecondsToDate(payload.checked_at) || new Date();
    gaugeLastCheck.textContent = formatWibTimestamp(checkedAt);
    gaugeLastCheck.dateTime = checkedAt.toISOString();

    if (payload.status !== 'ok' || !payload.score) {
        clearScore();
        const sourceNote = sourceIsStale
            ? ' The latest completed score data is stale.'
            : sourceSyncFailed
                ? ' The latest source refresh attempt failed.'
                : '';
        if (payload.status === 'insufficient_data') {
            const state = sourceIsStale ? 'stale' : sourceSyncFailed ? 'sync_error' : 'insufficient';
            setGaugeState(state, `${payload.warning || 'Waiting for at least 50 completed 15-minute candles.'}${sourceNote}`);
        } else {
            const state = sourceIsStale ? 'stale' : sourceSyncFailed ? 'sync_error' : 'unavailable';
            setGaugeState(state, `${payload.warning || 'The 15-minute research candles are unavailable.'}${sourceNote}`);
        }
        return;
    }

    const score = Number(payload.score.value);
    if (!Number.isFinite(score)) {
        clearScore();
        setGaugeState('unavailable', 'The combined score returned an invalid value. Retry after the next data refresh.');
        return;
    }
    const direction = String(payload.score.direction || 'NEUTRAL').toUpperCase();
    const normalizedDirection = direction === 'LONG' || direction === 'SHORT' ? direction : 'NEUTRAL';
    const directionLabel = normalizedDirection === 'NEUTRAL' ? 'NEUTRAL' : `${normalizedDirection} BIAS`;
    gaugeBias.textContent = directionLabel;
    gaugeBias.dataset.direction = normalizedDirection.toLowerCase();
    gaugeScore.textContent = `${formatSigned(score)} / 60`;
    const rotation = Math.max(-90, Math.min(90, score / 60 * 90));
    gaugeNeedle.setAttribute('transform', `rotate(${rotation} 120 120)`);
    renderComponents(payload.score.components);

    if (sourceIsStale) {
        setGaugeState('stale', 'Calculated from the latest completed candle; that data is stale.');
    } else if (sourceSyncFailed) {
        setGaugeState('sync_error', 'Score calculated from the stored candle, but the latest source refresh attempt failed.');
    } else {
        setGaugeState('current', 'Score calculated from the latest completed 15-minute candle.');
    }
}

async function refreshGauge() {
    if (gaugeRequestPending) return;
    gaugeRequestPending = true;
    gaugeRefreshButton.disabled = true;
    gaugeLastCheckedAt = Date.now();
    gaugeLastCheck.textContent = formatWibTimestamp(new Date(gaugeLastCheckedAt));

    const controller = new AbortController();
    const timeout = window.setTimeout(() => controller.abort(), gaugeRequestTimeoutMs);
    try {
        const response = await fetch(gaugeUrl, {
            cache: 'no-store',
            signal: controller.signal,
        });
        const payload = await response.json();
        if (!response.ok) {
            throw new Error(payload.message || payload.error || `Market history request failed (${response.status}).`);
        }
        renderGauge(payload);
    } catch (error) {
        const reason = error.name === 'AbortError' ? 'The market history request timed out.' : error.message;
        const previousScoreNotice = gaugeBias.textContent === '--' ? '' : ' The previously calculated score remains displayed.';
        setGaugeState('error', `Could not refresh the gauge.${previousScoreNotice} ${reason} Retry when the history service is available.`);
    } finally {
        window.clearTimeout(timeout);
        gaugeRequestPending = false;
        gaugeRefreshButton.disabled = false;
    }
}

function initializeGauge() {
    if (!gaugeBias || !gaugeScore || !gaugeStatus || !gaugeRefreshButton) return;

    refreshGauge();
    window.setInterval(() => {
        if (!document.hidden && Date.now() - gaugeLastCheckedAt >= gaugeRefreshIntervalMs) {
            refreshGauge();
        }
    }, gaugeRefreshIntervalMs);
    document.addEventListener('visibilitychange', () => {
        if (!document.hidden && Date.now() - gaugeLastCheckedAt >= gaugeRefreshIntervalMs) {
            refreshGauge();
        }
    });
    gaugeRefreshButton.addEventListener('click', refreshGauge);
}

initializeGauge();
