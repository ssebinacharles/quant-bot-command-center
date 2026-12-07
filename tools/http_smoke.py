#!/usr/bin/env python3
"""Exercise the actual compiled API on a new temporary database. No broker connection.
All market/account inputs are synthetic test fixtures. Never use a user ledger.
"""
from pathlib import Path
import json
import os
import secrets
import socket
import subprocess
import tempfile
import time
import urllib.request
import urllib.error
from intelligence_http_checks import run as intelligence_checks

ROOT=Path(__file__).resolve().parents[1]
SUFFIX='.exe' if os.name=='nt' else ''
BIN=ROOT/'rust-backend/target/debug'/('snail-api'+SUFFIX)
HASH=ROOT/'rust-backend/target/debug'/('snail-hash-password'+SUFFIX)

def main():
    require=lambda condition,label: check(condition,label)
    with tempfile.TemporaryDirectory(prefix='snail-http-fixture-') as temp:
        tmp=Path(temp)
        with socket.socket() as sock:sock.bind(('127.0.0.1',0));port=sock.getsockname()[1]
        password=secrets.token_hex(24);bridge=secrets.token_hex(32)
        hashed=subprocess.run([str(HASH),'--stdin'],input=password,text=True,capture_output=True,check=True).stdout.strip()
        env=os.environ.copy();env.update(SNAIL_LISTEN=f'127.0.0.1:{port}',DATABASE_URL='sqlite://'+(tmp/'test.db').as_posix(),
            SNAIL_ADMIN_USER='fixture-admin',SNAIL_ADMIN_PASSWORD_HASH=hashed,SNAIL_BRIDGE_TOKEN=bridge,
            MAX_TICK_AGE_MS='1000',RUST_LOG='warn')
        log=open(tmp/'server.log','w+')
        proc=subprocess.Popen([str(BIN)],cwd=tmp,env=env,stdout=log,stderr=subprocess.STDOUT)
        token=None
        opener=urllib.request.build_opener(urllib.request.ProxyHandler({}))
        def call(path,body=None,auth=True,feed=False,expected=200):
            headers={'Content-Type':'application/json'}
            if auth and token:headers['Authorization']='Bearer '+token
            if feed:headers['x-snail-bridge-token']=bridge
            req=urllib.request.Request(f'http://127.0.0.1:{port}'+path,headers=headers,
                    data=None if body is None else json.dumps(body).encode())
            try:
                with opener.open(req,timeout=8) as r:status,data=r.status,r.read()
            except urllib.error.HTTPError as e:status,data=e.code,e.read()
            assert status==expected,(path,status,expected,data.decode()[:400])
            return json.loads(data) if data else None
        try:
            for _ in range(150):
                try:call('/health/live',auth=False);break
                except (OSError,urllib.error.URLError):
                    if proc.poll() is not None:raise RuntimeError('API exited during startup')
                    time.sleep(.05)
            else:raise TimeoutError('API startup timed out')
            call('/api/alpha/system/',auth=False,expected=401)
            token=call('/api/auth/login/',{'username':'fixture-admin','password':password},auth=False)['token']
            call('/api/alpha/autonomy/',auth=False,expected=401)
            call('/health/ready',auth=False)
            require(call('/api/alpha/autonomy/')['entry_blocker'] is None,'supervisor is ready and autonomy status requires authentication')
            call('/api/alpha/operations/stop/',{'reason':'Stop before any account exists'})
            stopped=call('/api/alpha/autonomy/')
            require(stopped['entry_blocker']=='GLOBAL_STOP_LATCHED','global stop works before account setup')
            review={'reason':'Reviewed pre-setup stop test','expected_revision':stopped['global_stop']['revision']-1}
            call('/api/alpha/autonomy/recover/',review,expected=400)
            review['expected_revision']+=1
            call('/api/alpha/autonomy/recover/',review)
            require(call('/api/alpha/autonomy/')['entry_blocker'] is None,'review requires current stop revision')
            intelligence_snapshot,intelligence_config=intelligence_checks(call,tmp/'test.db')
            system=call('/api/alpha/system/')
            require(system['version']==json.loads((ROOT/'frontend/package.json').read_text())['version'],'compiled API matches source release version')
            require(system['live_available'] is False and system['release_gates']['live_ready'] is False,'auth and live prohibition')
            setup={'initial_equity':1000,'risk_percent':.25,'max_open_risk_percent':1,'min_net_rr':1.5,'max_positions':1}
            call('/api/alpha/paper/setup/',setup,expected=201)
            call('/api/alpha/paper/setup/',setup,expected=409)
            call('/api/alpha/paper/enable/',{'enabled':True},expected=400)
            policy=json.loads((ROOT/'rust-backend/examples/operating_policy.example.json').read_text())
            call('/api/alpha/operations/policy/',policy)
            require(call('/api/alpha/paper/status/')['account']['enabled'] is False,'immutable paused setup and required policy')
            spec=json.loads((ROOT/'rust-backend/examples/replay_config.example.json').read_text())['specs'][0]
            call('/api/alpha/paper/symbols/',spec)
            now=int(time.time()*1000)
            snap={'terminal_time_ms':now,'account_login':'fixture-only','server':'TEST-DEMO','currency':'USD',
                  'balance':1000,'equity':1000,'margin':0,'free_margin':1000,'margin_level':0,'connected':True,'trade_allowed':True,
                  'symbols':[spec],'positions':[],'trade_mode':'DEMO','pending_orders':0}
            call('/api/bridge/broker/snapshot',snap,auth=False,expected=403)
            call('/api/bridge/broker/snapshot',snap,auth=False,feed=True)
            require(call('/api/bridge/broker/snapshot',snap,auth=False,feed=True)['status']=='DUPLICATE','telemetry idempotency')
            changed=dict(snap,equity=999)
            call('/api/bridge/broker/snapshot',changed,auth=False,feed=True,expected=409)
            q={'symbol':'EURUSD','event_time_ms':int(time.time()*1000),'bid':1.1,'ask':1.1001}
            call('/api/bridge/market/tick',q,auth=False,feed=True)
            time.sleep(1.1)
            require(call('/api/bridge/market/tick',q,auth=False,feed=True)['status']=='DUPLICATE','late identical tick retry cannot refresh feed')
            q['ask']=1.1002
            call('/api/bridge/market/tick',q,auth=False,feed=True,expected=422)
            t=int(time.time())//60*60-60
            def bar(ts):return {'symbol':'EURUSD','timeframe':'M1','timestamp':ts,'open':1.1,'high':1.101,'low':1.099,'close':1.1,'tick_volume':100,'spread_points':10}
            call('/api/bridge/market/history',[bar(t-i*60) for i in range(240,0,-1)],auth=False,feed=True,expected=200)
            c=call('/api/bridge/market/candle',bar(t),auth=False,feed=True)
            require(c['status']=='RECORDED','history warmup plus one audited closed candle')
            call('/api/alpha/demo/setup/',{'account_login':'fixture-only','server':'TEST-DEMO','currency':'USD',
                'executor_id':'fixture','risk_percent':.1,'daily_loss_percent':1,'weekly_loss_percent':3,'max_drawdown_percent':5,'acknowledge_demo_only':True},expected=400)
            require(call('/api/alpha/demo/')['commands']==[],'demo cannot enable without qualified evidence')
            plan=json.loads((ROOT/'rust-backend/examples/research_plan.example.json').read_text())
            plan.update(train_minutes=240,test_minutes=120,holdout_minutes=120)
            payload={'plan':plan,'bars':[bar(1700000040+i*60) for i in range(600)]}
            job=call('/api/alpha/research/jobs/',payload,expected=202)['id']
            require(call('/api/alpha/research/jobs/',payload,expected=202)['id']==job,'reproducible job identity')
            for _ in range(120):
                report=call('/api/alpha/research/jobs/'+job)
                if report['status'] in ('COMPLETE','FAILED'):break
                time.sleep(.25)
            require(report['status']=='COMPLETE',f"research worker completes ({report.get('error')})")
            require(report['report']['paper_candidate_qualified'] is False,'synthetic research cannot qualify')
            causality=report['report']['causality']
            require(causality['passed'] and len(causality['cutoffs'])==3,'research includes sampled prefix causality diagnostic')
            call('/api/alpha/research/activate/',{'job_id':job,'acknowledge_paper_only':True,'reason':'Review of synthetic test fixture'},expected=400)
            plan['dataset_kind']='OPERATOR_REPORTED_BROKER'
            call('/api/alpha/research/schedule/',{'plan':plan,'every_seconds':86400})
            call('/api/alpha/research/schedule/disable/',{})
            require(call('/api/alpha/system/')['schedule']['enabled'] is False,'scheduled research can be disabled')
            call('/api/alpha/operations/stop/',{'reason':'HTTP fixture emergency stop'})
            require(call('/api/alpha/paper/status/')['account']['halted'] is True,'emergency stop is persistent')
            stopped=call('/api/alpha/autonomy/')
            assert stopped['entry_blocker']=='GLOBAL_STOP_LATCHED'
            call('/api/alpha/autonomy/recover/',{'reason':'Reviewed end-of-test global stop','expected_revision':stopped['global_stop']['revision']})
            paper=call('/api/alpha/paper/status/')['account']
            require(paper['halted'] and not paper['enabled'],'clearing global stop cannot restart a halted account')
            second=subprocess.run([str(BIN)],cwd=tmp,env=env,capture_output=True,text=True,timeout=8)
            require(second.returncode!=0 and 'already owned' in second.stderr+second.stdout,'second API cannot own the same ledger')
            proc.terminate();proc.wait(timeout=8)
            proc=subprocess.Popen([str(BIN)],cwd=tmp,env=env,stdout=log,stderr=subprocess.STDOUT)
            for _ in range(150):
                try:call('/health/live',auth=False);break
                except (OSError,urllib.error.URLError):time.sleep(.05)
            else:raise TimeoutError('Restart timed out')
            require(call('/api/alpha/intelligence/')['config_id']==intelligence_config,'v1.1 configuration survives process restart')
            require(call('/api/alpha/intelligence/snapshots/'+intelligence_snapshot+'/replay')['passed'],'v1.1 immutable snapshot replays after process restart')
            call('/api/auth/logout/',{},expected=204)
            call('/api/alpha/system/',expected=401)
            print('PASS: logout revokes the session')
            print('HTTP_SMOKE_PASSED — synthetic fixtures only; no broker calls')
        finally:
            proc.terminate()
            try:proc.wait(timeout=8)
            except subprocess.TimeoutExpired:proc.kill();proc.wait()
            log.close()

def check(ok,label):
    if not ok:raise AssertionError(label)
    print('PASS: '+label,flush=True)

if __name__=='__main__':main()
