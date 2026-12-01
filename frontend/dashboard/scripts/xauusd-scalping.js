const form = document.getElementById('xauusd-risk-form');
const status = document.getElementById('calculator-status');
const results = document.getElementById('calculation-results');
const numericInputs = [...form.querySelectorAll('input[type="number"]')];
let calculationRequested = false;

const minimumBalanceUsd = 0.01;
const minimumRiskPercent = 0.01;
const minimumPriceUsdPerOunce = 0.01;
const minimumContractSizeOuncesPerLot = 0.000001;
const minimumVolumeLots = 0.000001;
const maximumRiskPercent = 100;

const usd = new Intl.NumberFormat('en-US', {
    style: 'currency',
    currency: 'USD',
    maximumFractionDigits: 2,
});

const numberFormat = new Intl.NumberFormat('en-US', {
    maximumFractionDigits: 8,
});

const volumeFormat = new Intl.NumberFormat('en-US', {
    maximumFractionDigits: 6,
});

const ratioFormat = new Intl.NumberFormat('en-US', {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
});

const technicalGaugeRefreshIntervalMs = 60_000;
const technicalGaugeFrameTimeoutMs = 20_000;
const technicalGaugeScriptUrl = 'https://s3.tradingview.com/external-embedding/embed-widget-technical-analysis.js';
const technicalGaugeSymbolUrl = 'https://www.tradingview.com/symbols/XAUUSD/technicals/?exchange=OANDA';
const technicalGaugeTimeFormat = new Intl.DateTimeFormat('en-GB', {
    timeZone: 'Asia/Jakarta',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hourCycle: 'h23',
});

const technicalGaugeRoot = document.getElementById('xauusd-technical-gauge');
const technicalGaugeStatus = document.getElementById('direction-gauge-status');
const technicalGaugeLastRequest = document.getElementById('direction-gauge-last-request');
const technicalGaugeRefreshButton = document.getElementById('refresh-direction-gauge');

let technicalGaugeLastRequestAt = 0;
let technicalGaugeFrameObserver = null;
let technicalGaugeFrameTimeout = null;
let technicalGaugeFrame = null;
let technicalGaugeFrameLoaded = false;
let technicalGaugeHasLoaded = false;

function setTechnicalGaugeStatus(message, state) {
    technicalGaugeStatus.textContent = message;
    technicalGaugeStatus.dataset.state = state;
}

function clearTechnicalGaugeTracking() {
    if (technicalGaugeFrameObserver) technicalGaugeFrameObserver.disconnect();
    if (technicalGaugeFrameTimeout) window.clearTimeout(technicalGaugeFrameTimeout);
    technicalGaugeFrameObserver = null;
    technicalGaugeFrameTimeout = null;
    technicalGaugeFrame = null;
    technicalGaugeFrameLoaded = false;
}

function observeTechnicalGaugeFrame(container, manualRefresh, loadingMessage) {
    const frame = container.querySelector('iframe');
    if (!frame || frame === technicalGaugeFrame) return;

    technicalGaugeFrame = frame;
    frame.addEventListener('load', () => {
        if (!technicalGaugeRoot.contains(container)) return;
        technicalGaugeFrameLoaded = true;
        technicalGaugeRoot.setAttribute('aria-busy', 'false');
        const recovered = technicalGaugeStatus.dataset.state === 'unavailable';
        if (!technicalGaugeHasLoaded || manualRefresh || recovered) {
            setTechnicalGaugeStatus('TradingView gauge frame loaded. Its market-data timestamp is not exposed here.', 'loaded');
        }
        technicalGaugeHasLoaded = true;
        loadingMessage.remove();
    }, { once: true });
}

