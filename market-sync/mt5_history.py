#!/usr/bin/env python3
"""Read-only MT5 history worker for Snail AI 1.1. No trading calls.

Run on the Windows machine hosting an already signed-in MT5 terminal.
Server-owned plans/cursors make restarts and partial responses safe to retry.
Credentials: SNAIL_BRIDGE_TOKEN in the environment, never on the command line.
"""
import argparse
from datetime import datetime, timezone
import json
import math
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

FRAMES = {'M1': 60, 'M5': 300, 'M15': 900, 'H1': 3600, 'H4': 14400, 'D1': 86400}

class Api:
    def __init__(self, base, token):
        parsed = urllib.parse.urlsplit(base)
        if parsed.username or parsed.password or parsed.query or parsed.fragment or parsed.path not in ('', '/'):
            raise ValueError('Use an API origin without credentials, query or path')
        if parsed.scheme != 'https' and not (parsed.scheme == 'http' and parsed.hostname in ('localhost', '127.0.0.1', '::1')):
            raise ValueError('Remote API connections require HTTPS')
        if len(token) < 32:
            raise ValueError('Set SNAIL_BRIDGE_TOKEN (at least 32 characters)')
        self.base, self.token = base.rstrip('/'), token
        # Do not follow redirects carrying the bridge credential.
        class NoRedirect(urllib.request.HTTPRedirectHandler):
            def redirect_request(self, *_args, **_kwargs):
                return None
        self.opener = urllib.request.build_opener(NoRedirect())

    def call(self, path, body=None):
        request = urllib.request.Request(self.base + path, data=None if body is None else json.dumps(body, allow_nan=False).encode(),
                                        headers={'Content-Type': 'application/json', 'x-snail-bridge-token': self.token})
        try:
            with self.opener.open(request, timeout=10) as response:
                return json.load(response)
        except urllib.error.HTTPError as error:
            # No request headers or credentials in logs.
            detail = error.read(2000).decode(errors='replace')
            raise RuntimeError(f'API HTTP {error.code}: {detail}') from None


def verify_terminal(mt5, expected_server, expected_login=None):
    terminal, account = mt5.terminal_info(), mt5.account_info()
    if not terminal or not terminal.connected or not account:
        raise RuntimeError('MT5 terminal is disconnected or no account is signed in')
    if account.server != expected_server or (expected_login is not None and str(account.login) != str(expected_login)):
        raise RuntimeError('Signed-in terminal identity does not match the configured source')


def fetch_bars(mt5, lane, request, as_of_ms):
    tf = lane['timeframe']
    if tf not in FRAMES or lane['seconds'] != FRAMES[tf]:
        raise ValueError('Unsupported timeframe contract')
    d = FRAMES[tf]
    start, end = request['from_open'], request['to_open']
    if start > end or end-start > 511*d:
        raise ValueError('Unbounded recovery request')
    symbol = lane['broker_symbol']
    if not mt5.symbol_select(symbol, True):
        raise RuntimeError(f'MT5 cannot select {symbol}')
    info = mt5.symbol_info(symbol)
    if not info or not math.isclose(float(info.point), lane['point_size'], rel_tol=1e-9, abs_tol=0.0):
        raise RuntimeError('Broker point size does not match the versioned data contract')
    rates = mt5.copy_rates_range(symbol, getattr(mt5, 'TIMEFRAME_' + tf),
                                datetime.fromtimestamp(start, timezone.utc), datetime.fromtimestamp(end, timezone.utc))
    if rates is None:
        raise RuntimeError(f'MT5 history unavailable: {mt5.last_error()}')
    if len(rates) > 512:
        raise RuntimeError('MT5 response exceeds bounded batch size')
    bars = []
    for r in rates:
        t = int(r['time'])
        if t < start or t > end:
            raise RuntimeError('MT5 returned a candle outside the requested interval')
        # Never admit bar zero/any still-forming candle, even on a delayed response.
        if (t+d)*1000 > as_of_ms:
            continue
        bars.append({'symbol': lane['symbol'], 'timeframe': tf, 'timestamp': t,
                     'open': float(r['open']), 'high': float(r['high']), 'low': float(r['low']), 'close': float(r['close']),
                     'tick_volume': int(r['tick_volume']), 'spread_points': float(r['spread'])})
    return sorted(bars, key=lambda b: b['timestamp'])


