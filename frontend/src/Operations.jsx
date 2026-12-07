import { useCallback, useEffect, useState } from 'react';
import { operationRead, operationWrite, getApiErrorMessage } from './services/api';
import { Panel, NoFeed } from './Panels';
import planExample from './researchPlan.example.json';

const pretty = value => JSON.stringify(value, null, 2);
const when = value => value ? new Date(value).toLocaleString() : '—';
const paperExample = { initial_equity: 10000, risk_percent: 0.25, max_open_risk_percent: 1, min_net_rr: 1.5, max_positions: 1, execution_mode: 'FORWARD_TICK', max_drawdown_percent: 5, execution_policy: { stop_atr: 1.5, target_r: 2.4, roundtrip_commission_per_lot: 0, adverse_slippage_ticks: 0, financing_per_lot_day: 0, latency_ms: 0, max_holding_ms: 0 } };
const policyExample = { daily_loss_percent: 1, weekly_loss_percent: 3, max_group_risk_percent: 1, max_spread_atr: 0.25, symbols: { EURUSD: { risk_group: 'USD', windows: [{ start_minute: 0, end_minute: 7080 }, { start_minute: 9960, end_minute: 10080 }], closures: [] } } };
function JsonField({ label, value, onChange, rows = 12 }) { return <label className="op-field">{label}<textarea spellCheck="false" rows={rows} value={value} onChange={e => onChange(e.target.value)} /></label>; }
function Fact({ label, value, tone = '' }) { return <div className="op-fact"><small>{label}</small><strong className={tone}>{value ?? '—'}</strong></div>; }