function mountTechnicalGauge(manualRefresh = false) {
    if (!technicalGaugeRoot) return;

    clearTechnicalGaugeTracking();
    const requestedAt = new Date();
    technicalGaugeLastRequestAt = requestedAt.getTime();
    technicalGaugeLastRequest.dateTime = requestedAt.toISOString();
    technicalGaugeLastRequest.textContent = `${technicalGaugeTimeFormat.format(requestedAt)} WIB`;
    technicalGaugeRoot.setAttribute('aria-busy', 'true');

    if (!technicalGaugeHasLoaded || manualRefresh || technicalGaugeStatus.dataset.state === 'unavailable') {
        setTechnicalGaugeStatus(manualRefresh ? 'Requesting a fresh TradingView gauge…' : 'Loading TradingView’s one-minute technical rating…', 'loading');
    }

    const container = document.createElement('div');
    container.className = 'tradingview-widget-container';

    const loadingMessage = document.createElement('p');
    loadingMessage.className = 'gauge-loading';
    loadingMessage.textContent = 'Requesting TradingView’s one-minute rating…';

    const widgetSlot = document.createElement('div');
    widgetSlot.className = 'tradingview-widget-container__widget';

    const copyright = document.createElement('div');
    copyright.className = 'tradingview-widget-copyright';
    const copyrightLink = document.createElement('a');
    copyrightLink.href = technicalGaugeSymbolUrl;
    copyrightLink.target = '_blank';
    copyrightLink.rel = 'noopener noreferrer';
    copyrightLink.textContent = 'Technical rating by TradingView';
    copyright.append(copyrightLink);

    const script = document.createElement('script');
    script.type = 'text/javascript';
    script.src = technicalGaugeScriptUrl;
    script.async = true;
    script.textContent = JSON.stringify({
        colorTheme: 'dark',
        displayMode: 'single',
        height: '250',
        interval: '1m',
        isTransparent: true,
        locale: 'en',
        showIntervalTabs: false,
        symbol: 'OANDA:XAUUSD',
        width: '100%',
    });

    technicalGaugeRoot.replaceChildren(container, loadingMessage);
    technicalGaugeFrameObserver = new MutationObserver(() => observeTechnicalGaugeFrame(container, manualRefresh, loadingMessage));
    technicalGaugeFrameObserver.observe(container, { childList: true, subtree: true });

    script.addEventListener('load', () => observeTechnicalGaugeFrame(container, manualRefresh, loadingMessage), { once: true });
    script.addEventListener('error', () => {
        technicalGaugeRoot.setAttribute('aria-busy', 'false');
        loadingMessage.textContent = 'TradingView could not load the gauge. Retry it or open the technicals page below.';
        setTechnicalGaugeStatus('TradingView’s gauge script could not load. Check the connection, retry, or open the technicals page below.', 'unavailable');
    }, { once: true });

    container.append(widgetSlot, copyright, script);
    technicalGaugeFrameTimeout = window.setTimeout(() => {
        observeTechnicalGaugeFrame(container, manualRefresh, loadingMessage);
        if (technicalGaugeFrameLoaded) return;
        technicalGaugeRoot.setAttribute('aria-busy', 'false');
        loadingMessage.textContent = 'The gauge is unavailable. Retry it or open the technicals page below.';
        setTechnicalGaugeStatus('The TradingView gauge did not finish loading. Retry it or open the technicals page below.', 'unavailable');
    }, technicalGaugeFrameTimeoutMs);
}

function initializeTechnicalGauge() {
    if (!technicalGaugeRoot || !technicalGaugeRefreshButton) return;
    mountTechnicalGauge();
    window.setInterval(() => {
        if (!document.hidden && Date.now() - technicalGaugeLastRequestAt >= technicalGaugeRefreshIntervalMs) {
            mountTechnicalGauge();
        }
    }, technicalGaugeRefreshIntervalMs);
    document.addEventListener('visibilitychange', () => {
        if (!document.hidden && Date.now() - technicalGaugeLastRequestAt >= technicalGaugeRefreshIntervalMs) {
            mountTechnicalGauge();
        }
    });
    technicalGaugeRefreshButton.addEventListener('click', () => mountTechnicalGauge(true));
}

function numberValue(id) {
    return document.getElementById(id).valueAsNumber;
}

function decimalsForStep(step) {
    const text = String(step).toLowerCase();
    if (text.includes('e-')) return Math.min(8, Number(text.split('e-')[1]) || 0);
    return Math.min(8, (text.split('.')[1] || '').length);
}

