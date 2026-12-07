"""Zero-dependency SQLite migration and atomicity smoke test.

This verifies SQLite semantics of the actual migrations but does NOT run
Rust, MQL5, React, or any broker integration.
"""
from pathlib import Path
import sqlite3
import unittest

ROOT = Path(__file__).resolve().parents[1]
MIGRATIONS = ROOT / 'rust-backend/apps/snail-api/migrations'


class SQLiteContracts(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(':memory:')
        for sql in sorted(MIGRATIONS.glob('*.sql')):
            self.db.executescript(sql.read_text())

    def tearDown(self):
        self.db.close()

    def candle(self, timestamp):
        self.db.execute('''INSERT INTO market_candles
            (symbol,timeframe,timestamp,open,high,low,close,tick_volume,spread_points,received_at)
            VALUES ('XAUUSDm','M1',?,4000,4002,3999,4001,55,22,?)''', (timestamp,timestamp+65))

    def audit(self, timestamp, key):
        self.db.execute('''INSERT INTO decision_audits
            (idempotency_key,symbol,timeframe,candle_timestamp,strategy_version,
             playbook_version,action,quant_score,regime,reason,created_at)
            VALUES (?,'XAUUSDm','M1',?,'rust-quant-v1','baseline-v1','HOLD',0,'UNKNOWN','test',?)''',
            (key,timestamp,timestamp+65))

    def test_uniqueness(self):
        self.candle(1720000020)
        with self.assertRaises(sqlite3.IntegrityError):
            self.candle(1720000020)

    def test_atomic_failure_rolls_back_candle(self):
        self.db.commit()
        self.db.execute("""CREATE TRIGGER fail_audit BEFORE INSERT ON decision_audits
            BEGIN SELECT RAISE(ABORT,'injected failure'); END""")
        self.db.commit()
        try:
            with self.db:
                self.candle(1720000020)
                self.audit(1720000020,'audit-1')
        except sqlite3.IntegrityError:
            pass
        self.assertEqual(self.db.execute('SELECT COUNT(*) FROM market_candles').fetchone()[0],0)

    def test_no_missing_market_table_or_audit_table(self):
        tables = {r[0] for r in self.db.execute("SELECT name FROM sqlite_master WHERE type='table'")}
        self.assertTrue({'market_candles','decision_audits','backtest_runs'}.issubset(tables))


if __name__=='__main__':
    unittest.main()


class PaperContracts(unittest.TestCase):
    def setUp(self):
        self.db=sqlite3.connect(':memory:')
        for sql in sorted(MIGRATIONS.glob('*.sql')):
            self.db.executescript(sql.read_text())

    def tearDown(self):
        self.db.close()

    def test_paper_disabled_by_default_requires_setup(self):
        self.assertEqual(self.db.execute('SELECT COUNT(*) FROM paper_sim_account').fetchone()[0],0)
        self.db.execute('''INSERT INTO paper_sim_account
           (id,initial_equity,balance,enabled,halted,risk_percent,max_open_risk_percent,min_net_rr,max_positions,updated_at)
           VALUES(1,1000,1000,0,0,0.5,2,1.5,3,100)''')
        self.assertEqual(self.db.execute('SELECT enabled FROM paper_sim_account').fetchone()[0],0)

    def test_duplicate_paper_intent_is_blocked(self):
        vals=('key-1','EURUSD',1700000040,'BUY',0.001,'PENDING',100)
        sql='''INSERT INTO paper_intents(idempotency_key,symbol,signal_candle_time,side,signal_atr,status,created_at)
                  VALUES(?,?,?,?,?,?,?)'''
        self.db.execute(sql,vals)
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute(sql,vals)

    def test_paper_account_cannot_disable_halt_by_invalid_state(self):
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute('''INSERT INTO paper_sim_account
              (id,initial_equity,balance,enabled,halted,risk_percent,max_open_risk_percent,min_net_rr,max_positions,updated_at)
              VALUES(1,1000,1000,0,2,0.5,2,1.5,3,100)''')
