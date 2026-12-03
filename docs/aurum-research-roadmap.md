# AURUM gold research roadmap

This document turns the AURUM brief into an auditable sequence of research
work for the existing Quant Desk repository. The web app now runs an initial
gold-baseline experiment; neither that experiment nor the proposed return
targets establish a profitable strategy.

## Research objective and acceptance

Investigate 15-minute XAUUSD and COMEX gold futures hypotheses with causal,
reproducible data and out-of-sample evidence. The brief's 50% minimum CAGR,
100% aspirational CAGR, 10% maximum drawdown, CAGR/drawdown ratio of at least
2, and positive after-cost expectancy are optimization targets only. They are
not forecasts, guarantees, or current results. A strategy should be rejected
when it fails appropriate baselines, transaction-cost stress, or untouched
holdout evaluation, even if it meets a headline target in training data.

The `/xauusd-scalping` page runs a read-only, 15-minute research experiment;
it does not publish a live long/short gauge. The user's earlier request to omit
a risk calculator remains in force. No paper trading, orders, account state,
or risk calculator is introduced by this roadmap.

## Implemented first research slice

The `/xauusd-scalping` page runs a transient experiment on the registered
Pluang Commodities XAUUSD 15-minute history already stored in local SQLite. It
does not fetch market data during the run or persist experiment results. The
current registered source is a Yahoo Finance `GC=F` research proxy; the app
returns the exact source, price basis, data issue, and freshness metadata with
every result. The run is user-triggered and bounded.

Each run requires an explicit all-in round-trip cost assumption from the user.
It compares a no-position reference, buy and hold, 10/30-bar SMA, a 20-bar
channel breakout, a 20-bar mean-reversion rule, and a DSS Bressert crossover
with PDS 10, EMA 9, trigger 5, and 20/80 extreme zones. Signals use only
completed bars and enter at the next bar open. Results report training,
validation, and test metrics from chronological 60/20/20 splits, including
trade outcomes, drawdown, ratios, turnover, and estimated costs paid. The
processing cap is 20,000 bars, with a minimum of 100 completed bars.

The page requires an explicit all-in round-trip cost from 0 to 250 basis
points. Zero is a gross-only control. Results disclose the one-way assumption,
costs at position changes, normalized 1x equity compounding, observed daily
ratio calculation, data gaps, stale status, and the selected price source.
Users reach market-data recovery from the missing-history and error states.

This slice is an exploratory baseline runner, not a strategy promotion gate.
It does not implement parameter selection, cost stress, walk-forward
evaluation, multiple-testing correction, bootstrap uncertainty, macro-vintage
joins, order-flow features, probability calibration, or independent review.
The displayed test split is not a locked untouched holdout. No directional
signal, account state, paper trading, or order placement is produced.

## Audited repository state

| Area | Verified current capability | Gap before the AURUM objective is supportable |
| --- | --- | --- |
| Gold price input | The Pluang Commodities XAUUSD registration is scored from Yahoo Finance 15-minute COMEX gold futures (`GC=F`) under the Pluang product identity. | It is a futures research proxy, not Pluang spot/contract data. No validated native XAUUSD feed is configured. |
| TradingView | OANDA:XAUUSD is embedded as a separate comparison chart. | It does not supply the lab's inputs or establish that its price matches the `GC=F` reference. |
| Gold experiment | The web lab runs six fixed baselines over completed 15-minute bars with explicit costs and chronological 60/20/20 splits. | The run is exploratory, not a locked holdout or strategy qualification. Walk-forward tests, cost stress, multiple-testing controls, and independent review remain open. |
| Volume / order flow | One score factor is explicitly an OHLCV-derived volume-delta proxy. | No gold trade-level aggressor side, bid/ask executions, or order book is available to establish actual delta, imbalance, or absorption. |
| Macro context | Existing macro indicators are available separately at [`/macro`](/macro), including dollar and yield series. | Those series are not timestamp/vintage-aligned inputs to the XAUUSD score and must not be described as part of its current calculation. |
| Historical evaluation | The initial baseline lab reports net returns, CAGR, drawdown, ratios, trade outcomes, and sample provenance for its fixed rules. | No calibrated gold probability model or verified gold strategy report with cost stress and an uncontaminated untouched holdout has been established. |
| Data access | Provider documentation records no public Pluang developer API found for this purpose; automated scraping is not enabled. | Native spot/order-flow research needs an approved data agreement or permitted export, plus source and retention terms. |

The detailed provider and score contracts remain in
[`exchange-data-providers.md`](exchange-data-providers.md) and
[`signal-scoring.md`](signal-scoring.md). Re-audit those source files when
provider coverage or the model changes; this table is a concise snapshot, not a
second runtime definition.

## Seed literature registry

Only bibliographic details and abstract-level descriptions verified during the
initial source check are recorded here. This is not yet the full literature
review requested in the brief. Before using a paper to justify a production
feature, inspect the full text or an author/institution copy and record its
sample, variable definitions, observation period, tests, significance, limits,
and reproducibility. Do not infer gold results from studies of other assets.

