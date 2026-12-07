"""Upgrade a populated v1.1 ledger without rewriting original trading evidence."""
import hashlib
import json
from pathlib import Path
import sqlite3
import unittest

MIGRATIONS = Path(__file__).resolve().parents[1]/'rust-backend/apps/snail-api/migrations'


class MarketMigrationTests(unittest.TestCase):
    def test_populated_v11_native_and_snapshot_evidence_survives_upgrade(self):
        with sqlite3.connect(':memory:') as db:
            db.execute('PRAGMA foreign_keys=ON')
            for migration in sorted(MIGRATIONS.glob('*.sql')):
                if migration.name.startswith('0013_'):
                    break
                db.executescript(migration.read_text())
            db.execute("INSERT INTO data_configs VALUES('prior-generation','{}',123)")
            db.execute("INSERT INTO data_lanes(config_id,symbol,timeframe,history_start,next_open) VALUES('prior-generation','EURUSD','M1',120,180)")
            candle = json.dumps({'symbol':'EURUSD','timeframe':'M1','timestamp':120,'open':1.1,'high':1.2,'low':1.0,'close':1.15,'tick_volume':50,'spread_points':5})
            frozen_input = json.dumps({'records':[{'sequence':1,'observed_at_ms':180000,'candle':json.loads(candle)}]})
            frozen_result = '{"feature_version":"features-1.1.0","readiness":"BLOCKED"}'
            digest = lambda value: hashlib.sha256(value.encode()).hexdigest()
            db.execute("INSERT INTO native_candles(config_id,symbol,timeframe,open_time,observed_at_ms,candle_json) VALUES('prior-generation','EURUSD','M1',120,180000,?)", (candle,))
            db.execute("INSERT INTO feature_snapshots VALUES('old-snapshot','prior-generation','EURUSD','M1',180000,1,'preserved-old-engine',?,?,?,?,180001)",
                       (digest(frozen_input),digest(frozen_result),frozen_input,frozen_result))
            db.commit()
            before_candle = db.execute('SELECT * FROM native_candles').fetchall()
            before_snapshot = db.execute('SELECT * FROM feature_snapshots').fetchall()
            db.executescript((MIGRATIONS/'0013_aligned_market_snapshots.sql').read_text())
            self.assertEqual(db.execute('SELECT * FROM native_candles').fetchall(), before_candle)
            self.assertEqual(db.execute('SELECT * FROM feature_snapshots').fetchall(), before_snapshot)
            self.assertEqual(db.execute('SELECT next_open,last_batch_complete,last_recovery_error,recovery_failures,recovery_retry_after_ms FROM data_lanes').fetchone(), (180,0,None,0,None))
            self.assertEqual(db.execute('PRAGMA foreign_key_check').fetchall(), [])
            for statement in ['DELETE FROM native_candles','UPDATE feature_snapshots SET snapshot_json=\'{}\'']:
                with self.assertRaises(sqlite3.IntegrityError):
                    db.execute(statement)
                db.rollback()
            db.execute("INSERT INTO aligned_market_snapshots VALUES('aligned','prior-generation','EURUSD',180000,1,'new-engine',?,?,?,?,180001)",
                       (digest(frozen_input),digest(frozen_result),frozen_input,frozen_result))
            db.commit()
            for statement in ['DELETE FROM aligned_market_snapshots','UPDATE aligned_market_snapshots SET as_of_ms=180001']:
                with self.assertRaises(sqlite3.IntegrityError):
                    db.execute(statement)
                db.rollback()
