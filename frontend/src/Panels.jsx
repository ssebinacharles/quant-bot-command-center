const W = 300, H = 100;
import { fmt } from './format';

export const NoFeed = ({ label = 'NO FEED' }) => <div className="nofeed">{label}</div>;

export const Panel = ({ title, tag, badge, tone = '', className = '', children }) => (
  <section className={`panel ${className}`}>
    <header><b>{tag && <i>{tag}</i>}{title}</b>{badge && <em className={tone}>{badge}</em>}</header>
    <div className="body">{children}</div>
  </section>
);

const Svg = ({ children, box = `0 0 ${W} ${H}` }) => <svg viewBox={box} preserveAspectRatio="none">{children}</svg>;
const range = (a) => [Math.min(...a), Math.max(...a)];
const yOf = (lo, hi) => (v) => H - 4 - ((v - lo) / (hi - lo || 1)) * (H - 8);
const d = (arr, f, x0 = 0, w = W) => arr.map((v, i) => `${i ? 'L' : 'M'}${(x0 + (i / (arr.length - 1)) * w).toFixed(1)} ${f(v).toFixed(1)}`).join('');

// series: [{ d: number[], cls, x0, w, fill }]
export function Lines({ series, min, max }) {
  const [lo, hi] = range(series.flatMap((s) => s.d));
  const f = yOf(min ?? lo, max ?? hi);
  return (
    <Svg>
      {[25, 50, 75].map((y) => <line key={y} x1="0" x2={W} y1={y} y2={y} className="grid" />)}
      {series.map((s, i) => {
        const p = d(s.d, f, s.x0, s.w);
        return <path key={i} d={s.fill ? `${p}L${(s.x0 ?? 0) + (s.w ?? W)} ${H}L${s.x0 ?? 0} ${H}Z` : p} className={`ln ${s.cls}${s.fill ? ' area' : ''}`} />;
      })}
    </Svg>
  );
}

export function PriceChart({ candles, line }) {
  if (!candles && !(line && line.length > 1)) return <NoFeed label="WAITING FOR MARKET SNAPSHOTS" />;
  if (!candles) return <Lines series={[{ d: line, cls: 'g' }]} />;
  const f = yOf(...range(candles.flatMap((c) => [c.h, c.l])));
  return (
    <Svg>
      {candles.map((c, i) => {
        const x = (i / candles.length) * W + 0.6;
        return (
          <g key={i} className={c.c >= c.o ? 'g' : 'r'}>
            <line x1={x + 1.7} x2={x + 1.7} y1={f(c.h)} y2={f(c.l)} />
            <rect x={x} width="3.4" y={f(Math.max(c.o, c.c))} height={Math.max(Math.abs(f(c.o) - f(c.c)), 0.6)} />
          </g>
        );
      })}
    </Svg>
  );
}

export function Aurora({ buy, sell }) {
  const m = Math.max(...buy, ...sell, 1), n = buy.length;
  const a = (arr, s) => `M0 50${arr.map((v, i) => `L${((i / (n - 1)) * W).toFixed(1)} ${(50 - s * (v / m) * 46).toFixed(1)}`).join('')}L${W} 50Z`;
  return <Svg><path d={a(buy, 1)} className="fill g" /><path d={a(sell, -1)} className="fill r" /><line x1="0" x2={W} y1="50" y2="50" className="grid" /></Svg>;
}

export function Membrane({ t }) {
  return (
    <Svg>
      {Array.from({ length: 14 }, (_, i) => {
        const pts = Array.from({ length: 40 }, (_, j) => 20 + i * 5.2 - (Math.sin(j * 0.35 + t * 0.6 + i * 0.45) + Math.sin(j * 0.9 - t)) * (5 + i * 0.4));
        return <path key={i} className={`ln ${i % 3 ? 'g' : 'r'}`} style={{ opacity: 0.3 + i * 0.05 }} d={pts.map((y, j) => `${j ? 'L' : 'M'}${((j / 39) * W).toFixed(1)} ${y.toFixed(1)}`).join('')} />;
      })}
    </Svg>
  );
}

export function Vortex({ coh }) {
  return (
    <svg viewBox="-50 -50 100 100" className="vortex">
      {[16, 24, 32, 40, 47].map((r, i) => <circle key={r} r={r} className="ring" strokeDasharray={`${3 + i} ${2 + i}`} style={{ animationDuration: `${8 + i * 5}s`, animationDirection: i % 2 ? 'reverse' : 'normal' }} />)}
      <circle r="11" className="core" strokeDasharray={`${coh * 0.69} 69.1`} transform="rotate(-90)" />
      <text y="3" textAnchor="middle">{Math.round(coh)}%</text>
    </svg>
  );
}

