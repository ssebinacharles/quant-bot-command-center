import { useEffect, useState } from 'react';
import { fetchCommandOverview, fetchPlaybooks, loginSession, logoutSession } from './services/api';
import { useSim } from './sim';
import { Aurora, Analog, Bayes, Cone, Ladder, Lines, Membrane, NoFeed, Panel, PriceChart, Vortex } from './Panels';
import { fmt } from './format';
import './App.css';
import Operations from './Operations';
import Intelligence from './Intelligence';

const money = (v, prefix = '$') => v == null ? '—' : `${Number(v) < 0 ? '−' : '+'}${prefix}${fmt(Math.abs(v), 2)}`;
const stamp = (value) => value ? new Date(value).toLocaleTimeString([], { hour12: false }) : '—';
const modTone = (value) => ['TREND_UP', 'TRENDING_UP', 'BULL_CLIMAX'].includes(value) ? 'g' : ['TREND_DOWN', 'TRENDING_DOWN', 'BEAR_CLIMAX'].includes(value) ? 'r' : 'a';
const providerTitle = (entry, fallback) => (entry?.model || entry?.provider || fallback).toUpperCase();
const panelStatus = (entry) => entry?.status?.replaceAll('_', ' ').toUpperCase() || 'NOT CONFIGURED';

function Resolution({ tiles, selected, setSelected, simulation, readiness = [] }) {
  if (!tiles?.length) return <NoFeed label="NO MARKET STATES · CONNECT INGESTION" />;
  return <div className="resolution-grid">
    {tiles.slice(0, 12).map((row, i) => <button type="button" disabled={simulation} onClick={() => setSelected(row.symbol)} key={row.symbol || i} className={`resolution-cell ${modTone(row.regime)} ${selected === row.symbol ? 'selected' : ''}`}>
      <div className="res-top"><b>{row.symbol}</b><span>{i < 9 ? `0${i + 1}` : i + 1}</span></div>
      <div className="res-price">{fmt(row.price, row.price > 500 ? 2 : 5)}</div>
      <div className="res-meter"><i style={{ width: `${row.rsi != null && Number.isFinite(Number(row.rsi)) ? Math.max(3, Math.min(100, Number(row.rsi))) : 0}%` }} /></div>
      <div className="res-bottom"><span>{(row.regime || 'UNKNOWN').replace('TRENDING_', 'TREND_')}</span><span>{simulation ? `RSI ${fmt(row.rsi, 0)}` : (() => { const r = readiness.find(item => item.symbol === row.symbol); return !r?.fresh ? 'STALE FEED' : !r?.feature_ready ? `WARMUP ${r?.contiguous_closed_m1 || 0}/60` : row.decision_current ? `${row.quant_action || 'HOLD'} · ${fmt(row.quant_score, 0)}` : 'NO AUDIT'; })()}</span></div>
    </button>)}
  </div>;
}

function BrainBridge({ deep, fast, intents, simulation, mock }) {
  const sample = simulation ? mock : null;
  const deepText = simulation ? 'SIMULATED ANALYST' : panelStatus(deep);
  const fastText = simulation ? 'SIMULATED EXECUTOR' : panelStatus(fast);
  const eventList = simulation ? sample?.intents || [] : intents || [];
  return <div className="brain-bridge">
    <div className="agent-box agent-deep">
      <div className="agent-heading">DEEP RESEARCH <span className="status-dot" /></div>
      <strong>{simulation ? 'OPENAI · DEMO' : providerTitle(deep, 'OPENAI')}</strong>
      <small>{deepText}</small>
      <div className="agent-data"><span>ROLE</span><b>MACRO / PLAYBOOK</b><span>LINK</span><b>{simulation ? 'SIMULATION' : deep?.connectivity?.toUpperCase() || 'NOT CHECKED'}</b><span>THESIS</span><b>{simulation ? sample?.sol?.thesis : 'NOT YET RECORDED'}</b></div>
    </div>
    <div className="brain-wire"><span>PLAYBOOK</span><div className="brain-orbit">⇄</div><div className="wire-line" /><span>RISK GATE</span><small>NO DIRECT BROKER ACCESS</small></div>
    <div className="agent-box agent-fast">
      <div className="agent-heading">FAST INFERENCE <span className="status-dot" /></div>
      <strong>{simulation ? 'CEREBRAS · DEMO' : providerTitle(fast, 'GROQ / CEREBRAS')}</strong>
      <small>{fastText}</small>
      <div className="agent-data"><span>ROLE</span><b>ADVISORY / CONFIRM</b><span>LATENCY</span><b>{simulation ? `${fmt(sample?.cel?.lat, 0)} ms · SIM` : 'NOT MEASURED'}</b><span>REQUESTS</span><b>{simulation ? fmt(sample?.sol?.issued, 0) : '—'}</b></div>
    </div>
    <div className="intent-list"><div className="intent-title">{simulation ? 'SIMULATED ORDERS' : 'QUANT DECISION AUDITS'} <span>{eventList.length} RECORDS</span></div>
      {eventList.slice(0, 4).map((rec, i) => <div className="intent-row" key={rec.id ?? i}>
        <b className={(rec.action || rec.side) === 'BUY' ? 'g' : (rec.action || rec.side) === 'SELL' ? 'r' : 'a'}>{rec.action || rec.side}</b>
        <span title={rec.reason || ''}>{rec.symbol || rec.sym}</span><span>{simulation ? fmt(rec.lots, 2) : `Q ${fmt(rec.quant_score, 0)}`}</span>
        <em>{simulation ? (rec.ok ? 'SIM FILL' : 'SIM REJECT') : 'ADVISORY'}</em>
      </div>)}
      {!eventList.length && <div className="empty-intents">{simulation ? 'NO SIMULATED INTENTS' : 'NO AUDITED STRATEGY DECISIONS'}</div>}
    </div>
  </div>;
}

