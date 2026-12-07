#!/usr/bin/env python3
"""Consistent SQLite backup and restore to a NEW, paused database.
Stop all execution processes before restore. Never run both databases for one account.
Uses SQLite backup(), including committed WAL data, rather than file copying.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import sqlite3

REQUIRED={'paper_sim_account','paper_trades','risk_periods','demo_mandate','broker_commands','broker_events','broker_deals','research_jobs','service_state'}

def verify(db):
    result=db.execute('PRAGMA integrity_check').fetchall()
    if result != [('ok',)]:raise ValueError(f'Integrity failed: {result[:3]}')
    if db.execute('PRAGMA foreign_key_check').fetchall():raise ValueError('Foreign key violations')
    tables={r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type='table'")}
    if not REQUIRED<=tables:raise ValueError('Not a v0.9+ Snail AI database')


def transfer(source, destination, restore=False):
    source,destination=Path(source).resolve(),Path(destination).resolve()
    if not source.is_file():raise ValueError('Source database missing')
    if source==destination:raise ValueError('Source and destination must differ')
    # Reject overwrite atomically, not exists()+open(). Restrictive on Unix.
    fd=os.open(destination,os.O_CREAT|os.O_EXCL|os.O_WRONLY,0o600)
    os.close(fd)
    try:
        src=sqlite3.connect(source.as_uri()+'?mode=ro',uri=True)
        dst=sqlite3.connect(destination)
        try:
            src.backup(dst)
            dst.execute('PRAGMA foreign_keys=ON')
            verify(dst)
            if restore:
                with dst:
                    dst.execute('DELETE FROM auth_sessions')
                    dst.execute('UPDATE paper_sim_account SET enabled=0')
                    dst.execute("UPDATE paper_intents SET status='REJECTED',reason='Database restored; do not replay' WHERE status='PENDING'")
                    dst.execute("UPDATE demo_mandate SET enabled=0,halt_reason='Restore requires reconciliation and operator review'")
                    dst.execute("UPDATE broker_commands SET status='EXPIRED',detail='Restore before dispatch' WHERE status='READY'")
                    dst.execute("UPDATE broker_commands SET status='UNKNOWN',detail='Restore requires broker reconciliation; never resend' WHERE status='DISPATCHED'")
                    dst.execute("UPDATE research_jobs SET status='QUEUED' WHERE status='RUNNING'")
                    dst.execute('UPDATE research_schedule SET enabled=0')
                    if dst.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='autonomy_control'").fetchone():
                        dst.execute("UPDATE autonomy_control SET halted=1,revision=revision+1,reason='Restore requires reconciliation and operator review'")
                        dst.execute('UPDATE service_state SET last_watchdog_ms=NULL')
                verify(dst)
            dst.execute('PRAGMA wal_checkpoint(TRUNCATE)')
        finally:
            src.close();dst.close()
        return {'file':str(destination),'sha256':hashlib.sha256(destination.read_bytes()).hexdigest(),
                'restored_paused':restore,'tokens_revoked':restore}
    except Exception:
        destination.unlink(missing_ok=True)
        raise


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('operation',choices=['backup','restore','verify'])
    p.add_argument('source',type=Path)
    p.add_argument('destination',type=Path,nargs='?')
    a=p.parse_args()
    if a.operation=='verify':
        db=sqlite3.connect(a.source.resolve().as_uri()+'?mode=ro',uri=True)
        try:verify(db)
        finally:db.close()
        print('Database integrity and references passed')
    else:
        if not a.destination:p.error('Destination required; it must not exist')
        print(json.dumps(transfer(a.source,a.destination,a.operation=='restore'),indent=2))

if __name__=='__main__':main()
