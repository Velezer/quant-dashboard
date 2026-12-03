const experimentForm = document.getElementById('aurum-experiment-form');
const costInput = document.getElementById('aurum-round-trip-cost');
const runButton = document.getElementById('aurum-run-button');
const statusMessage = document.getElementById('aurum-lab-status');
const resultsContainer = document.getElementById('aurum-lab-results');
const historySyncPollIntervalMs = 10_000;
const maximumHistorySyncPolls = 24;
const researchRequestTimeoutMs = 30_000;

const percentFormat = new Intl.NumberFormat('en-US', { maximumFractionDigits: 2 });
const numberFormat = new Intl.NumberFormat('en-US', { maximumFractionDigits: 1 });
const dateTimeFormat = new Intl.DateTimeFormat('en-GB', {
    timeZone: 'UTC',
    dateStyle: 'medium',
    timeStyle: 'short',
});

function element(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
}

function formatNumber(value, digits = 2) {
    const number = Number(value);
    return Number.isFinite(number)
        ? new Intl.NumberFormat('en-US', { maximumFractionDigits: digits }).format(number)
        : '—';
}

function formatPercent(value) {
    return value === null || value === undefined || !Number.isFinite(Number(value))
        ? '—'
        : `${percentFormat.format(Number(value))}%`;
}

function formatRatio(value) {
    return value === null || value === undefined || !Number.isFinite(Number(value))
        ? '—'
        : formatNumber(value, 2);
}

function formatTimestamp(nanoseconds) {
    const value = Number(nanoseconds);
    if (!Number.isFinite(value) || value <= 0) return 'Unavailable';
    return dateTimeFormat.format(new Date(value / 1_000_000));
}

function formatAge(seconds) {
    const value = Number(seconds);
    if (!Number.isFinite(value) || value < 0) return 'Unavailable';
    if (value < 3600) return `${Math.floor(value / 60)} min`;
    if (value < 86_400) return `${Math.floor(value / 3600)} hr ${Math.floor((value % 3600) / 60)} min`;
    return `${Math.floor(value / 86_400)} days ${Math.floor((value % 86_400) / 3600)} hr`;
}

function setStatus(message, state = '') {
    statusMessage.textContent = message;
    statusMessage.dataset.state = state;
}

function appendSummaryCard(grid, label, value) {
    const card = element('div', 'aurum-result-card');
    card.append(element('dt', '', label), element('dd', '', value));
    grid.append(card);
}

function renderUnavailable(payload) {
    const message = payload.message || payload.error || 'The research sample is unavailable.';
    const panel = element('div', 'aurum-result-message');
    panel.append(element('p', '', message));
    if (payload.recovery_url) {
        const link = element('a', '', 'Open the dashboard market-data controls.');
        link.href = payload.recovery_url;
        panel.append(link);
    }
    if (['no_history', 'insufficient_history', 'sync_timeout'].includes(payload.status)) {
        const button = element('button', 'aurum-recovery-button', payload.status === 'insufficient_history'
            ? 'Load 15-minute history and retry'
            : 'Load history and run experiment');
        button.type = 'button';
        button.addEventListener('click', runHistorySyncAndExperiment);
        panel.append(button);
    }
    resultsContainer.replaceChildren(panel);
    resultsContainer.setAttribute('aria-busy', 'false');
    const status = payload.status === 'insufficient_history'
        ? 'More completed 15-minute history is needed. Load it here and the experiment will run when it arrives.'
        : payload.status === 'sync_timeout'
            ? 'The history sync has not produced usable candles yet. Check market-data status, then retry.'
            : payload.status === 'sync_unavailable'
                ? 'The history sync is unavailable right now. Check market-data status before retrying.'
                : 'No experiment was run because local 15-minute candles are unavailable. Load the GC=F research history here to continue.';
    setStatus(status, 'warning');
}

function metricCell(row, text, className = '') {
    row.append(element('td', className, text));
}