function ResearchView({ snapshot, playbooks, error }) {
  const tests = snapshot?.research?.backtests || [];
  const reviews = snapshot?.research?.deep_reviews || [];
  return <div className="subview">
    <Panel title="BACKTEST EXPERIMENTS" tag="RESEARCH" badge={`${tests.length} SAVED`} className="c7">
      {tests.length ? <div className="data-list">{tests.map(t => <div key={t.id} className="data-row"><b>{t.symbol}</b><span>{t.strategy}</span><span>{stamp(t.created_at)}</span><em>#{t.id}</em></div>)}</div> : <NoFeed label="NO COMPLETED BACKTESTS SAVED" />}
    </Panel>
    <Panel title="PLAYBOOK REGISTRY" tag="RESEARCH" badge="MANUAL APPROVAL" className="c5">
      {playbooks?.length ? <div className="data-list">{playbooks.map(p => <div className="data-row" key={p.version}><b>v{p.version}</b><span>{p.status}</span><em>{(p.checksum || p.content_hash || '').slice(0, 9)}</em></div>)}</div> : <NoFeed label={error ? 'STAFF ACCESS REQUIRED' : 'NO PLAYBOOKS / STAFF ACCESS REQUIRED'} />}
    </Panel>
    <Panel title="DEEP MODEL REVIEWS" tag="RESEARCH" badge={`${reviews.length} RECORDED`} className="c6">
      {reviews.length ? <div className="data-list">{reviews.map(r => <div className="data-row" key={r.id}><b>#{r.id}</b><span>{r.provider?.toUpperCase()}</span><span>{r.sample_count} TRADES</span><em>{r.status}</em></div>)}</div> : <NoFeed label="NO PAID DEEP RESEARCH REVIEWS YET" />}
    </Panel>
    <Panel title="MODEL EVALUATION" tag="RESEARCH" badge="QUANT VS AI" className="c6"><NoFeed label="AWAITING AUDITED OUT-OF-SAMPLE MODEL COMPARISONS" /></Panel>
  </div>;
}

function RiskView({ snapshot }) {
  const r = snapshot?.risk;
  const broker = r?.broker_telemetry;
  const brokerFresh = broker?.status === 'FRESH_TERMINAL_REPORTED';
  return <div className="subview">
    <Panel tag="GUARD" title="EXECUTION AUTHORITY" badge="FAIL CLOSED" className="c6"><div className="risk-matrix">
      <div><span>EXECUTION MODE</span><strong className="a">{r?.execution_mode || 'UNKNOWN'}</strong></div><div><span>LIVE ORDERS</span><strong className={r?.live_trading_enabled ? 'r' : 'g'}>{r?.live_trading_enabled ? 'ENABLED · VERIFY' : 'DISABLED'}</strong></div>
      <div><span>PAPER ENGINE</span><strong className={r?.paper_halted ? 'r' : r?.paper_enabled ? 'a' : 'g'}>{r?.paper_halted ? 'HALTED' : r?.paper_enabled ? 'SIMULATING' : 'OFF'}</strong></div><div><span>BROKER</span><strong>{r?.broker_connection || 'NOT CHECKED'}</strong></div>
      <div><span>PAPER FILL MODEL</span><strong>{r?.paper_mode || 'UNCONFIGURED'}</strong></div><div><span>PAPER DD LIMIT</span><strong>{r?.paper_max_drawdown_percent == null ? '—' : `${fmt(r.paper_max_drawdown_percent, 1)}%`}</strong></div>
    </div><p className="risk-note">This screen is read only. Demo orders require the Operations controls and validated account state. Paper accounting is simulated, not Exness/MT5 equity.</p></Panel>
    <Panel tag="LIMITS" title="BROKER-REPORTED RISK TELEMETRY" className="c6">
      <div className="risk-matrix">
        <div><span>TELEMETRY</span><strong className={brokerFresh ? 'g' : 'r'}>{brokerFresh ? 'FRESH · UNVERIFIED' : 'STALE / NO FEED'}</strong></div>
        <div><span>BROKER EQUITY</span><strong>{brokerFresh ? fmt(broker?.equity) : 'NOT VERIFIED'}</strong></div>
        <div><span>FREE MARGIN</span><strong>{brokerFresh ? fmt(broker?.free_margin) : 'NOT VERIFIED'}</strong></div>
        <div><span>BROKER POSITIONS</span><strong>{brokerFresh ? fmt(broker?.open_positions, 0) : '—'}</strong></div>
        <div><span>OPEN EXPOSURE</span><strong>{r?.portfolio_exposure == null ? 'NOT MODELED' : fmt(r.portfolio_exposure)}</strong></div>
        <div><span>MAX QUOTE AGE</span><strong>{fmt(r?.max_tick_age_seconds, 1)} seconds</strong></div>
      </div>
      <p className="risk-note">Broker telemetry is reported by the MT5 terminal, not independently reconciled with the broker. It cannot authorize live orders. Forward paper trading also depends on fresh quote and contract data.</p>
    </Panel>
    <Panel tag="PAPER" title="PAPER SIMULATOR EVENTS" badge="SIMULATED EXECUTION · NOT MT5" className="c12">
      {snapshot?.paper_events?.length ? <div className="data-list">{snapshot.paper_events.slice(0, 10).map(e =>
        <div className="data-row" key={e.id}><b>{e.event}</b><span>{e.details?.reason || e.details?.source || 'SIMULATED EVENT'}</span><em>{stamp(e.time)}</em></div>
      )}</div> : <NoFeed label="NO PAPER EXECUTION RECORDS · PAPER MODE DISABLED BY DEFAULT" />}
    </Panel>
  </div>;
}

function StatusTag({ state, label }) { return <span className={`pill ${state === 'good' ? 'g' : state === 'warn' ? 'a' : 'r'}`}>{label}</span>; }

export default function App() {
  const [snap, setSnap] = useState(null);
  const [apiError, setApiError] = useState('');
  const [simOn, setSimOn] = useState(false);
  const [selected, setSelected] = useState('');
  const [view, setView] = useState('GLOBAL');
  const [clock, setClock] = useState(new Date());
  const [playbooks, setPlaybooks] = useState([]);
  const [playbookError, setPlaybookError] = useState(false);
  const [authDialog, setAuthDialog] = useState(false);
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [authBusy, setAuthBusy] = useState(false);
  const [authMessage, setAuthMessage] = useState('');
  const [sessionSeq, setSessionSeq] = useState(0);
  const sim = useSim(simOn);

  useEffect(() => {
    const t = setInterval(() => setClock(new Date()), 1000);
    return () => clearInterval(t);
  }, []);
  useEffect(() => {
    let active = true;
    const controller = new AbortController();
    const poll = async () => {
      try {
        const data = await fetchCommandOverview({ signal: controller.signal, symbol: selected || undefined });
        if (!active) return;
        setSnap(data);
        setApiError('');
      } catch (err) {
        if (active && err?.code !== 'ERR_CANCELED') {
          if (err?.response?.status === 401 || err?.response?.status === 403) setSnap(null);
          setApiError(err?.response?.status === 403 || err?.response?.status === 401 ? 'LOGIN REQUIRED / USE RUST ADMIN SESSION' : 'BACKEND CONNECTION UNAVAILABLE');
        }
      }
    };
    poll();
    const timer = setInterval(poll, 8000);
    return () => { active = false; clearInterval(timer); controller.abort(); };
  }, [selected, sessionSeq]);
  useEffect(() => {
    if (view !== 'RESEARCH') return;
    let active = true;
    fetchPlaybooks().then(v => { if (active) { setPlaybooks(v?.results || []); setPlaybookError(false); } }).catch(() => { if (active) setPlaybookError(true); });
    return () => { active = false; };
  }, [view, sessionSeq]);

  const authenticateUser = async (event) => {
    event.preventDefault(); setAuthBusy(true); setAuthMessage('');
    try {
      await loginSession(username, password);
      setPassword(''); setAuthDialog(false); setSessionSeq(x => x + 1);
      setSimOn(false);
    } catch (error) { setAuthMessage(error?.response?.data?.error || 'Login failed.'); }
    finally { setAuthBusy(false); }
  };
  const signOut = async () => {
    try { await logoutSession(); } catch { /* fail closed in UI */ }
    setSnap(null); setSimOn(false); setSessionSeq(x => x + 1);
  };

  const tiles = simOn ? sim?.tiles || [] : snap?.symbols || [];
  const perf = simOn ? { net_profit: sim?.pnl?.net ?? null, closed_trades: sim?.pnl?.trades || 0, win_rate: sim?.pnl?.trades ? sim.pnl.wins / sim.pnl.trades * 100 : null, open_trades: 0, profit_factor: null, curve: (sim?.eq || []).map((x, i) => ({ timestamp: i, pnl: x - 100 })) } : snap?.performance || {};
  const equity = perf.curve?.map(x => x.pnl) || [];
  const priceHistory = snap?.price_series?.map(x => x.close).filter(x => x != null) || [];
  const liveCandles = snap?.candles?.length ? snap.candles : null;
  const currentSymbol = simOn ? 'BTCUSD' : snap?.selected_symbol || selected;
  const selectedMarket = tiles.find(t => t.symbol === currentSymbol) || tiles[0];
  const snapshotAsOf = snap?.as_of ? Math.max(0, Math.round((clock.getTime() - new Date(snap.as_of).getTime()) / 1000)) : null;
  const deep = snap?.agents?.deep, fast = snap?.agents?.fast;
  const marketHealthy = snap?.market_data_status === 'FRESH' && snapshotAsOf != null && snapshotAsOf < 40;
  const chartBadge = simOn ? 'SIMULATED CHART' : (liveCandles ? 'RECORDED M1 CANDLES' : priceHistory.length > 1 ? 'DB PRICE HISTORY' : 'NO FEED');
  return <div className="shell">
    <header className="top">
      <div className="brand"><span className="logo">S</span><div><b>SNAIL <i>×</i> QUANT</b><small>COMMAND CENTER · RESEARCH / EXECUTION</small></div></div>
      <nav className="nav-tabs">{['GLOBAL','INTELLIGENCE','RESEARCH','RISK','OPERATIONS'].map(v => <button type="button" className={view===v ? 'active' : ''} key={v} onClick={() => setView(v)}>{v}</button>)}</nav>
      <div className="pills">
        <StatusTag state={simOn ? 'warn' : 'good'} label={simOn ? 'DEMO VISUALS' : 'DB FEED'} />
        <StatusTag state={marketHealthy ? 'good' : 'bad'} label={marketHealthy ? 'DATA FRESH' : 'DATA UNVERIFIED'} />
        <StatusTag state={snap?.risk?.live_trading_enabled ? 'warn' : 'good'} label={snap?.risk?.live_trading_enabled ? 'LIVE ENABLED' : 'LIVE DISABLED'} />
        <button type="button" className="pill a toggle-sim" onClick={() => setSimOn(v => !v)}>{simOn ? 'VIEW LIVE DATA' : 'VIEW SIMULATION'}</button>
        <button type="button" className="pill g" onClick={() => setAuthDialog(true)}>SIGN IN</button>
        {snap && <button type="button" className="pill a" onClick={signOut}>SIGN OUT</button>}
      </div>
      <time>{clock.toLocaleTimeString([], { hour12: false })}<small>{Intl.DateTimeFormat().resolvedOptions().timeZone}</small></time>
    </header>
    <div className="status-bar"><span className={simOn ? 'a' : 'g'}>◈ {simOn ? 'SIMULATION · NOT REAL ACCOUNT' : view === 'OPERATIONS' ? 'AUTHENTICATED CONTROLS · DEMO ONLY' : 'READ ONLY · DB DATA'}</span><span>MARKETS {tiles.length}</span><span>{simOn ? 'SIMULATION' : `FEATURE READY ${(snap?.market_readiness || []).filter(r => r.feature_ready && r.fresh).length}/${tiles.length}`}</span><span>OPEN {fmt(perf.open_trades,0)}</span><span>AI FAST {simOn ? 'DEMO' : panelStatus(fast)}</span><span>RESEARCH {simOn ? 'DEMO' : panelStatus(deep)}</span><span>{apiError || `LAST SNAPSHOT ${snap?.as_of ? stamp(snap.as_of) : '—'}`}</span></div>
    {simOn && <div className="banner">SIMULATION MODE — synthetic prices, performance and research visuals for UI development only. No live trading or model intelligence is implied.</div>}
    {!simOn && apiError && <div className="banner error">{apiError}. Sign into the Rust backend to load authenticated command-center data.</div>}
    <div className="ticker">{tiles.length ? tiles.map(t => <span key={t.symbol} className="ticker-market"><b>{t.symbol}</b> {fmt(t.price, Number(t.price) > 500 ? 2 : 5)} <i className={modTone(t.regime)}>{t.regime?.replace('TRENDING_', 'TREND_') || 'UNKNOWN'}</i></span>) : <span>NO VERIFIED MARKET DATA</span>}</div>
    {view === 'INTELLIGENCE' ? (simOn ? <NoFeed label="SWITCH TO DATABASE VIEW FOR MARKET INTELLIGENCE" /> : <Intelligence key={sessionSeq} />) : view === 'OPERATIONS' ? (simOn ? <NoFeed label="SWITCH TO DATABASE VIEW TO ACCESS AUTHENTICATED CONTROLS" /> : <Operations key={sessionSeq} />) : view === 'RESEARCH' ? <ResearchView snapshot={snap} playbooks={playbooks} error={playbookError} /> : view === 'RISK' ? <RiskView snapshot={snap} /> : <main className="dashboard-grid">
      <Panel className="c7 ledger" tag="01 / LEDGER" title="ACCOUNT PERFORMANCE" badge={simOn ? 'UI SIMULATED' : 'PAPER ONLY'} tone="a">
        <div className="ledger-top"><strong className={`huge ${perf.net_profit == null ? '' : Number(perf.net_profit) < 0 ? 'r' : 'g'}`}>{money(perf.net_profit)}</strong><span className="ledger-capsule">{simOn ? 'UI SIMULATED' : 'INTERNAL PAPER ACCOUNT · NOT MT5'}</span></div>
        <div className="kpis"><div><small>CLOSED TRADES</small><b>{fmt(perf.closed_trades, 0)}</b></div><div><small>WIN RATE</small><b className="g">{perf.win_rate == null ? '—' : `${fmt(perf.win_rate, 1)}%`}</b></div><div><small>PROFIT FACTOR</small><b>{fmt(perf.profit_factor, 2)}</b></div><div><small>EXPECTANCY</small><b className="a">{money(perf.expectancy)}</b></div><div><small>OPEN POSITIONS</small><b>{fmt(perf.open_trades,0)}</b></div></div>
        <div className="metric-caption">CLOSED PAPER-TRADE PNL CURVE <span>{simOn ? 'UI SAMPLE SERIES' : 'PAPER SIMULATION ONLY'}</span></div>
        <div className="chart-zone">{equity.length > 1 ? <Lines series={[{d: equity, cls:'a', fill: true}]} /> : <NoFeed label="NO CLOSED PAPER-TRADE SERIES" />}</div>
        <div className="exposure-row"><span>PORTFOLIO EXPOSURE</span><strong>{simOn ? 'SIMULATED / N.A.' : (snap?.risk?.portfolio_exposure == null ? 'BROKER SNAPSHOT REQUIRED' : fmt(snap.risk.portfolio_exposure))}</strong><span className="g">{simOn ? 'DEMO' : 'READ ONLY'}</span></div>
      </Panel>
      <Panel className="c5 price-panel" tag={`02 / ${currentSymbol || 'MARKET'}`} title="PRICE STRUCTURE" badge={chartBadge} tone="a">
        <div className="current-quote"><b>{fmt(selectedMarket?.price, Number(selectedMarket?.price)>500?2:5)}</b><small>{selectedMarket?.regime || 'NO REGIME'}</small></div>
        <div className="price-layout"><div className="candle-plot"><PriceChart candles={simOn ? sim?.candles : liveCandles} line={simOn ? null : priceHistory} /></div>{simOn && <Ladder price={sim.candles.at(-1).c} t={sim.t} />}</div>
        <div className="chart-foot">{simOn ? 'SIMULATED CANDLES AND DEPTH' : 'RECORDED CLOSED M1 CANDLES · NO ORDER BOOK ASSUMED'}</div>
      </Panel>
      <Panel className="c12" tag="03 / CORE" title="DUAL AGENT BRIDGE" badge="DEEP RESEARCH → PLAYBOOK → FAST ADVISORY → RISK" tone="a"><BrainBridge deep={deep} fast={fast} simulation={simOn} mock={sim} intents={snap?.recent_decisions} /></Panel>
      <Panel className="c7" tag="04 / UNIVERSE" title="RESOLUTION GRID" badge={`${tiles.length} MARKETS · ${simOn ? 'SIM' : 'DATABASE'}`} tone="a"><Resolution tiles={tiles} selected={currentSymbol} setSelected={setSelected} simulation={simOn} readiness={snap?.market_readiness || []}/></Panel>
      <Panel className="c5" tag="05 / FILLS" title="FILL SURVIVAL" badge={simOn ? 'ILLUSTRATIVE CURVES' : 'EXECUTION DATA REQUIRED'} tone="a">{simOn ? <Lines min={0} max={1} series={[{d:Array.from({length:45},(_,i)=>Math.exp(-i/12)), cls:'g',fill:true},{d:Array.from({length:45},(_,i)=>Math.exp(-i/7)),cls:'r'}]} /> : <NoFeed label="FILL LATENCY HISTORY NOT INGESTED"/>}</Panel>
      <Panel className="c6" tag="06 / FLOW" title="ORDER FLOW AURORA" badge="TAPE PRESSURE" tone="a">{simOn ? <Aurora buy={sim.buy} sell={sim.sell}/> : <NoFeed label="NO VERIFIED ORDER-FLOW SOURCE" />}</Panel>
      <Panel className="c6" tag="07 / DEPTH" title="BOOK MEMBRANE" badge="PRESSURE FIELD" tone="a">{simOn ? <Membrane t={sim.t}/> : <NoFeed label="LEVEL-II / DEPTH DATA NOT CONNECTED" />}</Panel>
      <Panel className="c5" tag="08 / PHASE" title="COHERENCE VORTEX" badge="MODEL CONSENSUS" tone="a">{simOn ? <Vortex coh={sim.sol.conf}/> : <NoFeed label="NO CALIBRATED CONSENSUS METRIC"/>}</Panel>
      <Panel className="c7" tag="09 / RISK" title="RUIN CONE" badge="FORWARD MONTE CARLO" tone="a">{simOn ? <Cone paths={sim.cone}/> : <NoFeed label="AWAITING VERIFIED MONTE CARLO RESULTS" />}</Panel>
      <Panel className="c7" tag="10 / RESEARCH" title="ANALOG MATCHER" badge="SEEN THIS BEFORE" tone="a">{simOn ? <Analog past={sim.past} futures={sim.futures}/> : <NoFeed label="HISTORICAL ANALOGS NOT YET COMPUTED" />}</Panel>
      <Panel className="c5" tag="11 / BAYES" title="POSTERIOR EDGE" badge="P(EDGE)" tone="a">{simOn ? <Bayes conf={sim.sol.conf}/> : <NoFeed label="NO CALIBRATED MODEL POSTERIOR" />}</Panel>
    </main>}
    {authDialog && <div className="auth-overlay" role="presentation"><form className="auth-modal" onSubmit={authenticateUser}>
      <div className="auth-heading">SNAIL AI · OPERATOR LOGIN</div>
      <p>Sign in with the configured Snail AI administrator account to view authenticated market, research and trade records. This does not enable broker trading.</p>
      <label>USERNAME<input value={username} onChange={e => setUsername(e.target.value)} autoComplete="username" required /></label>
      <label>PASSWORD<input value={password} onChange={e => setPassword(e.target.value)} type="password" autoComplete="current-password" required /></label>
      {authMessage && <p className="r">{authMessage}</p>}
      <div className="auth-actions"><button type="button" onClick={() => setAuthDialog(false)}>CANCEL</button><button type="submit" disabled={authBusy}>{authBusy ? 'SIGNING IN...' : 'SIGN IN'}</button></div>
    </form></div>}
    <footer className="foot"><span>SNAIL AI · QUANT-BOT COMMAND CENTER</span><span>{simOn ? 'SIMULATED VISUALS / NO ORDERS' : 'PAPER / GUARDED DEMO · REAL MONEY UNAVAILABLE'}</span><span>{apiError || `API ${snap ? 'RESPONDING' : 'UNVERIFIED'}`}</span></footer>
  </div>;
}