export function Cone({ paths }) {
  return <Lines min={-45} max={45} series={paths.map((p) => ({ d: p, cls: p.at(-1) >= 0 ? 'g thin' : 'r thin' }))} />;
}

export function Analog({ past, futures }) {
  return <Lines series={[{ d: past, cls: 'w', x0: 0, w: 200 }, ...futures.map((f, i) => ({ d: f, cls: i === 1 ? 'g' : 'a', x0: 200, w: 100 }))]} />;
}

export function Bayes({ conf }) {
  const pdf = (m, s) => Array.from({ length: 60 }, (_, i) => Math.exp(-((i / 59 - m) ** 2) / (2 * s * s)));
  return <Lines min={0} max={1} series={[{ d: pdf(0.5, 0.18), cls: 'w', fill: true }, { d: pdf(conf / 100, 0.08), cls: 'g', fill: true }]} />;
}

export function Ladder({ price, t }) {
  const row = (side, i) => ({ side, p: price + (side === 'a' ? 1 : -1) * (i + 1) * 0.5, q: 100 + 80 * Math.abs(Math.sin(t * 0.7 + i + (side === 'a' ? 0 : 2))) });
  const rows = [...[4, 3, 2, 1, 0].map((i) => row('a', i)), ...[0, 1, 2, 3, 4].map((i) => row('b', i))];
  return (
    <div className="ladder">
      {rows.map((x, i) => <div key={i} className={x.side === 'a' ? 'r' : 'g'}><span>{fmt(x.p, 1)}</span><span>{Math.round(x.q)}</span><i style={{ width: `${x.q / 2.2}%` }} /></div>)}
    </div>
  );
}

export function Tiles({ tiles }) {
  if (!tiles?.length) return <NoFeed label="WAITING FOR MARKET SNAPSHOTS" />;
  return (
    <div className="tiles">
      {tiles.slice(0, 8).map((x) => (
        <div key={x.symbol} className={`tile ${x.regime === 'TREND_DOWN' ? 'r' : x.regime === 'TREND_UP' || x.regime === 'BULL_CLIMAX' ? 'g' : 'a'}`}>
          <small>{x.symbol}</small><b>{fmt(x.price, x.price > 500 ? 1 : 5)}</b><small>{x.regime || 'UNKNOWN'} · RSI {fmt(x.rsi, 0)}</small>
        </div>
      ))}
    </div>
  );
}

// The core of the system: SOL (strategist) -> intent queue -> CELEBRUS (executor)
export function AgentBridge({ names, sol, cel, intents }) {
  if (!sol && !cel) return <NoFeed label="AGENT LINK OFFLINE — /agents/status/ not reporting" />;
  return (
    <div className="bridge">
      <div className="agent sol">
        <h4>{names.sol}<small>STRATEGIST · LEARNS THE MARKET · ISSUES ORDERS</small></h4>
        <dl><dt>THESIS</dt><dd>{sol?.thesis ?? '—'}</dd><dt>REGIME</dt><dd>{sol?.regime ?? '—'}</dd><dt>CONFIDENCE</dt><dd className="g">{fmt(sol?.conf, 0)}%</dd><dt>ORDERS ISSUED</dt><dd>{fmt(sol?.issued, 0)}</dd></dl>
      </div>
      <div className="wire"><span>INTENT QUEUE</span><b>{fmt(cel?.queue, 0)}</b><i /></div>
      <div className="agent cel">
        <h4>{names.exec}<small>EXECUTOR · FAST-INTERVAL FILLS</small></h4>
        <dl><dt>TICK</dt><dd>{fmt(cel?.tick, 0)} ms</dd><dt>EXEC LATENCY</dt><dd className="a">{fmt(cel?.lat, 0)} ms</dd><dt>FILLS</dt><dd>{fmt(cel?.fills, 0)}</dd><dt>SLIPPAGE</dt><dd>{fmt(cel?.slip, 2)} pip</dd></dl>
      </div>
      <ul className="intents">
        {(intents ?? []).map((x) => <li key={x.id} className={x.side === 'BUY' ? 'g' : 'r'}><b>{x.side}</b> {x.lots} {x.sym}<span>{x.ok ? `FILLED ${x.ms}ms` : 'REJECTED'}</span></li>)}
        {!intents?.length && <li>NO INTENTS YET</li>}
      </ul>
    </div>
  );
}