function resultRows(results) {
    const table = element('table', 'aurum-results-table');
    table.append(element('caption', '', 'Baseline performance by chronological split. Returns and trade metrics are percentages; ratio and cost units are labeled in their columns.'));
    const head = document.createElement('thead');
    const headerRow = document.createElement('tr');
    for (const label of [
        'Baseline', 'Split', 'Bars', 'Days', 'Net return', 'CAGR', 'Max drawdown',
        'Trades', 'Win rate', 'Expectancy / trade', 'Average win', 'Average loss',
        'Profit factor', 'Sharpe', 'Sortino', 'Calmar', 'Turnover units', 'Cost paid (bps)',
        'Max loss streak',
    ]) {
        headerRow.append(element('th', '', label));
    }
    head.append(headerRow);
    table.append(head);

    const body = document.createElement('tbody');
    const splitLabels = [
        ['training', 'Training'],
        ['validation', 'Validation'],
        ['test', 'Test split'],
    ];
    for (const strategy of results) {
        for (const [key, label] of splitLabels) {
            const metrics = strategy[key] || {};
            const row = document.createElement('tr');
            metricCell(row, strategy.name || strategy.id || 'Baseline');
            metricCell(row, label);
            metricCell(row, formatNumber(metrics.intervals, 0));
            metricCell(row, formatNumber(metrics.calendar_days, 1));
            const netReturn = Number(metrics.total_return_pct);
            metricCell(row, formatPercent(metrics.total_return_pct), Number.isFinite(netReturn)
                ? netReturn > 0 ? 'metric-positive' : netReturn < 0 ? 'metric-negative' : ''
                : 'metric-unavailable');
            metricCell(row, formatPercent(metrics.cagr_pct));
            metricCell(row, formatPercent(metrics.max_drawdown_pct), 'metric-negative');
            metricCell(row, formatNumber(metrics.closed_trades, 0));
            metricCell(row, formatPercent(metrics.win_rate_pct));
            const expectancy = Number(metrics.expectancy_pct_per_trade);
            metricCell(row, formatPercent(metrics.expectancy_pct_per_trade), Number.isFinite(expectancy)
                ? expectancy > 0 ? 'metric-positive' : expectancy < 0 ? 'metric-negative' : ''
                : 'metric-unavailable');
            metricCell(row, formatPercent(metrics.average_win_pct), 'metric-positive');
            metricCell(row, formatPercent(metrics.average_loss_pct), 'metric-negative');
            metricCell(row, formatRatio(metrics.profit_factor));
            metricCell(row, formatRatio(metrics.sharpe_ratio));
            metricCell(row, formatRatio(metrics.sortino_ratio));
            metricCell(row, formatRatio(metrics.calmar_ratio));
            metricCell(row, formatNumber(metrics.turnover_units, 1));
            metricCell(row, formatNumber(metrics.estimated_cost_paid_bps, 1));
            metricCell(row, formatNumber(metrics.maximum_consecutive_losses, 0));
            body.append(row);
        }
    }
    table.append(body);
    return table;
}

function renderLimitations(limitations) {
    const details = element('details', 'aurum-result-limitations');
    details.append(element('summary', '', 'Research limits and interpretation'));
    const list = document.createElement('ul');
    for (const item of limitations || []) list.append(element('li', '', item));
    details.append(list);
    return details;
}

function renderDataWarning(dataset) {
    if (!dataset.history_is_stale && !dataset.latest_error) return null;
    const message = element('p', 'aurum-result-message', dataset.history_is_stale
        ? 'The stored research series is marked stale. Results still describe the stored sample; sync market history before relying on recent conditions.'
        : 'The latest market-data check reported an issue. Review the source status before relying on recent conditions.');
    message.dataset.state = 'warning';
    if (dataset.latest_error) message.append(element('span', '', ` Provider detail: ${dataset.latest_error}`));
    message.append(document.createTextNode(' '));
    const link = element('a', '', 'Open market-data controls.');
    link.href = '/';
    message.append(link);
    return message;
}

