import { useEffect, useState } from 'react';

// SIMULATED FEED — layout preview only. Never mixed with live backend data.
const r = (a = 1) => (Math.random() - 0.5) * a;
const walk = (n, s, v = 0) => Array.from({ length: n }, () => (v += r(s)));
const pick = (a) => a[Math.floor(Math.random() * a.length)];
const SYMS = [['EURUSD', 1.0842], ['GBPUSD', 1.2731], ['XAUUSDm', 2634.2], ['US30', 42180], ['USDJPY', 151.62], ['NAS100', 20310], ['BTCUSD', 64788], ['USOIL', 71.4]];
const REG = ['TREND_UP', 'TREND_DOWN', 'RANGE', 'BULL_CLIMAX'];

function fresh() {
  const past = walk(64, 8);
  return { cone: Array.from({ length: 36 }, () => walk(40, 6)), past, futures: [0, 1, 2].map(() => walk(26, 6, past.at(-1))) };
}

function init() {
  let p = 64788;
  const candles = Array.from({ length: 60 }, () => { const o = p; p += r(70); return { o, c: p, h: Math.max(o, p) + Math.random() * 25, l: Math.min(o, p) - Math.random() * 25 }; });
  return {
    t: 0, candles, ...fresh(),
    buy: walk(90, 1, 4).map(Math.abs), sell: walk(90, 1, 4).map(Math.abs),
    eq: walk(80, 6, 100).map((v, i) => v + i * 2),
    tiles: SYMS.map(([symbol, price]) => ({ symbol, price, regime: pick(REG), rsi: 30 + Math.random() * 40 })),
    intents: [], pnl: { net: 0, trades: 0, wins: 0 },
    sol: { conf: 62, regime: 'RANGE', thesis: 'Mean-reversion edge strengthening', issued: 0 },
    cel: { lat: 41, fills: 0, queue: 0, slip: 0.2, tick: 250 },
  };
}

function step(s) {
  const t = s.t + 1, last = s.candles.at(-1).c, c = last + r(60);
  const ok = Math.random() > 0.12, lat = Math.round(28 + Math.random() * 30);
  const intent = t % 3 === 0 ? { id: t, side: pick(['BUY', 'SELL']), sym: pick(SYMS)[0], lots: (0.05 + Math.random() * 0.5).toFixed(2), ms: lat, ok } : null;
  const d = intent && ok ? r(80) + 3 : 0;
  const tiles = s.tiles.map((x) => ({ ...x, price: x.price + r(x.price * 0.0004), rsi: Math.min(80, Math.max(20, x.rsi + r(4))), regime: Math.random() > 0.97 ? pick(REG) : x.regime }));
  return {
    ...s, ...(t % 12 === 0 ? fresh() : {}), t, tiles,
    candles: [...s.candles.slice(1), { o: last, c, h: Math.max(last, c) + Math.random() * 20, l: Math.min(last, c) - Math.random() * 20 }],
    buy: [...s.buy.slice(1), Math.min(8, Math.abs(s.buy.at(-1) + r(1.6)))],
    sell: [...s.sell.slice(1), Math.min(8, Math.abs(s.sell.at(-1) + r(1.6)))],
    eq: [...s.eq.slice(1), s.eq.at(-1) + d],
    intents: intent ? [intent, ...s.intents].slice(0, 6) : s.intents,
    pnl: { net: s.pnl.net + d, trades: s.pnl.trades + (intent ? 1 : 0), wins: s.pnl.wins + (d > 0 ? 1 : 0) },
    sol: { ...s.sol, conf: Math.min(92, Math.max(40, s.sol.conf + r(4))), regime: tiles[6].regime, issued: s.sol.issued + (intent ? 1 : 0) },
    cel: { ...s.cel, lat, queue: Math.floor(Math.random() * 4), fills: s.cel.fills + (intent && ok ? 1 : 0), slip: Math.abs(r(0.8)) },
  };
}

export function useSim(on) {
  const [s, set] = useState(init);
  useEffect(() => {
    if (!on) return undefined;
    const i = setInterval(() => set(step), 700);
    return () => clearInterval(i);
  }, [on]);
  return on ? s : null;
}