function setStatus(message, tone) {
    status.textContent = message;
    if (tone) status.dataset.tone = tone;
    else delete status.dataset.tone;
}

function setFieldError(id, message) {
    const input = document.getElementById(id);
    const messageNode = document.getElementById(`${id}-error`);
    if (!input || !messageNode) return;
    input.setAttribute('aria-invalid', message ? 'true' : 'false');
    messageNode.textContent = message;
}

function clearErrors() {
    numericInputs.forEach(input => setFieldError(input.id, ''));
}

function validate(values) {
    const errors = [];
    const minimumFields = [
        ['reference-balance', values.referenceBalance, minimumBalanceUsd, 'Enter a reference balance of at least $0.01.'],
        ['risk-percent', values.riskPercent, minimumRiskPercent, 'Enter a risk percentage of at least 0.01%.'],
        ['entry-price', values.entryPrice, minimumPriceUsdPerOunce, 'Enter a broker entry price of at least $0.01 per ounce.'],
        ['stop-price', values.stopPrice, minimumPriceUsdPerOunce, 'Enter a stop price of at least $0.01 per ounce.'],
        ['target-price', values.targetPrice, minimumPriceUsdPerOunce, 'Enter a target price of at least $0.01 per ounce.'],
        ['contract-size', values.contractSize, minimumContractSizeOuncesPerLot, 'Enter the broker contract size in troy ounces per lot.'],
        ['minimum-volume', values.minimumVolume, minimumVolumeLots, 'Enter the broker minimum volume in lots.'],
        ['volume-step', values.volumeStep, minimumVolumeLots, 'Enter the broker volume increment.'],
    ];

    minimumFields.forEach(([id, value, minimum, message]) => {
        if (!Number.isFinite(value) || value < minimum) errors.push({ id, message });
    });

    if (Number.isFinite(values.riskPercent) && values.riskPercent > maximumRiskPercent) {
        errors.push({ id: 'risk-percent', message: `Risk percentage must be ${maximumRiskPercent}% or less.` });
    }

    if (!Number.isFinite(values.roundTripCost) || values.roundTripCost < 0) {
        errors.push({ id: 'round-trip-cost', message: 'Enter a round-trip cost of zero or more.' });
    }

    if (Number.isFinite(values.entryPrice) && Number.isFinite(values.stopPrice)) {
        if (values.direction === 'long' && values.stopPrice >= values.entryPrice) {
            errors.push({ id: 'stop-price', message: 'For a long scenario, the stop must be below entry.' });
        } else if (values.direction === 'short' && values.stopPrice <= values.entryPrice) {
            errors.push({ id: 'stop-price', message: 'For a short scenario, the stop must be above entry.' });
        }
    }

    if (Number.isFinite(values.entryPrice) && Number.isFinite(values.targetPrice)) {
        if (values.direction === 'long' && values.targetPrice <= values.entryPrice) {
            errors.push({ id: 'target-price', message: 'For a long scenario, the target must be above entry.' });
        } else if (values.direction === 'short' && values.targetPrice >= values.entryPrice) {
            errors.push({ id: 'target-price', message: 'For a short scenario, the target must be below entry.' });
        }
    }

    return errors;
}

function clearResults() {
    results.hidden = true;
}