function renderExperiment(payload) {
    const dataset = payload.dataset || {};
    const sample = payload.sample || {};
    const assumptions = payload.assumptions || {};
    const evidence = payload.evidence_gate || {};
    const grid = element('dl', 'aurum-result-summary');
    appendSummaryCard(grid, 'Price source', dataset.source_label || dataset.source || 'Unavailable');
    appendSummaryCard(grid, 'Provider', dataset.data_provider || 'Unavailable');
    appendSummaryCard(grid, 'Registered instrument', `${dataset.exchange_id || '—'} · ${dataset.product_id || '—'} · ${dataset.symbol || 'XAUUSD'}`);
    appendSummaryCard(grid, 'Source basis', dataset.source_is_proxy === true
        ? `Research proxy · ${dataset.reference_symbol || 'GC=F'}${dataset.price_basis ? ` · ${dataset.price_basis}` : ''}`
        : dataset.price_basis || 'See source metadata');
    appendSummaryCard(grid, 'Completed bars', `${formatNumber(dataset.completed_bar_count ?? sample.bar_count, 0)}${dataset.sample_capped ? ' · latest 20,000 cap' : ''}`);
    appendSummaryCard(grid, 'Sample window', `${formatTimestamp(dataset.first_bar_time || sample.first_bar_time)} – ${formatTimestamp(dataset.latest_completed_bar_time || sample.latest_bar_time)}`);
    appendSummaryCard(grid, 'Latest bar age', `${formatAge(dataset.latest_completed_bar_age_seconds)}${dataset.history_is_stale ? ' · source marked stale' : ''}`);
    appendSummaryCard(grid, 'Latest data issue', dataset.latest_error || 'No provider error reported');
    appendSummaryCard(grid, 'Intervals over 30 min', formatNumber(sample.intervals_over_30_minutes, 0));
    appendSummaryCard(grid, 'All-in round-trip cost', `${formatNumber(assumptions.round_trip_cost_bps, 1)} bps${Number(assumptions.round_trip_cost_bps) === 0 ? ' · gross only' : ''}`);
    appendSummaryCard(grid, 'One-way cost', `${formatNumber(assumptions.one_way_cost_bps, 1)} bps per side`);
    appendSummaryCard(grid, 'Chronological splits', `${assumptions.training_share_pct}/${assumptions.validation_share_pct}/${assumptions.test_share_pct}`);
    appendSummaryCard(grid, 'Timezone', dataset.timezone || 'UTC timestamps');

    const gateText = evidence.test_sample_sufficient
        ? `The test split meets the repository's minimum sample duration and trade-count checks, but this experiment is still exploratory and does not promote a strategy.`
        : `The test split is below the repository's minimum evidence sample (${formatNumber(evidence.minimum_test_calendar_days, 0)} calendar days and ${formatNumber(evidence.minimum_test_trades_per_baseline, 0)} trades per active baseline). No strategy is promoted.`;
    const gate = element('p', 'aurum-result-gate', gateText);
    const tableWrap = element('div', 'aurum-results-table-wrap');
    tableWrap.setAttribute('role', 'region');
    tableWrap.setAttribute('aria-label', 'Baseline experiment results by strategy and chronological split');
    tableWrap.tabIndex = 0;
    tableWrap.append(resultRows(payload.results || []));

    const note = element('p', 'aurum-results-table-note', 'Returns and risk ratios are computed from the full split. Open-to-open returns compound on a normalized 1x strategy-equity curve; this is not account sizing or contract-level margin. Null metrics mean there were too few observations or no defined denominator.');
    const assumptionsDetails = element('details', 'aurum-result-limitations');
    assumptionsDetails.append(element('summary', '', 'Execution and calculation assumptions'));
    const assumptionsList = document.createElement('ul');
    for (const key of ['execution', 'exposure', 'cost_method', 'split_method', 'daily_ratios']) {
        if (assumptions[key]) assumptionsList.append(element('li', '', assumptions[key]));
    }
    assumptionsDetails.append(assumptionsList);
    const content = [renderDataWarning(dataset), grid, gate, tableWrap, note, assumptionsDetails, renderLimitations(payload.limitations)]
        .filter(Boolean);
    resultsContainer.replaceChildren(...content);
    resultsContainer.setAttribute('aria-busy', 'false');
    setStatus(`Research run complete: ${formatNumber(sample.bar_count, 0)} completed bars, ${formatNumber(assumptions.round_trip_cost_bps, 1)} bps assumed round-trip cost. Results are exploratory, not a live signal.${dataset.history_is_stale ? ' The source is marked stale.' : ''}`, 'warning');
}

