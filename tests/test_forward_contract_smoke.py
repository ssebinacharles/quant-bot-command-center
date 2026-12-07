"""SQLite and source contracts for Snail AI Rust v0.5.

These are migration/shape tests, NOT a Rust compiler or MT5 integration test.
"""
from pathlib import Path
import sqlite3
import unittest

ROOT = Path(__file__).resolve().parents[1]
MIGRATIONS = ROOT / 'rust-backend/apps/snail-api/migrations'


class ForwardDataContracts(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(':memory:')
        self.db.execute('PRAGMA foreign_keys=ON')
        for migration in sorted(MIGRATIONS.glob('*.sql')):
            self.db.executescript(migration.read_text())

    def tearDown(self):
        self.db.close()

    def test_forward_paper_is_not_enabled_by_migration(self):
        self.assertEqual(0, self.db.execute('SELECT COUNT(*) FROM paper_sim_account').fetchone()[0])
        self.db.execute('''INSERT INTO paper_sim_account
            (id,initial_equity,balance,enabled,halted,risk_percent,max_open_risk_percent,min_net_rr,max_positions,updated_at)
            VALUES (1,1000,1000,0,0,0.25,1.0,1.5,3,1)''')
        self.assertEqual(('BAR_REPLAY', 0), self.db.execute('''
            SELECT execution_mode,enabled FROM paper_sim_account WHERE id=1''').fetchone())

    def test_sql_does_not_allow_fake_account_identity_without_source(self):
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute("INSERT INTO broker_symbol_snapshots(snapshot_id,symbol,point_size,tick_size,tick_value_per_lot,min_lot,max_lot,lot_step,margin_per_lot) VALUES (1,'EURUSD',0.00001,0.00001,1,0.01,100,0.01,100)")

    def test_repeated_tick_and_position_identity_cannot_duplicate(self):
        self.db.execute("INSERT INTO bridge_ticks(symbol,event_time_ms,received_at_ms,bid,ask) VALUES ('EURUSD',1700000000000,1700000000500,1.1,1.1002)")
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute("INSERT INTO bridge_ticks(symbol,event_time_ms,received_at_ms,bid,ask) VALUES ('EURUSD',1700000000000,1700000000501,1.1,1.1002)")
        self.db.execute("INSERT INTO broker_account_snapshots(received_at_ms,terminal_time_ms,account_login,server,currency,balance,equity,margin,free_margin,margin_level,connected,trade_allowed) VALUES (1,1,'123','Demo','USD',1000,1000,0,1000,0,1,1)")
        self.db.execute("INSERT INTO broker_position_snapshots(snapshot_id,ticket,symbol,side,volume,open_price,profit) VALUES (1,'5','EURUSD','BUY',0.01,1.1,0)")
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute("INSERT INTO broker_position_snapshots(snapshot_id,ticket,symbol,side,volume,open_price,profit) VALUES (1,'5','EURUSD','BUY',0.01,1.1,0)")

    def test_atomic_forward_quote_paper_transition_rollback(self):
        self.db.commit()
        try:
            with self.db:
                self.db.execute("INSERT INTO bridge_ticks(symbol,event_time_ms,received_at_ms,bid,ask) VALUES ('EURUSD',1700000000000,1700000000500,1.1,1.1002)")
                self.db.execute("INSERT INTO bridge_quote_latest(symbol,tick_id,event_time_ms,received_at_ms,bid,ask) VALUES ('EURUSD',1,1700000000000,1700000000500,1.1,1.1002)")
                # simulate a downstream paper-ledger failure
                self.db.execute("INSERT INTO paper_trades(idempotency_key,symbol,side,lots,entry,stop,target,status,opened_at) VALUES ('x','EURUSD','BUY',-1,1.1,1.0,1.2,'BAD',1)")
        except sqlite3.IntegrityError:
            pass
        self.assertEqual(0, self.db.execute('SELECT COUNT(*) FROM bridge_ticks').fetchone()[0])
        self.assertEqual(0, self.db.execute('SELECT COUNT(*) FROM bridge_quote_latest').fetchone()[0])

    def test_forward_trade_schema_records_quote_exit(self):
        self.db.execute("INSERT INTO paper_trades(idempotency_key,symbol,side,lots,entry,stop,target,status,opened_at,opened_at_ms,entry_source) VALUES ('x','EURUSD','BUY',0.01,1.1002,1.0987,1.1038,'OPEN',1700000102,1700000102000,'FORWARD_QUOTE')")
        self.db.execute("UPDATE paper_trades SET status='CLOSED',pnl=-1.7,closed_at_ms=1700000104000,exit_price=1.0985,exit_source='FORWARD_QUOTE',exit_reason='STOP_QUOTE' WHERE idempotency_key='x'")
        row = self.db.execute("SELECT entry_source,exit_source,exit_reason,pnl FROM paper_trades WHERE idempotency_key='x'").fetchone()
        self.assertEqual(('FORWARD_QUOTE','FORWARD_QUOTE','STOP_QUOTE',-1.7),row)

    def test_bridge_files_are_receive_only(self):
        for bridge in (ROOT / 'mt5-bridge').glob('*.mq5'):
            content = bridge.read_text()
            self.assertNotIn('OrderSend(', content, str(bridge))
            self.assertNotIn('PositionClose(', content, str(bridge))

    def test_api_contains_separate_read_only_routes(self):
        content = (ROOT / 'rust-backend/apps/snail-api/src/main.rs').read_text()
        for route in ('/api/bridge/market/tick', '/api/bridge/broker/snapshot', '/api/alpha/broker/telemetry/', '/api/alpha/broker/specs/', '/api/alpha/broker/positions/'):
            self.assertIn(route, content)


if __name__ == '__main__':
    unittest.main()