function showResults(values) {
    const stopDistance = Math.abs(values.entryPrice - values.stopPrice);
    const targetDistance = Math.abs(values.targetPrice - values.entryPrice);
    const riskBudget = values.referenceBalance * values.riskPercent / 100;
    const stopRiskPerLot = stopDistance * values.contractSize + values.roundTripCost;
    const targetRewardPerLot = targetDistance * values.contractSize - values.roundTripCost;
    const rawLots = riskBudget / stopRiskPerLot;
    const stepCount = Math.floor((rawLots + values.volumeStep * 1e-10) / values.volumeStep);
    const volumeDecimals = decimalsForStep(values.volumeStep);
    const roundedLots = Number((stepCount * values.volumeStep).toFixed(volumeDecimals));
    const lots = roundedLots >= values.minimumVolume ? roundedLots : 0;
    const modeledStopRisk = lots * stopRiskPerLot;
    const netTargetPnl = lots * targetRewardPerLot;
    const exposure = lots * values.contractSize;
    const grossRewardRisk = targetDistance / stopDistance;
    const netRewardRisk = targetRewardPerLot / stopRiskPerLot;

    if (![riskBudget, stopRiskPerLot, rawLots, lots, modeledStopRisk, netTargetPnl, exposure, grossRewardRisk, netRewardRisk].every(Number.isFinite)) {
        clearResults();
        setStatus('These inputs exceed the calculator’s numeric range. Review the values and calculate again.', 'error');
        return;
    }

    document.getElementById('result-lots').textContent = lots > 0
        ? `${numberFormat.format(lots)} lots`
        : `Below ${volumeFormat.format(values.minimumVolume)} lot minimum`;
    document.getElementById('result-size-note').textContent = lots > 0
        ? `${numberFormat.format(exposure)} troy oz reference exposure · rounded down from ${volumeFormat.format(rawLots)} lots`
        : `The risk budget supports ${volumeFormat.format(rawLots)} lots before rounding; no valid volume remains at the entered minimum and step.`;
    document.getElementById('result-budget').textContent = usd.format(riskBudget);
    document.getElementById('result-stop-risk').textContent = usd.format(modeledStopRisk);
    document.getElementById('result-gross-rr').textContent = `${ratioFormat.format(grossRewardRisk)} : 1`;
    document.getElementById('result-net-rr').textContent = `${ratioFormat.format(netRewardRisk)} : 1`;
    document.getElementById('result-target-pnl').textContent = lots > 0 ? usd.format(netTargetPnl) : 'No volume';
    document.getElementById('result-exposure').textContent = lots > 0 ? `${numberFormat.format(exposure)} oz` : 'No volume';

    const costNote = document.getElementById('result-cost-note');
    costNote.textContent = values.roundTripCost > 0
        ? `Includes ${usd.format(values.roundTripCost)} estimated round-trip cost per lot. Costs are your estimate, not a broker quote.`
        : 'Round-trip cost is $0 in this scenario. Spread, commission, and slippage are excluded until you enter an estimate.';

    results.hidden = false;
    if (lots === 0) {
        setStatus('Scenario calculated. No volume fits the entered broker increment at this risk budget.', 'warning');
    } else if (targetRewardPerLot <= 0) {
        setStatus('Scenario calculated. Estimated round-trip costs meet or exceed the target’s gross reward per lot.', 'warning');
    } else if (values.roundTripCost === 0) {
        setStatus('Scenario calculated with zero estimated costs. Add your broker costs to include them in the result.', 'warning');
    } else {
        setStatus('Scenario calculated from your inputs. Check the contract and cost assumptions with your broker.', 'success');
    }
}

function calculate(focusFirstInvalid = false) {
    clearErrors();
    const direction = new FormData(form).get('direction');
    const values = {
        referenceBalance: numberValue('reference-balance'),
        riskPercent: numberValue('risk-percent'),
        entryPrice: numberValue('entry-price'),
        stopPrice: numberValue('stop-price'),
        targetPrice: numberValue('target-price'),
        contractSize: numberValue('contract-size'),
        roundTripCost: numberValue('round-trip-cost'),
        minimumVolume: numberValue('minimum-volume'),
        volumeStep: numberValue('volume-step'),
        direction,
    };
    const errors = validate(values);

    if (errors.length) {
        clearResults();
        errors.forEach(error => setFieldError(error.id, error.message));
        setStatus('Review the highlighted fields before calculating this scenario.', 'error');
        if (focusFirstInvalid) document.getElementById(errors[0].id)?.focus();
        return;
    }

    showResults(values);
}

form.addEventListener('submit', event => {
    event.preventDefault();
    calculationRequested = true;
    calculate(true);
});

form.addEventListener('input', () => {
    if (calculationRequested) calculate();
});

form.addEventListener('change', () => {
    if (calculationRequested) calculate();
});

initializeTechnicalGauge();