async function postResearch(cost, requestSync = false) {
    const controller = new AbortController();
    const timeout = window.setTimeout(() => controller.abort(), researchRequestTimeoutMs);
    try {
        const response = await fetch('/api/aurum/research', {
            method: 'POST',
            cache: 'no-store',
            headers: { 'Content-Type': 'application/json' },
            signal: controller.signal,
            body: JSON.stringify({ round_trip_cost_bps: cost, request_sync: requestSync }),
        });
        const payload = await response.json();
        if (!response.ok) throw new Error(payload.error || payload.message || `Research request failed (${response.status}).`);
        return payload;
    } finally {
        window.clearTimeout(timeout);
    }
}

function waitForHistorySync() {
    return new Promise(resolve => window.setTimeout(resolve, historySyncPollIntervalMs));
}

function setResearchBusy(isBusy) {
    runButton.disabled = isBusy;
    experimentForm.setAttribute('aria-busy', String(isBusy));
    resultsContainer.setAttribute('aria-busy', String(isBusy));
}

function showResearchError(error) {
    const message = error.name === 'AbortError'
        ? 'The research request took too long. Retry after other backtests finish.'
        : error.message || 'The experiment could not be completed.';
    const panel = element('div', 'aurum-result-message');
    panel.dataset.state = 'error';
    panel.append(element('p', '', message));
    const link = element('a', '', 'Open market-data controls.');
    link.href = '/';
    panel.append(link);
    resultsContainer.replaceChildren(panel);
    setStatus(message, 'error');
}

async function executeResearch(cost, requestHistorySync = false) {
    setResearchBusy(true);
    resultsContainer.replaceChildren();
    setStatus(requestHistorySync
        ? 'Queueing the registered Pluang Commodities 15-minute GC=F research history…'
        : 'Loading stored 15-minute history and running the fixed baselines…', 'loading');
    try {
        let payload = await postResearch(cost, requestHistorySync);
        if (requestHistorySync && payload.status === 'sync_queued') {
            for (let check = 1; check <= maximumHistorySyncPolls; check += 1) {
                setStatus(`History sync queued. Checking for completed 15-minute candles (${check}/${maximumHistorySyncPolls})…`, 'loading');
                await waitForHistorySync();
                payload = await postResearch(cost);
                if (payload.status === 'ok') {
                    renderExperiment(payload);
                    return;
                }
                if (!['no_history', 'insufficient_history'].includes(payload.status)) {
                    renderUnavailable(payload);
                    return;
                }
            }
            renderUnavailable({
                status: 'sync_timeout',
                message: 'No usable 15-minute GC=F research candles appeared within four minutes. The background sync may still be running; check market-data status and retry.',
                recovery_url: '/',
            });
            return;
        }
        if (payload.status !== 'ok') {
            renderUnavailable(payload);
            return;
        }
        renderExperiment(payload);
    } catch (error) {
        showResearchError(error);
    } finally {
        setResearchBusy(false);
        if (resultsContainer.getAttribute('aria-busy') === 'true') {
            resultsContainer.setAttribute('aria-busy', 'false');
        }
    }
}

function requestedCost() {
    const cost = Number(costInput.value);
    if (Number.isFinite(cost) && cost >= 0 && cost <= 250) return cost;
    setStatus('Enter a round-trip cost between 0 and 250 basis points.', 'error');
    return null;
}

async function runExperiment(event) {
    event.preventDefault();
    if (!experimentForm.reportValidity()) return;
    const cost = requestedCost();
    if (cost === null) return;
    await executeResearch(cost);
}

async function runHistorySyncAndExperiment(event) {
    event.preventDefault();
    if (!experimentForm.reportValidity()) return;
    const cost = requestedCost();
    if (cost === null) return;
    await executeResearch(cost, true);
}

if (experimentForm && costInput && runButton && statusMessage && resultsContainer) {
    experimentForm.addEventListener('submit', runExperiment);
}