export default function Operations() {
  const [data, setData] = useState(null);
  const [error, setError] = useState('');
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);
  const [reason, setReason] = useState('');
  const [paper, setPaper] = useState(pretty(paperExample));
  const [policy, setPolicy] = useState(pretty(policyExample));
  const [plan, setPlan] = useState(pretty(planExample));
  const [bars, setBars] = useState(null);
  const [fileName, setFileName] = useState('');
  const [report, setReport] = useState(null);
  const [demo, setDemo] = useState({ account_login: '', server: '', currency: 'USD', executor_id: 'mt5-demo-1', risk_percent: 0.25, daily_loss_percent: 1, weekly_loss_percent: 3, max_drawdown_percent: 5, acknowledge_demo_only: false });
  const load = useCallback(async (signal) => {
    try {
      const [system, paper, ops, demo, jobs, specs] = await Promise.all([
        operationRead('/system/', signal), operationRead('/paper/status/', signal), operationRead('/operations/', signal),
        operationRead('/demo/', signal), operationRead('/research/jobs/', signal), operationRead('/broker/specs/', signal),
      ]);
      setData({ system, paper, ops, demo, jobs, specs, at: Date.now() }); setError('');
    } catch (e) {
      if (e.code !== 'ERR_CANCELED') { setError(getApiErrorMessage(e)); setData(null); }
    }
  }, []);
  useEffect(() => {
    const controller = new AbortController();
    const first = setTimeout(() => load(controller.signal), 0);
    const timer = setInterval(() => load(controller.signal), 5000);
    return () => { clearTimeout(first); clearInterval(timer); controller.abort(); };
  }, [load]);
  async function act(path, body) {
    setBusy(true); setMessage(''); setError('');
    try { const r = await operationWrite(path, body); setMessage(r.status || 'Saved. Status is refreshing.'); await load(); }
    catch (e) { setError(getApiErrorMessage(e)); }
    finally { setBusy(false); }
  }
  function jsonAction(path, text) {
    try { act(path, JSON.parse(text)); } catch { setError('The configuration is not valid JSON. Check commas and field names.'); }
  }
  async function importBars(event) {
    const file = event.target.files?.[0]; if (!file) return;
    try {
      if (file.size > 14 * 1024 * 1024) throw new Error('Use a dataset smaller than 14 MB.');
      const text = await file.text();
      const rows = text.trim().startsWith('[') ? JSON.parse(text) : text.trim().split(/\r?\n/).map(line => JSON.parse(line));
      if (!Array.isArray(rows) || !rows.length || rows.length > 100000) throw new Error('Use 1–100,000 candle records.');
      setBars(rows); setFileName(`${file.name} · ${rows.length.toLocaleString()} candles`); setError('');
    } catch (e) { setBars(null); setFileName(''); setError(e.message); }
  }
  async function inspect(id) {
    setBusy(true);
    try { setReport(await operationRead(`/research/jobs/${id}`)); }
    catch (e) { setError(getApiErrorMessage(e)); }
    finally { setBusy(false); }
  }
  function researchAction(schedule = false) {
    try {
      const parsed = JSON.parse(plan);
      act(schedule ? '/research/schedule/' : '/research/jobs/', schedule ? { plan: parsed, every_seconds: 86400 } : { plan: parsed, bars });
    } catch { setError('Research plan JSON is invalid.'); }
  }
  const disabled = busy || !data;
  const autonomy = data?.system?.autonomy;
  const interlocked = !autonomy || !!autonomy.entry_blocker;
  const account = data?.paper?.account;
  const gates = data?.system?.release_gates;
  const mandate = data?.demo?.mandate;
  const selected = report?.report;
  const events = data?.ops?.events || [];
  return <main className="operations">
    <div className="op-heading"><div><small>V1.1 · OPERATIONS</small><h1>Control, verify, recover.</h1><p>Forward paper trading and guarded MT5 demo execution. Real-money trading is unavailable.</p></div>
      <button type="button" className="op-stop" disabled={disabled} onClick={() => act('/operations/stop/', { reason: reason || 'Operator requested emergency stop from dashboard' })}>STOP NEW ENTRIES</button>
    </div>
    <p className="op-note">Stop prevents new entries. Existing positions and already dispatched requests need broker review; no flatten order is sent.</p>
    {error && <div className="op-alert danger" role="alert">{error}</div>}
    {message && <div className="op-alert" role="status">{message}</div>}
    <div className="op-facts">
      <Fact label="ENTRY INTERLOCK" value={autonomy?.entry_blocker || autonomy?.state} tone={interlocked ? 'r' : 'g'} />
      <Fact label="PAPER" value={!account ? 'NOT CONFIGURED' : account.halted ? 'HALTED' : account.enabled ? 'RUNNING' : 'PAUSED'} tone={account?.halted ? 'r' : 'a'} />
      <Fact label="MT5 DEMO" value={!mandate ? 'NOT CONFIGURED' : mandate.halt_reason ? 'HALTED' : mandate.enabled ? 'ENABLED' : 'PAUSED'} tone="a" />
      <Fact label="RESEARCH" value={gates?.current_research_activated ? 'ACTIVE · CURRENT BUILD' : 'NO QUALIFIED ACTIVE POLICY'} />
      <Fact label="UNKNOWN ORDERS" value={gates?.unresolved_unknown_orders} tone={gates?.unresolved_unknown_orders ? 'r' : 'g'} />
      <Fact label="REAL-MONEY TRADING" value="UNAVAILABLE" tone="g" />
    </div>
    <label className="op-field op-review">Review / incident note<input value={reason} minLength={10} maxLength={1000} onChange={e => setReason(e.target.value)} placeholder="Record what you checked before enabling or recovering (10+ characters)." /></label>
    {autonomy?.global_stop?.halted && <div className="op-alert" role="status">
      <b>Global stop is latched</b><p>{autonomy.global_stop.reason}</p>
      <p>Reconcile exposure and review the cause. Clearing this stop preserves loss history and leaves both accounts paused.</p>
      <button disabled={disabled || reason.trim().length < 10 || !!autonomy.supervisor_blocker} onClick={() => act('/autonomy/recover/', { reason, expected_revision: autonomy.global_stop.revision })}>Clear reviewed global stop</button>
    </div>}
    <div className="op-grid">
      <Panel title="Paper account" tag="01" badge="SIMULATED FUNDS">
        <p className="op-note">{account?.halt_reason || 'Fresh market quotes drive entries and exits. The account ledger remains separate from broker balances.'}</p>
        <div className="op-actions">
          <button disabled={disabled || interlocked || !account || account.halted} onClick={() => act('/paper/enable/', { enabled: true })}>Enable paper</button>
          <button disabled={disabled || !account} onClick={() => act('/paper/enable/', { enabled: false })}>Pause paper</button>
          <button disabled={disabled || !account || reason.length < 10} onClick={() => act('/paper/recover/', { acknowledgement: reason })}>Review recovery</button>
        </div>
        <details><summary>Create a paused paper account</summary><p className="op-note">Creation is once per ledger. Match your intended capital and actual broker costs; example costs are zero and are not verified.</p><JsonField label="Account and modeled execution costs" value={paper} onChange={setPaper} /><button disabled={disabled || !!account} onClick={() => jsonAction('/paper/setup/', paper)}>Create paused account</button></details>
        <details><summary>Fresh broker symbol specifications</summary>{data?.specs?.results?.length ? data.specs.results.map(spec => <div key={spec.symbol} className="op-spec"><b>{spec.symbol}</b><pre>{pretty(spec)}</pre><button disabled={disabled || account?.enabled} onClick={() => act('/paper/symbols/', spec)}>Use these specifications</button></div>) : <p>No fresh broker specifications. Start one data bridge first.</p>}</details>
        <details><summary>Paper accounting details</summary><pre>{pretty(data?.paper)}</pre></details>
      </Panel>
      <Panel title="Sessions and risk" tag="02" badge="EXPLICIT MANDATE">
        <p className="op-note">Set the broker's actual trading hours and holidays. Weekly windows use UTC minutes from Monday 00:00 (0–10080); closures use UTC epoch milliseconds. Pause and resolve exposure before changing this policy.</p>
        <JsonField label="Operating policy — editable example" value={policy} onChange={setPolicy} />
        <div className="op-actions"><button disabled={disabled} onClick={() => jsonAction('/operations/policy/', policy)}>Save operating policy</button><button disabled={!data?.ops?.policy} onClick={() => setPolicy(pretty(data.ops.policy))}>Load saved policy</button></div>
      </Panel>
      <Panel title="Research and evaluation" tag="03" badge="NO AUTOMATIC PROMOTION">
        <p className="op-note">Upload timestamped M1 candles and review the plan. The example is SYNTHETIC and cannot qualify. Broker-reported data must be labeled accurately; its provenance is operator-reported.</p>
        <label className="op-field">Historical candles (.ndjson or JSON array)<input type="file" accept=".ndjson,.json,.jsonl" onChange={importBars} /></label><small>{fileName || 'No dataset selected'}</small>
        <details><summary>Candidate configurations and evaluation plan</summary><JsonField label="Research plan" value={plan} onChange={setPlan} rows={18} /></details>
        <div className="op-actions"><button disabled={disabled || !bars} onClick={() => researchAction()}>Run evaluation</button><button disabled={disabled} onClick={() => researchAction(true)}>Schedule daily recorded-data evaluation</button><button disabled={disabled} onClick={() => act('/research/schedule/disable/', {})}>Disable schedule</button></div>
        {data?.system?.schedule && <p className="op-note">Schedule {data.system.schedule.enabled ? 'ON' : 'OFF'} · next {when(data.system.schedule.next_run_ms)}{data.system.schedule.last_error ? ` · ${data.system.schedule.last_error}` : ''}</p>}
        <div className="op-table-wrap"><table><thead><tr><th>Job</th><th>Status</th><th>Created</th><th>Report</th></tr></thead><tbody>{data?.jobs?.results?.map(job => <tr key={job.id}><td title={job.id}>{job.id.slice(0, 10)}</td><td>{job.status}<small className="r">{job.error}</small></td><td>{when(job.created_at_ms)}</td><td><button disabled={busy} onClick={() => inspect(job.id)}>Inspect</button></td></tr>)}</tbody></table></div>
        {!data?.jobs?.results?.length && <NoFeed label="NO EVALUATION JOBS" />}
      </Panel>
      <Panel title="Evidence review" tag="04" badge={selected?.paper_candidate_qualified ? 'QUALIFIED FOR REVIEW' : 'EVIDENCE REQUIRED'}>
        {report ? <><p>Job <code>{report.id.slice(0, 12)}</code> · {report.status}</p><p className="r">{report.error}</p>{selected && <>
          <div className="op-facts compact"><Fact label="HOLDOUT NET PNL" value={selected.holdout?.realized_pnl?.toFixed(2)} /><Fact label="CLOSED TRADES" value={selected.holdout?.closed_trades} /><Fact label="INDEPENDENT DAYS" value={selected.independent_days} /><Fact label="STRESSED NET PNL" value={selected.stressed_holdout?.realized_pnl?.toFixed(2)} /></div>
          <p className="op-note">Replay causality: {selected.causality ? (selected.causality.passed ? 'SAMPLED CHECK PASSED' : 'FAILED') : 'NOT TESTED'} · {selected.causality?.cutoffs?.length ?? 0} cutoffs · {selected.causality?.closed_trades_compared ?? 0} closed trades compared. This does not test every source of bias.</p>
          <ul>{selected.rejection_reasons?.map(r => <li key={r}>{r}</li>)}</ul><p className="op-note">Passing these gates is limited research evidence, not proof of future profitability. Activation keeps paper trading paused.</p>
          <button disabled={disabled || !selected.paper_candidate_qualified || report.engine_hash !== data?.system?.engine_hash || reason.length < 10} onClick={() => act('/research/activate/', { job_id: report.id, acknowledge_paper_only: true, reason })}>Activate reviewed candidate for paper</button>
          <details><summary>Complete report and limitations</summary><pre>{pretty(report)}</pre></details>
        </>}</> : <NoFeed label="INSPECT A RESEARCH JOB TO REVIEW ITS EVIDENCE" />}
      </Panel>
      <Panel title="MT5 demo execution" tag="05" badge="DEMO ONLY · DEFAULT OFF">
        <p className="op-note">One dedicated demo account, one sidecar and one unresolved order at a time. Native broker SL/TP; request/instant execution only. Windows/MT5 acceptance testing remains required.</p>
        {mandate?.halt_reason && <p className="r">{mandate.halt_reason}</p>}
        <div className="op-actions"><button disabled={disabled || interlocked || !mandate || !!mandate.halt_reason || reason.length < 10} onClick={() => act('/demo/control/', { enabled: true, reason })}>Enable demo entries</button><button disabled={disabled || !mandate || reason.length < 10} onClick={() => act('/demo/control/', { enabled: false, reason })}>Pause demo</button><button disabled={disabled || !mandate || reason.length < 10} onClick={() => act('/demo/recover/', { reason })}>Review demo recovery</button></div>
        <details><summary>Bind a paused demo account</summary><p className="op-note">Requires qualified active research, matching capital/specifications and a fresh flat DEMO account. The identity and risk limits are immutable.</p>
          <div className="op-form-grid">{['account_login','server','currency','executor_id'].map(key => <label key={key} className="op-field">{key.replaceAll('_',' ')}<input value={demo[key]} onChange={e => setDemo(d => ({ ...d, [key]: e.target.value }))} /></label>)}
          {['risk_percent','daily_loss_percent','weekly_loss_percent','max_drawdown_percent'].map(key => <label key={key} className="op-field">{key.replaceAll('_',' ')}<input type="number" min="0.01" step="0.01" value={demo[key]} onChange={e => setDemo(d => ({ ...d, [key]: Number(e.target.value) }))} /></label>)}</div>
          <label className="op-checkbox"><input type="checkbox" checked={demo.acknowledge_demo_only} onChange={e => setDemo(d => ({ ...d, acknowledge_demo_only: e.target.checked }))} />I confirm this is the dedicated demo account.</label>
          <button disabled={disabled || !!mandate || !demo.acknowledge_demo_only} onClick={() => act('/demo/setup/', demo)}>Bind account · leave paused</button>
        </details>
      </Panel>
      <Panel title="Order reconciliation" tag="06" badge="DEALS ARE FILL EVIDENCE">
        <div className="op-table-wrap"><table><thead><tr><th>ID / symbol</th><th>Status</th><th>In / out lots</th><th>Realized PNL</th></tr></thead><tbody>{data?.demo?.commands?.map(c => <tr key={c.id}><td>#{c.id} {c.request?.symbol}<small>{c.detail}</small></td><td>{c.status}</td><td>{c.entered_volume} / {c.exited_volume}</td><td>{c.realized_pnl?.toFixed(2)}</td></tr>)}</tbody></table></div>
        {!data?.demo?.commands?.length && <NoFeed label="NO DEMO COMMANDS" />}
        <p className="op-note">UNKNOWN blocks further sending. Keep reconciliation running; do not resend the request or erase the journal.</p>
      </Panel>
      <Panel title="Service and audit" tag="07" badge="DURABLE RECORDS" className="op-wide">
        <p className="op-note">Build {data?.system?.version || '—'} · heartbeat age {data?.system?.service?.heartbeat_age_ms ?? '—'} ms · refreshed {when(data?.at)}</p>
        <label className="op-field">Build fingerprint for the local adapter<input readOnly value={data?.system?.engine_hash || ''} onFocus={e => e.target.select()} /></label>
        <div className="op-table-wrap"><table><thead><tr><th>Time</th><th>Event</th><th>Detail</th></tr></thead><tbody>{events.map((e, i) => <tr key={e.id ?? i}><td>{when(e.time_ms)}</td><td>{e.type}</td><td className="op-detail">{pretty(e.details)}</td></tr>)}</tbody></table></div>
        {!events.length && <NoFeed label="NO OPERATION EVENTS" />}
      </Panel>
    </div>
  </main>;
}
