"""Windows MT5 demo sidecar. Library imports are inert; execution is explicit.
Never run together with another market-data bridge for this database/account.
A transport acknowledgement is NOT evidence of a fill. No resending after reserve.
"""
from __future__ import annotations
import argparse
from datetime import datetime, timezone
import hashlib
import json
import math
import os
from pathlib import Path
import sqlite3
import time
import urllib.error
import urllib.request
from urllib.parse import urlparse
import uuid


def now_ms():
    return int(time.time() * 1000)


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        raise ValueError('Redirect refused')


class Client:
    def __init__(self, url, token):
        u = urlparse(url)
        require(u.scheme == 'http' and u.hostname in ('127.0.0.1', '::1') and
                not u.username and not u.password and not u.query and not u.fragment,
                'Use the local loopback HTTP API only')
        require(len(token) >= 32, 'Set SNAIL_BRIDGE_TOKEN')
        self.url = url.rstrip('/')
        self.token = token
        self.opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())

    def post(self, path, data):
        req = urllib.request.Request(self.url + path, json.dumps(data, allow_nan=False).encode(),
                {'Content-Type': 'application/json', 'x-snail-bridge-token': self.token})
        # No HTTP auto-retry. Next loop obtains pending evidence, never resends a command.
        with self.opener.open(req, timeout=5) as response:
            return json.load(response)


