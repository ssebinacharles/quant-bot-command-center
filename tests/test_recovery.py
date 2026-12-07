import importlib.util
from pathlib import Path
import sqlite3
import tempfile
import unittest
ROOT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('database',ROOT/'tools/database.py')
dbtool=importlib.util.module_from_spec(spec);spec.loader.exec_module(dbtool)
class RecoveryTests(unittest.TestCase):
    def test_committed_wal_preserved_and_restore_paused(self):
        with tempfile.TemporaryDirectory() as td:
            source=Path(td)/'source.db';backup=Path(td)/'backup.db';restored=Path(td)/'restored.db'
            db=sqlite3.connect(source);db.execute('PRAGMA journal_mode=WAL');db.execute('PRAGMA foreign_keys=ON')
            for file in sorted((ROOT/'rust-backend/apps/snail-api/migrations').glob('*.sql')):db.executescript(file.read_text())
            db.execute("INSERT INTO paper_sim_account(id,initial_equity,balance,enabled,risk_percent,max_open_risk_percent,min_net_rr,max_positions,updated_at) VALUES(1,1000,940,1,0.25,1,1.5,1,1)")
            db.execute("INSERT INTO auth_sessions VALUES('hashed-test-token','test',9999999999,1)")
            db.execute("INSERT INTO risk_periods VALUES('DAY',1,1000)");db.commit()
            dbtool.transfer(source,backup)
            dbtool.transfer(backup,restored,True)
            out=sqlite3.connect(restored)
            self.assertEqual(out.execute('SELECT balance,enabled FROM paper_sim_account').fetchone(),(940,0))
            self.assertEqual(out.execute('SELECT COUNT(*) FROM auth_sessions').fetchone()[0],0)
            self.assertEqual(out.execute('SELECT anchor_equity FROM risk_periods').fetchone()[0],1000)
            self.assertEqual(out.execute('SELECT halted,revision FROM autonomy_control').fetchone(),(1,1))
            self.assertEqual(db.execute('SELECT enabled FROM paper_sim_account').fetchone()[0],1)
            with self.assertRaises(FileExistsError):dbtool.transfer(source,restored,True)
            out.close();db.close()
    def test_non_snail_database_rejected(self):
        with tempfile.TemporaryDirectory() as td:
            src=Path(td)/'source.db';dest=Path(td)/'dest.db';sqlite3.connect(src).close()
            with self.assertRaises(ValueError):dbtool.transfer(src,dest)
            self.assertFalse(dest.exists())
if __name__=='__main__':unittest.main()
