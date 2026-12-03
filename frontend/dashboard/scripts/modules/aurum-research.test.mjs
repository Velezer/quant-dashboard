import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';

class FakeElement {
    constructor(tagName = '') {
        this.tagName = tagName;
        this.children = [];
        this.dataset = {};
        this.attributes = new Map();
        this.listeners = new Map();
        this.textContent = '';
        this.value = '';
    }

    append(...children) { this.children.push(...children); }
    replaceChildren(...children) { this.children = children; }
    setAttribute(name, value) { this.attributes.set(name, value); }
    getAttribute(name) { return this.attributes.get(name) ?? null; }
    addEventListener(name, listener) { this.listeners.set(name, listener); }
    reportValidity() { return true; }
}

function findChild(root, predicate) {
    if (predicate(root)) return root;
    for (const child of root.children) {
        const found = findChild(child, predicate);
        if (found) return found;
    }
    return null;
}

test('missing AURUM history offers an explicit sync that runs after candles arrive', async () => {
    const elements = new Map([
        ['aurum-experiment-form', new FakeElement('form')],
        ['aurum-round-trip-cost', new FakeElement('input')],
        ['aurum-run-button', new FakeElement('button')],
        ['aurum-lab-status', new FakeElement('p')],
        ['aurum-lab-results', new FakeElement('div')],
    ]);
    elements.get('aurum-round-trip-cost').value = '12';
    const responses = [
        { status: 'no_history', message: 'No local XAUUSD history is stored yet.', recovery_url: '/' },
        { status: 'sync_queued' },
        {
            status: 'ok',
            dataset: { symbol: 'XAUUSD', completed_bar_count: 100, history_is_stale: false },
            sample: { bar_count: 100, intervals_over_30_minutes: 0 },
            assumptions: { round_trip_cost_bps: 12, one_way_cost_bps: 6 },
            evidence_gate: { test_sample_sufficient: false },
            results: [],
            limitations: [],
        },
    ];
    const requests = [];
    const source = await readFile(new URL('./aurum-research.js', import.meta.url), 'utf8');
    const context = {
        AbortController,
        Date,
        Intl,
        Number,
        JSON,
        Math,
        Promise,
        document: {
            getElementById: id => elements.get(id) ?? null,
            createElement: tagName => new FakeElement(tagName),
            createTextNode: text => Object.assign(new FakeElement('#text'), { textContent: text }),
        },
        fetch: async (_url, request) => {
            requests.push(JSON.parse(request.body));
            return { ok: true, json: async () => responses.shift() };
        },
        window: {
            setTimeout: callback => { Promise.resolve().then(callback); return 1; },
            clearTimeout: () => {},
        },
    };
    vm.runInNewContext(source, context);

    await elements.get('aurum-experiment-form').listeners.get('submit')({ preventDefault() {} });
    assert.match(elements.get('aurum-lab-status').textContent, /Load the GC=F research history/);
    const recoveryButton = findChild(
        elements.get('aurum-lab-results'),
        node => node.className === 'aurum-recovery-button',
    );
    assert.ok(recoveryButton, 'missing history should have a visible recovery action');

    await recoveryButton.listeners.get('click')({ preventDefault() {} });

    assert.deepEqual(requests.map(request => request.request_sync), [false, true, false]);
    assert.match(elements.get('aurum-lab-status').textContent, /Research run complete/);
});