def sync_lane(api, mt5, plan, lane, expected_server, expected_login=None, retry=None, clock=time.monotonic):
    """Batch success is distinct from recovery completion; backoff never hides the tail."""
    retry = {} if retry is None else retry
    errors, responses, failed_requests, deferred = [], [], [], []
    for index, request in enumerate(lane['requests']):
        purpose = request.get('purpose', 'RECOVERY' if index == 0 else 'TAIL')
        if purpose not in {'RECOVERY', 'TAIL'}:
            raise ValueError('Unsupported synchronization purpose')
        key = (plan['config_id'], lane['symbol'], lane['timeframe'], purpose)
        failures, next_retry = retry.get(key, (0, 0))
        not_before = request.get('not_before_ms')
        if clock() < next_retry or (not_before is not None and not_before > plan['as_of_ms']):
            deferred.append(purpose)
            continue
        body = {'config_id': plan['config_id'], 'source_id': plan['source_id'], 'symbol': lane['symbol'],
                'timeframe': lane['timeframe'], 'from_open': request['from_open'], 'to_open': request['to_open'],
                'bars': [], 'error': None, 'purpose': purpose}
        failure = None
        try:
            verify_terminal(mt5, expected_server, expected_login)
            body['bars'] = fetch_bars(mt5, lane, request, plan['as_of_ms'])
            response = api.call('/api/bridge/intelligence/batch', body)
            responses.append(response)
            # New server separates this batch from an older unresolved recovery error.
            failure = response.get('batch_error') if 'batch_error' in response else response.get('last_error')
            if response.get('batch_complete') is False and not failure:
                failure = 'Server reports incomplete requested history'
        except (OSError, RuntimeError, ValueError, TypeError, AttributeError, KeyError, OverflowError) as error:
            failure = str(error)[:400]
            failed_requests.append(dict(body, bars=[], error=failure))
        if failure:
            errors.append(f'{purpose}: {failure}')
            failures = min(failures + 1, 6)
            retry[key] = (failures, clock() + min(60, 2**failures))
        else:
            retry.pop(key, None)
    # Publish fetch/transport failures after all attempts. Server tracks recovery and
    # tail separately; do not echo already-persisted batch errors and double-count them.
    for body in failed_requests:
        try:
            api.call('/api/bridge/intelligence/batch', body)
        except (OSError, RuntimeError, ValueError, TypeError) as error:
            errors.append(str(error)[:400])
    return {'ok': not errors, 'errors': errors, 'responses': responses, 'deferred': deferred,
            'recovery_complete': bool(responses and responses[-1].get('recovery_complete'))}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--api-url', default='http://127.0.0.1:3000')
    parser.add_argument('--terminal-path', required=True, help='Path to terminal64.exe')
    parser.add_argument('--expected-server', required=True, help='Exact signed-in MT5 broker server name')
    parser.add_argument('--expected-login', help='Optional exact account login for source identity')
    parser.add_argument('--poll-seconds', type=float, default=5)
    parser.add_argument('--once', action='store_true')
    args = parser.parse_args()
    if not 2 <= args.poll_seconds <= 30:
        parser.error('--poll-seconds must be 2–30')
    try:
        api = Api(args.api_url, os.environ.get('SNAIL_BRIDGE_TOKEN', ''))
        import MetaTrader5 as mt5  # Windows-only dependency; tests use injected read-only fakes.
        if not mt5.initialize(path=args.terminal_path):
            raise RuntimeError(f'MT5 initialization failed: {mt5.last_error()}')
        retry = {}
        try:
            while True:
                started = time.monotonic()
                try:
                    plan = api.call('/api/bridge/intelligence/plan')
                    if plan.get('configured') and plan.get('data_version') != 'native-bars-v1':
                        raise RuntimeError('Server data contract version is incompatible with this worker')
                    if not plan.get('configured'):
                        print('Configure markets in the Intelligence dashboard first.', flush=True)
                    failed = False
                    if plan.get('configured'):
                        retry = {key: value for key, value in retry.items() if key[0] == plan['config_id']}
                    for lane in plan['lanes']:
                        result = sync_lane(api, mt5, plan, lane, args.expected_server, args.expected_login, retry)
                        failed = failed or not result['ok'] or bool(result['deferred'])
                        if result['errors']:
                            print(f"{lane['symbol']} {lane['timeframe']}: {'; '.join(result['errors'])}", file=sys.stderr, flush=True)
                    if args.once:
                        return 1 if failed else 0
                except (OSError, RuntimeError, ValueError, KeyError) as error:
                    print(f'Synchronization unavailable: {error}', file=sys.stderr, flush=True)
                    if args.once:
                        return 1
                time.sleep(max(0.1, args.poll_seconds - (time.monotonic()-started)))
        finally:
            mt5.shutdown()
    except (ImportError, OSError, ValueError, RuntimeError) as error:
        print(str(error), file=sys.stderr)
        return 1
    return 0

if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except KeyboardInterrupt:
        raise SystemExit(0)
