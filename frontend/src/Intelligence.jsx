import { useCallback, useEffect, useState } from 'react';
import { operationRead, operationWrite, getApiErrorMessage } from './services/api';
import { Panel, NoFeed } from './Panels';
import example from './marketData.example.json';

const frames = ['M1', 'M5', 'M15', 'H1', 'H4', 'D1'];
const when = ms => ms ? new Date(ms).toLocaleString() : '—';
const barTime = seconds => seconds ? when(seconds * 1000) : '—';
const pretty = v => JSON.stringify(v, null, 2);
const number = v => v == null ? 'Unknown' : Number(v).toLocaleString(undefined, { maximumSignificantDigits: 8 });
const laneKey = lane => `${lane.symbol}:${lane.timeframe}`;

export default function Intelligence() {
  const [data, setData] = useState(null);
  const [error, setError] = useState('');
  const [message, setMessage] = useState('');
  const [selected, setSelected] = useState('');
  const [config, setConfig] = useState(pretty(example));
  const [busy, setBusy] = useState(false);
  const [history, setHistory] = useState(null);
  const [replay, setReplay] = useState(null);
  const [alignedHistory, setAlignedHistory] = useState(null);
  const [alignedReplay, setAlignedReplay] = useState(null);
  const load = useCallback(async signal => {
    try { setData(await operationRead('/intelligence/', signal)); setError(''); }
    catch (e) { if (e.code !== 'ERR_CANCELED') { setData(null); setError(getApiErrorMessage(e)); } }
  }, []);
  useEffect(() => {
    const controller = new AbortController();
    const first = setTimeout(() => load(controller.signal), 0);
    const timer = setInterval(() => load(controller.signal), 10000);
    return () => { clearTimeout(first); clearInterval(timer); controller.abort(); };
  }, [load]);
  const lanes = data?.lanes || [];
  const lane = lanes.find(l => laneKey(l) === selected) || lanes[0];
  const snapshot = lane?.snapshot;
  const features = Object.entries(snapshot?.features || {});
  const aligned = data?.aligned_snapshots?.find(row => row.snapshot.symbol === lane?.symbol);
  async function captureAlignment() {
    if (!lane) return;
    setBusy(true); setError(''); setMessage(''); setAlignedReplay(null);
    try {
      const result = await operationWrite('/intelligence/aligned/', { symbol: lane.symbol });
      setMessage(`Aligned evidence saved for ${lane.symbol}: ${result.snapshot.readiness}. Required frames: ${result.snapshot.required_ready}/${result.snapshot.required_timeframes.length}.`);
      await load();
    } catch (e) { setError(getApiErrorMessage(e)); }
    finally { setBusy(false); }
  }
  async function inspectAlignment() {
    if (!lane) return;
    setBusy(true); setError('');
    try { setAlignedHistory(await operationRead(`/intelligence/aligned/?symbol=${encodeURIComponent(lane.symbol)}`)); }
    catch (e) { setError(getApiErrorMessage(e)); }
    finally { setBusy(false); }
  }
  async function replayAlignment(id) {
    setBusy(true); setError(''); setAlignedReplay(null);
    try { setAlignedReplay(await operationRead(`/intelligence/aligned/${encodeURIComponent(id)}/replay`)); }
    catch (e) { setError(getApiErrorMessage(e)); }
    finally { setBusy(false); }
  }
  async function save() {
    setBusy(true); setMessage('');
    try {
      const result = await operationWrite('/intelligence/config/', { expected_config_id: data?.config_id ?? null, config: JSON.parse(config) });
      setMessage(result.status === 'UNCHANGED' ? 'Configuration is already current.' : 'Data configuration saved. Start the read-only history worker to synchronize the configured markets.');
      setHistory(null); setReplay(null); setAlignedHistory(null); setAlignedReplay(null); await load();
    } catch (e) { setError(e instanceof SyntaxError ? 'Configuration JSON is invalid.' : getApiErrorMessage(e)); }
    finally { setBusy(false); }
  }
  async function inspectHistory() {
    if (!lane) return;
    setBusy(true); setError('');
    try { setHistory(await operationRead(`/intelligence/snapshots/?symbol=${encodeURIComponent(lane.symbol)}&timeframe=${lane.timeframe}`)); }
    catch (e) { setError(getApiErrorMessage(e)); }
    finally { setBusy(false); }
  }
  async function runReplay(id) {
    setBusy(true); setReplay(null); setError('');
    try { setReplay(await operationRead(`/intelligence/snapshots/${encodeURIComponent(id)}/replay`)); }
    catch (e) { setError(getApiErrorMessage(e)); }
    finally { setBusy(false); }
  }
  async function capture() {
    if (!lane) return;
    setBusy(true); setError(''); setMessage('');
    try {
      const r = await operationWrite('/intelligence/snapshots/', { symbol: lane.symbol, timeframe: lane.timeframe });
      setMessage(`Point-in-time snapshot saved: ${r.id.slice(0, 12)}. It contains only observations available at its cutoff.`);
      setHistory(null);
    } catch (e) { setError(getApiErrorMessage(e)); }
    finally { setBusy(false); }
  }
  function select(l) { setSelected(laneKey(l)); setHistory(null); setReplay(null); setAlignedHistory(null); setAlignedReplay(null); }
  return <main className="operations intelligence">
    <div className="op-heading"><div><small>MARKET INTELLIGENCE</small><h1>One market. Six perspectives.</h1><p>Closed candles, measurable features and reproducible evidence across your configured markets.</p></div><button disabled={busy} onClick={() => load()}>Refresh data</button></div>
    <p className="op-note">Native MT5 history is source-reported. These research views do not enable trading. The existing M1 strategy and its execution controls remain in Operations.</p>
    {error && <div className="op-alert danger" role="alert">{error}</div>}
    {message && <div className="op-alert" role="status">{message}</div>}
    <div className="op-facts">
      <div className="op-fact"><small>MARKETS</small><strong>{data?.config?.markets?.length ?? 0}</strong></div>
      <div className="op-fact"><small>CURRENT FEATURES</small><strong>{lanes.filter(l => l.feature_current).length} / {lanes.length}</strong></div>
      <div className="op-fact"><small>HISTORY COMPLETE</small><strong>{lanes.filter(l => l.history_complete).length} / {lanes.length}</strong></div>
      <div className="op-fact"><small>WORKER RESPONDING</small><strong>{lanes.filter(l => l.worker_fresh).length} / {lanes.length}</strong></div>
      <div className="op-fact"><small>FEATURE VERSION</small><strong>{data?.feature_version || '—'}</strong></div>
    </div>
    <Panel title="Timeframe alignment" tag="01 / UNIVERSE" badge="DATABASE OBSERVATIONS">
      <p className="op-note">Status checked: {when(data?.as_of_ms)}. “Current” means the latest expected closed bar and the 60-bar baseline history are available. Each feature has its own warmup. Capture aligned evidence below to evaluate all configured frames at one shared cutoff.</p>
      {lanes.length ? <div className="op-table-wrap"><table className="intelligence-matrix"><thead><tr><th>Market</th>{frames.map(tf => <th key={tf}>{tf}</th>)}</tr></thead><tbody>{data.config.markets.map(m => <tr key={m.symbol}><th>{m.symbol}<small>{m.broker_symbol}</small></th>{frames.map(tf => {
        const l = lanes.find(l => l.symbol === m.symbol && l.timeframe === tf);
        return <td key={tf}>{l ? <button className={`intelligence-cell ${laneKey(lane) === laneKey(l) ? 'selected' : ''}`} onClick={() => select(l)}><b className={l.feature_current ? 'g' : 'a'}>{l.feature_current ? 'CURRENT' : !l.current_build && l.snapshot ? 'BUILD CHANGED' : l.snapshot ? 'INCOMPLETE' : 'AWAITING DATA'}</b><span>{l.snapshot?.regime?.label || 'UNKNOWN'}</span><small>{l.snapshot?.bar_count ?? 0} bars · {l.history_complete ? 'Synced' : 'Recovery pending'}</small></button> : <small>Not configured</small>}</td>;
      })}</tr>)}</tbody></table></div> : <NoFeed label={data ? 'CONFIGURE MARKETS BELOW TO BEGIN' : 'MARKET INTELLIGENCE UNAVAILABLE · CHECK CONNECTION AND SIGN-IN'} />}
    </Panel>
    {lane && <>
      <div className="intelligence-selection"><h2>{lane.symbol} <span>{lane.timeframe}</span></h2><div className="op-actions"><button disabled={busy} onClick={capture}>Capture current snapshot</button><button disabled={busy} onClick={inspectHistory}>Saved snapshots</button><button disabled={busy || !lane.snapshot_id} onClick={() => runReplay(lane.snapshot_id)}>Replay latest</button></div></div>
      <Panel title={`${lane.symbol} aligned evidence`} tag="ALIGNMENT" badge={aligned ? (aligned.current ? aligned.snapshot.readiness : 'SAVED EVIDENCE · REFRESH REQUIRED') : 'NO CAPTURE'}>
        <div className="op-actions"><button disabled={busy} onClick={captureAlignment}>Capture all timeframes</button><button disabled={busy} onClick={inspectAlignment}>Alignment history</button><button disabled={busy || !aligned} onClick={() => replayAlignment(aligned.id)}>Replay aligned evidence</button></div>
        {aligned ? <>
          <p>Decision cutoff {when(aligned.snapshot.as_of_ms)} · Required frames ready {aligned.snapshot.required_ready}/{aligned.snapshot.required_timeframes.length} · {aligned.snapshot.setup_quality.replaceAll('_', ' ')}</p>
          <p className="op-note">{aligned.snapshot.uncertainty}</p>
          <div className="op-table-wrap"><table><thead><tr><th>Frame</th><th>Readiness</th><th>Trend</th><th>Momentum</th><th>Structure</th><th>Volatility</th></tr></thead><tbody>{aligned.snapshot.frames.map(f => <tr key={f.snapshot.timeframe}><th>{f.snapshot.timeframe}</th><td>{f.ready ? 'READY' : 'INCOMPLETE'}{f.required ? ' · required' : ' · optional'}</td><td>{f.trend_direction}</td><td>{f.momentum_state}</td><td>{f.structure_state}</td><td>{f.volatility_state}</td></tr>)}</tbody></table></div>
          <ul>{[...aligned.snapshot.reasons_for_abstention, ...aligned.snapshot.conflicting_evidence].map(reason => <li key={reason}>{reason}</li>)}</ul>
        </> : <NoFeed label="CAPTURE A COMMON CUTOFF TO REVIEW ALIGNED MARKET EVIDENCE" />}
        <p className="op-note">All configured frames are required by default, including EMA200 warmup. Readiness describes evidence completeness; it grants no order permission.</p>
        {alignedHistory && <div className="op-table-wrap"><table><thead><tr><th>Saved cutoff</th><th>Snapshot</th><th>Replay</th></tr></thead><tbody>{alignedHistory.results.map(row => <tr key={row.id}><td>{when(row.as_of_ms)}</td><td>{row.id.slice(0, 12)}</td><td><button disabled={busy} onClick={() => replayAlignment(row.id)}>Verify</button></td></tr>)}</tbody></table></div>}
        {alignedReplay && <div className="op-alert" role="status"><b>{alignedReplay.passed ? 'Aligned replay passed: frozen evidence reproduces exactly.' : 'Aligned replay mismatch: investigate this evidence.'}</b><details><summary>Frozen aligned evidence</summary><pre>{pretty(alignedReplay)}</pre></details></div>}
      </Panel>
      <div className="op-grid">
        <Panel title="Readiness and recovery" tag="02" badge={lane.feature_current ? 'CURRENT' : 'INCOMPLETE'}>
          <dl className="intelligence-facts"><dt>Expected latest open</dt><dd>{barTime(lane.expected_latest_open)}</dd><dt>Recorded latest open</dt><dd>{barTime(snapshot?.latest_closed_open)}</dd><dt>Initial history start</dt><dd>{barTime(lane.history_start)}</dd><dt>Recovery cursor</dt><dd>{lane.history_complete ? 'All expected history synchronized' : barTime(lane.next_recovery_open)}</dd><dt>Last synchronization attempt</dt><dd>{when(lane.last_attempt_ms)}</dd><dt>Worker</dt><dd className={lane.worker_fresh ? 'g' : 'a'}>{lane.worker_fresh ? 'Responding within 120 seconds' : 'No recent response'}</dd><dt>Snapshot cutoff</dt><dd>{when(snapshot?.as_of_ms)}</dd></dl>
          {lane.last_error && <p className="r">{lane.last_error}</p>}
          {lane.last_recovery_error && <p className="a">History retry {when(lane.recovery_retry_after_ms)} · {lane.recovery_failures} failed recovery attempts. Latest-bar collection continues independently.</p>}
          {!lane.feature_current && snapshot?.readiness === 'READY' && <p className="a">Saved features were ready at their cutoff. The current bar or build has changed.</p>}
          <ul>{snapshot?.blockers?.map(b => <li key={b}>{b}</li>)}</ul>
          {snapshot?.missing_expected?.length > 0 && <details><summary>{snapshot.missing_expected.length} missing bars in the feature window</summary><ul>{snapshot.missing_expected.map(t => <li key={t}>{barTime(t)}</li>)}</ul></details>}
        </Panel>
        <Panel title="Market regime evidence" tag="03" badge={snapshot?.regime?.label || 'UNKNOWN'}>
          {snapshot ? <><dl className="intelligence-facts">{Object.entries(snapshot.regime.votes).map(([name, vote]) => <div className="intelligence-fact-pair" key={name}><dt>{name.replaceAll('_', ' ')}</dt><dd>{vote}</dd></div>)}</dl><p className="op-note">{snapshot.regime.rule}</p><small>{snapshot.regime.version}</small></> : <NoFeed label="REGIME REQUIRES CLOSED-BAR HISTORY" />}
        </Panel>
        <Panel title="Versioned features" tag="04" badge={snapshot?.feature_version || 'NOT COMPUTED'}>
          {features.length ? <div className="op-table-wrap"><table><thead><tr><th>Feature / family</th><th>Value</th><th>Unit</th><th>Readiness / bars</th></tr></thead><tbody>{features.map(([name, f]) => <tr key={name}><td title={`${f.version || snapshot.feature_version} · inputs: ${(f.required_inputs || []).join(', ')}`}>{name.replaceAll('_', ' ')}<small>{f.family.replaceAll('_', ' ')}</small></td><td>{number(f.value)}</td><td>{f.unit}</td><td>{f.validity || 'NOT RECORDED'} · {f.available_bars ?? '—'}/{f.warmup_bars ?? '—'}</td></tr>)}</tbody></table></div> : <NoFeed label="FEATURES WAIT FOR COMPLETE HISTORY" />}
          <p className="op-note">Spread features use the broker-reported candle spread. Live executable quotes, order-book depth, actual slippage and fill probability are not inferred from candles.</p>
        </Panel>
        <Panel title="Strategy evidence" tag="05" badge="NO EXECUTION AUTHORITY">
          {snapshot?.strategies?.map(model => <article className="intelligence-model" key={model.model_id}><small>{model.role} · {model.version}</small><h3>{model.model_id} <span className="a">{model.action}</span></h3><p>{model.reason}</p>{model.baseline_assessment && <p className="op-note">Reference playbook: {model.baseline_assessment.playbook_version} · rule score: {number(model.baseline_assessment.quant_score)} / 100</p>}</article>)}
          {!snapshot && <NoFeed label="NO STRATEGY EVIDENCE YET" />}
          <p className="op-note">The baseline reference uses the original M1 formula with default rules. It is separate from an activated playbook. Channel breakout is a research-only candidate, without a validated performance claim.</p>
        </Panel>
      </div>
    </>}
    {(history || replay) && <Panel title="Point-in-time evidence" tag="06 / REPLAY" badge={replay ? (replay.passed ? 'EXACT REPLAY PASSED' : 'REPLAY MISMATCH') : 'IMMUTABLE SNAPSHOTS'}>
      {replay && <div className="op-alert" role="status"><b>{replay.passed ? 'Stored inputs reproduce the recorded result exactly.' : 'Replay mismatch — investigate before relying on this evidence.'}</b><p>{replay.snapshot.symbol} {replay.snapshot.timeframe} · cutoff {when(replay.snapshot.as_of_ms)} · knowledge sequence {replay.snapshot.knowledge_sequence}</p><details><summary>Frozen input, output and build evidence</summary><pre>{pretty(replay)}</pre></details></div>}
      {history && <div className="op-table-wrap"><table><thead><tr><th>Snapshot</th><th>Cutoff</th><th>Knowledge sequence</th><th>Replay</th></tr></thead><tbody>{history.results.map(row => <tr key={row.id}><td title={row.id}>{row.id.slice(0, 12)}</td><td>{when(row.as_of_ms)}</td><td>{row.knowledge_sequence}</td><td><button disabled={busy} onClick={() => runReplay(row.id)}>Verify</button></td></tr>)}</tbody></table></div>}
    </Panel>}
    <Panel title="Market data configuration" tag="07 / SETUP" badge="VERSIONED CONTRACT">
      <details open={!data?.configured}><summary>{data?.configured ? `Current source: ${data.config.source_id}` : 'Set up markets and timeframes'}</summary>
        <p className="op-note">The example is not a verified broker calendar. Set the actual symbol aliases, point sizes, UTC sessions, holidays and bar offsets. Weekly windows count minutes from Monday 00:00. A changed configuration starts a new dataset generation; previous history and snapshots remain available for audit.</p>
        <label className="op-field">Market data contract<textarea rows={16} spellCheck="false" value={config} onChange={e => setConfig(e.target.value)} /></label>
        <div className="op-actions"><button disabled={busy || !data} onClick={save}>Save data configuration</button><button disabled={!data?.config || busy} onClick={() => setConfig(pretty(data.config))}>Load current configuration</button></div>
        <p className="op-note">Then run the included Windows MT5 history worker. It downloads and retries every configured market/timeframe automatically. No AI API credits are needed for this milestone.</p>
      </details>
    </Panel>
  </main>;
}