| Source | Verified scope at this stage | How it can inform AURUM | Open verification work |
| --- | --- | --- | --- |
| Sobti, “What Triggers Intraday Price Jumps and Co-Jumps in Gold?” *International Review of Financial Analysis* 105 (2025), 104380. DOI: [10.1016/j.irfa.2025.104380](https://doi.org/10.1016/j.irfa.2025.104380). | Abstract/metadata identify five-minute CME gold futures and SPDR Gold ETF observations, with event-study and penalized-regression methods. | Candidate design for jump/catalyst event studies; not evidence that a live 15-minute direction can be predicted. | Retrieve full text; verify observation dates, jump definition, variables, coefficient uncertainty, robustness, and replication inputs. |
| Batten, Lucey, McGroarty, Peat & Urquhart, “Does Intraday Technical Trading Have Predictive Power in Precious Metal Markets?” *Journal of International Financial Markets, Institutions & Money* 52 (2018), 102–113. DOI: [10.1016/j.intfin.2017.06.005](https://doi.org/10.1016/j.intfin.2017.06.005). | Publisher and author-institution metadata identify three popular moving-average rules evaluated on precious-metal intraday data. Exact sample details and conclusions have not been confirmed in this pass. | Historical technical-rule baseline candidate; the market, execution basis, costs, and statistical inference must match the eventual full-text review. | Verify instruments, dates, rule definitions, independent/dependent variables, data-snooping controls, transaction costs, findings, and replicability. |
| Jin, “Performance of Intraday Technical Trading in China's Gold Market.” *Journal of International Financial Markets, Institutions & Money* 76 (2022), 101481. DOI: [10.1016/j.intfin.2021.101481](https://doi.org/10.1016/j.intfin.2021.101481). | The abstract discusses data-snooping control, costs, market regimes, and rebalancing; its conclusion cautions that attractive out-of-sample performance may not persist. | Supports strict baseline, cost, regime, and holdout checks. Its market and execution context do not establish an XAUUSD edge. | Verify instruments, period, exact tests, significance, strategy universe, costs, and the scope of the out-of-sample conclusion. |
| Elder, Miao & Ramchander, “Impact of Macroeconomic News on Metal Futures.” *Journal of Banking & Finance* 36(1) (2012), 51–65. DOI: [10.1016/j.jbankfin.2011.06.007](https://doi.org/10.1016/j.jbankfin.2011.06.007). | Metadata and abstract describe intraday metal-futures analysis, including gold, silver, copper, and scheduled macroeconomic announcements. | Candidate for event-time alignment and catalyst hypotheses; announcement response is not itself a trading rule. | Retrieve full text; verify announcement set, surprise construction, sample dates, dependent variables, significance corrections, and robustness. |
| Cont, Kukanov & Stoikov, “The Price Impact of Order Book Events.” *Journal of Financial Econometrics* 12(1) (2014), 47–88. DOI: [10.1093/jjfinec/nbt003](https://doi.org/10.1093/jjfinec/nbt003). | The study concerns order-book events in 50 U.S. equities using NYSE TAQ data. | A method reference for event-based order-flow measurement only. It is not direct gold evidence and does not validate OHLCV volume-delta proxies. | Verify event definitions, model specification, sample and limits before adapting any method to authorized gold book/trade data. |
| Hauptfleisch, Putniņš & Lucey, “Who Sets the Price of Gold? London or New York.” *Journal of Futures Markets* 36 (2016), 564–586. DOI: [10.1002/fut.21775](https://doi.org/10.1002/fut.21775). | Publisher abstract reports 17 years of intraday London spot and New York futures data. Both contribute to price discovery; New York has the larger average share, with variation across time related to market structure, liquidity, daylight hours, and macro announcements. | Supports testing session and cross-market context. The long-run price-discovery result is not an intraday directional rule for the current proxy. | Verify precise period, sampling/alignment, price-discovery estimator, robustness, and whether source coverage matches the current product. |
| Ready & Ready, “Order Flows and Financial Investor Impacts in Commodity Futures Markets.” *The Review of Financial Studies* 35(10) (2022), 4712–4755. DOI: [10.1093/rfs/hhac008](https://doi.org/10.1093/rfs/hhac008). | Publisher abstract reports intraday commodity-index trade flows have statistically strong but temporary effects on commodity-futures prices; it also cautions that observed note-issuance returns are not explained by the small hedge trades. The exact sample, contracts, and variable construction are not recorded here. | A method and caution reference for measuring actual signed flows and distinguishing association from causal impact. It does not validate candle-derived volume delta or establish a gold scalp edge. | Review the full text for instruments, period, flow measures, timing, inference, and commodity-specific results; verify reproducibility before adapting the design. |
| Federal Reserve Bank of Chicago, [“What Drives Gold Prices?” Chicago Fed Letter 464 (2021)](https://www.chicagofed.org/publications/chicago-fed-letter/2021/464). | Institutional discussion of real rates, inflation expectations, and economic activity as gold-price context. This is not a peer-reviewed intraday forecast study. | Helps define macro variables for descriptive context and candidate causal/event studies. | Verify underlying series, sample period, and cited primary research; keep macro observations separate until point-in-time timestamps and vintages are auditable. |

The registry should grow to cover intraday momentum, reversal, volatility
clustering, session effects, and the remaining sources in the AURUM brief. Each
entry must separate paper-reported evidence from our interpretation and from a
new testable hypothesis.

## Implementation backlog

The order below is intentional: later models depend on the data and evidence
gates above them.

1. **Literature audit.** Complete the registry with full bibliographic records,
   methods, datasets and periods, independent/dependent variables, statistical
   significance, findings, limitations, reproducibility, applicability, and
   a bounded executable hypothesis for each study. Verify DOI and full text;
   mark unavailable material instead of filling gaps by inference.
2. **Data rights and inventory.** Keep the current proxy labeled as such.
   Identify legally usable XAUUSD spot, COMEX GC/Micro Gold, spread, trades,
   open interest, and book sources. Record source, contract, timezone, units,
   licensing, timestamp meaning, corrections, gaps, and retention terms before
   collecting or joining them. Do not scrape Pluang.
3. **Point-in-time data quality.** Reuse current service/provider and SQLite
   ownership. Add checks for completed bars, duplicates, gaps, roll boundaries,
   bad ticks, clock alignment, and release timestamps/vintages. A macro value
   must not enter a historical decision before it was publicly observable.
4. **Causal market structure.** Specify deterministic swing confirmation,
   BOS/CHoCH/MSS, range and failed-breakout rules. Confirm pivots only with
   information available at that decision time. Test gap, boundary, and
   repeated-level cases before displaying any structure label.
5. **Simple baseline experiments.** Initial implementation is live in the
   XAUUSD research lab: no-position, buy-and-hold, moving-average, breakout,
   mean-reversion, and DSS baselines with user-entered costs and causal
   next-open entry. Extend it with session comparisons, cost stress, walk-forward
   checks, sensitivity, regime splits, randomized baselines, and controls for
   repeated testing before considering any result confirmatory.
6. **Hypothesis laboratory.** Add absorption, failed breakout, compression,
   structure continuation, macro-event, and session hypotheses only when their
   input data exists. Separate exploratory results from confirmatory holdouts;
   reject a strategy that fails cost or robustness checks.
7. **Probability and abstention.** Only after a defined target and reliable
   out-of-sample evidence, compare simple calibrated probability models. Report
   calibration (including Brier score), uncertainty, sample coverage, and
   abstentions. Never relabel an oscillator or existing signal score as
   confidence or probability.
8. **Order-flow research.** Proceed only with authorized trade/book data that
   identifies aggressor side and has audited timestamps. Compare delta and
   imbalance features against OHLCV-only baselines. Treat absorption as a
   hypothesis requiring subsequent price response, not as a fact inferred
   from candle volume.
9. **Independent verification and monitoring.** Add an independent review
   checklist for leakage, non-repainting behavior, costs, sample construction,
   reproducibility, and provider provenance. Monitor freshness, input drift,
   coverage, and holdout performance; require re-review after material data or
   model changes.
10. **Readiness decision.** Publish a strategy only after its data basis,
    model identity, chronological evaluation, costs, baseline comparison,
    calibration where relevant, independent review, and current limitations
    are visible together. Report when targets are not met.

## Repository boundaries

The first implementation slices fit the existing `backend/service`,
`quant/core`, frontend, and SQLite architecture. The AURUM brief's proposed
`aurum/crates/*` workspace and a paper-trading engine cross the repository's
current architecture and read-only execution rules. They require explicit
approval to change those rules before implementation. This roadmap does not
create a new store, service, package, account/position/order state, or
paper-trading workflow. Any future architecture proposal should identify the
affected boundaries, migration, data ownership, and rollback before code is
written.

## Decision record

1. **Direct effect:** Run real deterministic baseline experiments over local
   gold history with explicit costs and display their sample provenance.
2. **Immediate consequence:** Users can compare simple research rules without
   mistaking a score for a probability or a trade instruction.
3. **Repeated use:** Results remain transient; repeated inspection of the same
   final split can contaminate it, so each report warns that it is not locked.
4. **Interactions:** The run shares the existing serialized backtest lock and
   reads the registered product's exact market-data source without syncing it.
5. **Accumulation:** Fixed rules establish a baseline for later controlled
   additions; no parameter optimizer is included in this slice.
6. **Failure boundaries:** Missing, stale, malformed, or too-short history is
   shown as unavailable/insufficient; source gaps and proxy identity remain
   visible in the report.
7. **Recovery:** Sync Pluang Commodities history from the dashboard and rerun;
   pursue licensed native or order-flow data before adding dependent models.
8. **Governance:** Preserve the read-only product and no-risk-calculator
   boundaries; new crates and paper trading need explicit architecture approval.
9. **Trajectory:** Research-only staging may make a later validated model easier
   to audit; this is a hypothesis and depends on source coverage and complete
   out-of-sample results.
10. **Decision:** Keep the experiment user-triggered and transient in the
    existing route, database, and UI architecture. Reconsider the research
    scope when native data, completed-bar freshness, or validation evidence
    materially changes.