class Journal:
    """Separate process lock and FULL SQLite commit precede the only order_send."""
    def __init__(self, path):
        self.lock = open(str(path) + '.lock', 'a+b')
        try:
            self.lock.seek(0)
            if os.name == 'nt':
                import msvcrt
                self.lock.write(b'0'); self.lock.flush(); self.lock.seek(0)
                msvcrt.locking(self.lock.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(self.lock.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except Exception:
            self.lock.close()
            raise
        self.db = sqlite3.connect(path)
        self.db.execute('PRAGMA journal_mode=WAL')
        self.db.execute('PRAGMA synchronous=FULL')
        self.db.execute('CREATE TABLE IF NOT EXISTS attempts (id INTEGER PRIMARY KEY, request_json TEXT NOT NULL, state TEXT NOT NULL, detail TEXT NOT NULL)')
        self.db.commit()

    def reserve(self, command):
        with self.db:
            self.db.execute('INSERT INTO attempts VALUES (?, ?, ?, ?)',
                            (command['id'], json.dumps(command, sort_keys=True), 'RESERVED', 'Outcome unknown until broker evidence'))

    def state(self, command_id):
        row = self.db.execute('SELECT state FROM attempts WHERE id=?', (command_id,)).fetchone()
        return row[0] if row else None

    def mark(self, command_id, state, detail):
        with self.db:
            self.db.execute('UPDATE attempts SET state=?,detail=? WHERE id=?', (state, detail, command_id))

    def rejected(self, command, detail):
        with self.db:
            self.db.execute('INSERT OR IGNORE INTO attempts VALUES (?,?,?,?)',
                            (command['id'], json.dumps(command, sort_keys=True), 'NOT_SENT', detail))

    def close(self):
        self.db.close()
        self.lock.close()


def identity(mt5, cfg):
    a, t = mt5.account_info(), mt5.terminal_info()
    require(a is not None and t is not None, 'Account or terminal unavailable')
    require(a.trade_mode == mt5.ACCOUNT_TRADE_MODE_DEMO, 'REAL and CONTEST accounts are refused')
    require(str(a.login) == str(cfg['account_login']) and a.server == cfg['server'] and a.currency == cfg['currency'], 'Account identity mismatch')
    require(t.connected and t.trade_allowed and a.trade_allowed and a.trade_expert and not getattr(t, 'tradeapi_disabled', False), 'Trading connectivity/permissions unavailable')
    return a


def build_request(mt5, cfg, c):
    require(cfg.get('execute_demo') is True, 'Demo sending disabled in local configuration')
    require(c['executor_id'] == cfg['executor_id'] and c['account_login'] == str(cfg['account_login']) and
            c['server'] == cfg['server'] and c['currency'] == cfg['currency'], 'Command identity mismatch')
    require(c['symbol'] in cfg['symbols'] and c['side'] in ('BUY', 'SELL'), 'Symbol/direction outside local allowlist')
    require(c['engine_hash'] == cfg['engine_hash'], 'Adapter and API engine hash must match the reviewed build')
    require(now_ms() < c['expires_at_ms'] <= now_ms() + 3500, 'Command expired or excessive TTL')
    numeric = ['volume','entry','stop','target','max_loss','tick_size','commission_per_lot','slippage_ticks','min_net_rr']
    require(all(math.isfinite(c[k]) for k in numeric) and all(c[k] > 0 for k in numeric[:6]) and
            c['commission_per_lot'] >= 0 and c['slippage_ticks'] >= 0 and c['min_net_rr'] >= 1, 'Invalid numeric command')
    a = identity(mt5, cfg)
    positions, orders = mt5.positions_get(), mt5.orders_get()
    require(positions is not None and orders is not None and len(positions) == len(orders) == 0, 'Account must be flat, with no pending orders')
    spec, tick = mt5.symbol_info(c['symbol']), mt5.symbol_info_tick(c['symbol'])
    require(spec is not None and tick is not None, 'Symbol unavailable')
    require(0 <= now_ms() - tick.time_msc <= 2000 and 0 < tick.bid <= tick.ask, 'Quote stale or malformed')
    # Deviation is enforced for request/instant execution; market/exchange unsupported here.
    require(spec.trade_exemode in (mt5.SYMBOL_TRADE_EXECUTION_REQUEST, mt5.SYMBOL_TRADE_EXECUTION_INSTANT), 'Only request/instant execution is supported')
    require(spec.trade_mode == mt5.SYMBOL_TRADE_MODE_FULL, 'Symbol is not fully tradeable')
    require(spec.point > 0 and spec.trade_tick_size > 0 and abs(spec.trade_tick_size-c['tick_size']) < 1e-12, 'Tick specification changed')
    require(spec.volume_min <= c['volume'] <= spec.volume_max and spec.volume_step > 0 and
            abs((c['volume']-spec.volume_min)/spec.volume_step-round((c['volume']-spec.volume_min)/spec.volume_step)) < 1e-6, 'Lot grid invalid')
    buy = c['side'] == 'BUY'
    direction = 1 if buy else -1
    price = tick.ask if buy else tick.bid
    deviation = math.floor(c['slippage_ticks'] * spec.trade_tick_size / spec.point + 1e-9)
    worst = price + direction * deviation * spec.point
    require((worst-c['entry'])*direction <= 1e-10, 'Adverse entry exceeded evaluated allowance')
    require((price-c['stop'])*direction > 0 and (c['target']-price)*direction > 0, 'Stops on wrong side')
    for level in (c['stop'], c['target']):
        require(abs(level/spec.trade_tick_size-round(level/spec.trade_tick_size)) < 1e-5, 'Protective level off tick grid')
    exit_quote = tick.bid if buy else tick.ask
    stop_distance = spec.trade_stops_level * spec.point
    require((exit_quote-c['stop'])*direction >= stop_distance and
            (c['target']-exit_quote)*direction >= stop_distance, 'Broker minimum stop distance failed')
    order_type = mt5.ORDER_TYPE_BUY if buy else mt5.ORDER_TYPE_SELL
    slip_stop = c['stop'] - direction * c['slippage_ticks'] * spec.trade_tick_size
    slip_target = c['target'] - direction * c['slippage_ticks'] * spec.trade_tick_size
    loss = mt5.order_calc_profit(order_type, c['symbol'], c['volume'], worst, slip_stop)
    gain = mt5.order_calc_profit(order_type, c['symbol'], c['volume'], worst, slip_target)
    margin = mt5.order_calc_margin(order_type, c['symbol'], c['volume'], worst)
    require(all(v is not None and math.isfinite(v) for v in (loss,gain,margin)) and loss < 0 and margin > 0, 'Broker profit/margin calculations unavailable')
    fees = c['volume'] * c['commission_per_lot']
    risk = -loss + fees
    require(risk <= c['max_loss']+1e-7 and risk <= a.equity*min(0.25,float(cfg['max_risk_percent']))/100+1e-7 and
            (gain-fees)/risk >= c['min_net_rr'] and margin*1.25 <= a.margin_free, 'Repriced risk/reward/margin guard failed')
    req = {'action':mt5.TRADE_ACTION_DEAL,'symbol':c['symbol'],'volume':c['volume'],'type':order_type,
           'price':price,'sl':c['stop'],'tp':c['target'],'deviation':deviation,'magic':c['magic'],
           'comment':f"snail-demo-{c['id']}",'type_time':mt5.ORDER_TIME_GTC,'type_filling':mt5.ORDER_FILLING_FOK}
    check = mt5.order_check(req)
    require(check is not None and check.retcode == 0, 'Broker preflight failed')
    return req


def dispatch(mt5, cfg, journal, c):
    if journal.state(c['id']) is not None:
        return 'ALREADY_RESERVED'
    try:
        req = build_request(mt5, cfg, c)
        # Recheck immediately before reservation/send; operators must not switch terminals.
        identity(mt5, cfg)
        require(now_ms() < c['expires_at_ms'], 'Command expired during checks')
    except Exception as exc:
        journal.rejected(c, str(exc))
        return 'NOT_SENT'
    journal.reserve(c)  # committed before the call, including if this process crashes next
    try:
        result = mt5.order_send(req)  # THE ONLY SENDING CALL; no automatic retry, even on None
        journal.mark(c['id'], 'ATTEMPTED', f"retcode={getattr(result, 'retcode', None)}; reconcile history")
    except Exception as exc:
        journal.mark(c['id'], 'UNKNOWN', type(exc).__name__)
    return 'ATTEMPTED'


def report(mt5, cfg, journal, c, created_ms):
    identity(mt5, cfg)
    current = mt5.positions_get()
    require(current is not None, 'Position inventory failed')
    end = datetime.now(timezone.utc)
    ds = mt5.history_deals_get(datetime.fromtimestamp((created_ms-2000)/1000, timezone.utc), end)
    require(ds is not None, 'Deal history unavailable')
    own = [d for d in ds if d.magic == c['magic'] and d.entry == mt5.DEAL_ENTRY_IN]
    ids = {d.position_id for d in own}
    require(len(ids) <= 1, 'Multiple positions for one command')
    all_deals = []
    for pid in ids:
        history = mt5.history_deals_get(position=pid)
        require(history is not None, 'Complete position history unavailable')
        all_deals.extend(history)
    rows = []
    for d in all_deals:
        require(d.entry in (mt5.DEAL_ENTRY_IN, mt5.DEAL_ENTRY_OUT) and d.type in (mt5.DEAL_TYPE_BUY, mt5.DEAL_TYPE_SELL), 'Reversals or unsupported deal type')
        rows.append({'ticket':str(d.ticket),'position_id':str(d.position_id),'symbol':d.symbol,
                     'side':'BUY' if d.type == mt5.DEAL_TYPE_BUY else 'SELL',
                     'entry':'IN' if d.entry == mt5.DEAL_ENTRY_IN else 'OUT','volume':d.volume,
                     'price':d.price,'profit':d.profit,'commission':d.commission,'swap':d.swap,
                     'fee':d.fee,'time_ms':d.time_msc,'magic':d.magic})
    positions = [p for p in current if getattr(p,'identifier',p.ticket) in ids or p.magic == c['magic']]
    protected = all(abs(p.sl-c['stop']) <= c['tick_size']*0.01 and abs(p.tp-c['target']) <= c['tick_size']*0.01 and p.symbol == c['symbol'] for p in positions)
    return {'event_id':str(uuid.uuid4()),'command_id':c['id'],'executor_id':cfg['executor_id'],
            'observed_at_ms':now_ms(),'not_sent':journal.state(c['id']) == 'NOT_SENT',
            'deals':sorted(rows,key=lambda d:(d['time_ms'],d['ticket'])),
            'remaining_volume':sum(p.volume for p in positions),'protected':protected,
            'detail':'Cumulative terminal-reported deals and position inventory; no independent broker certification'}


def candle(symbol, r):
    return {'symbol':symbol,'timeframe':'M1','timestamp':int(r['time']),
            'open':float(r['open']),'high':float(r['high']),'low':float(r['low']),'close':float(r['close']),
            'tick_volume':int(r['tick_volume']),'spread_points':float(r['spread'])}


def publish(mt5, cfg, client, history_done):
    a = identity(mt5, cfg)
    ps, orders = mt5.positions_get(), mt5.orders_get()
    require(ps is not None and orders is not None, 'Account inventories unavailable')
    specs, ticks = [], []
    for symbol in cfg['symbols']:
        require(mt5.symbol_select(symbol, True), 'Symbol selection failed')
        s, q = mt5.symbol_info(symbol), mt5.symbol_info_tick(symbol)
        require(s is not None and q is not None, 'Symbol feed unavailable')
        mb = mt5.order_calc_margin(mt5.ORDER_TYPE_BUY,symbol,s.volume_min,q.ask)
        ms = mt5.order_calc_margin(mt5.ORDER_TYPE_SELL,symbol,s.volume_min,q.bid)
        require(mb is not None and ms is not None and s.volume_min > 0, 'Margin metadata unavailable')
        specs.append({'symbol':symbol,'point_size':s.point,'tick_size':s.trade_tick_size,
                      'tick_value_per_lot':max(s.trade_tick_value_loss,s.trade_tick_value_profit),
                      'min_lot':s.volume_min,'max_lot':s.volume_max,'lot_step':s.volume_step,
                      'margin_per_lot':max(mb,ms)/s.volume_min})
        ticks.append({'symbol':symbol,'event_time_ms':q.time_msc,'bid':q.bid,'ask':q.ask})
    client.post('/api/bridge/broker/snapshot', {'terminal_time_ms':now_ms(),'account_login':str(a.login),
            'server':a.server,'currency':a.currency,'balance':a.balance,'equity':a.equity,'margin':a.margin,
            'free_margin':a.margin_free,'margin_level':a.margin_level,'connected':True,'trade_allowed':True,
            'trade_mode':'DEMO','pending_orders':len(orders),'symbols':specs,
            'positions':[{'ticket':str(p.ticket),'symbol':p.symbol,'side':'BUY' if p.type == mt5.POSITION_TYPE_BUY else 'SELL',
                'volume':p.volume,'open_price':p.price_open,'stop_loss':p.sl,'take_profit':p.tp,'profit':p.profit} for p in ps]})
    # Publish closed bars before ticks; API deliberately requires a later quote for entry.
    for symbol in cfg['symbols']:
        rates = mt5.copy_rates_from_pos(symbol, mt5.TIMEFRAME_M1, 1, 240 if symbol not in history_done else 1)
        require(rates is not None and len(rates)>0, 'Closed bars unavailable')
        bars = [candle(symbol,r) for r in rates]
        if symbol not in history_done:
            client.post('/api/bridge/market/history', bars[:-1])
            history_done.add(symbol)
        client.post('/api/bridge/market/candle', bars[-1])
    for q in ticks:
        client.post('/api/bridge/market/tick', q)


def run(cfg):
    # Import only here. Merely importing or testing this module cannot connect/send.
    import MetaTrader5 as mt5
    require(0 < cfg['max_risk_percent'] <= 0.25, 'Local risk cap invalid')
    require(len(cfg['symbols']) <= 8 and len(cfg['symbols']) > 0 and len(set(cfg['symbols']))==len(cfg['symbols']), 'Use 1..8 unique symbols')
    client = Client(cfg['api_url'], os.environ.get('SNAIL_BRIDGE_TOKEN',''))
    journal = Journal(cfg['journal_path'])
    require(mt5.initialize(cfg['terminal_path']), 'MT5 initialization failed')
    who = {k:str(cfg[k]) for k in ('executor_id','account_login','server','currency')}
    history_done = set()
    try:
        while True:
            try:
                identity(mt5,cfg)
                # Reconciliation continues while API sending is paused.
                for pending in client.post('/api/bridge/demo/pending',who)['commands']:
                    c = pending['request']
                    client.post('/api/bridge/demo/evidence',report(mt5,cfg,journal,c,pending['created_at_ms']))
                publish(mt5,cfg,client,history_done)
                if cfg.get('execute_demo') is True:
                    c = client.post('/api/bridge/demo/claim',who)['command']
                    if c is not None:
                        dispatch(mt5,cfg,journal,c)
            except (ValueError, OSError, urllib.error.URLError, sqlite3.Error) as exc:
                # Do not log keys, URLs, account credentials or full requests.
                history_done.clear()  # Re-prime missing closed bars after a feed interruption.
                print(f'Paused cycle: {type(exc).__name__}: {str(exc)[:160]}',flush=True)
            time.sleep(0.5)
    finally:
        mt5.shutdown()
        journal.close()


if __name__ == '__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('config',type=Path)
    args=p.parse_args()
    run(json.loads(args.config.read_text()))
