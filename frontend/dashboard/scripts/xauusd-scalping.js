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
    if (!technicalGaugeRoot || !technicalGaugeStatus || !technicalGaugeLastRequest || !technicalGaugeRefreshButton) return;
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

initializeTechnicalGauge();
