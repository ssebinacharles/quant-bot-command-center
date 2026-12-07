"""Compiled-service acceptance checks for v1.1, using synthetic data only."""
import copy
import sqlite3
import time


def run(call, db_path):
    def check(condition, label):
        assert condition, label
        print('PASS: v1.1 '+label, flush=True)
    call('/api/alpha/intelligence/', auth=False, expected=401)
    call('/api/bridge/intelligence/plan', auth=False, expected=403)
    assert not call('/api/alpha/intelligence/')['configured']
    frames={'M1':60,'M5':300,'M15':900,'H1':3600,'H4':14400,'D1':86400}
    config={'source_id':'SYNTHETIC-HTTP-TEST','history_bars':240,'markets':[
        {'symbol':symbol,'broker_symbol':symbol,'point_size':.00001,
         'timeframes':[{'timeframe':tf,'offset_seconds':0} for tf in frames],
         'windows':[{'start_minute':0,'end_minute':10080}],'closures':[]} for symbol in ['EURUSD','TESTUSD']]}
    bad=copy.deepcopy(config);bad['markets'][0]['timeframes'].append({'timeframe':'M1','offset_seconds':0})
    call('/api/alpha/intelligence/config/',{'expected_config_id':None,'config':bad},expected=400)
    configured=call('/api/alpha/intelligence/config/',{'expected_config_id':None,'config':config})
    cid=configured['config_id']
    check(call('/api/alpha/intelligence/')['config_id']==cid,'authenticated, versioned six-timeframe contracts for two markets')
    call('/api/alpha/intelligence/config/',{'expected_config_id':None,'config':config},expected=409)
    plan=call('/api/bridge/intelligence/plan',auth=False,feed=True)
    check(len(plan['lanes'])==12,'synchronization plans cover every configured market and timeframe')
    old_decisions=call('/api/alpha/decisions/')
    hole=None; last_body=None; gapped_body=None
    for lane in plan['lanes']:
        d=lane['seconds'];req=lane['requests'][0]
        rows=[]
        for i,ts in enumerate(range(req['from_open'],req['to_open']+1,d)):
            price=1.1+(i%10)*.00001
            rows.append({'symbol':lane['symbol'],'timeframe':lane['timeframe'],'timestamp':ts,
                         'open':price,'high':price+.001,'low':price-.001,'close':price+.0001,'tick_volume':100,'spread_points':10})
        body={'config_id':cid,'source_id':config['source_id'],'symbol':lane['symbol'],'timeframe':lane['timeframe'],
              'from_open':req['from_open'],'to_open':req['to_open'],'bars':rows,'error':None}
        if lane['symbol']=='EURUSD' and lane['timeframe']=='M1':
            hole=copy.deepcopy(body);missing=body['bars'].pop(100);hole.update(from_open=missing['timestamp'],to_open=missing['timestamp'],bars=[missing]);gapped_body=copy.deepcopy(body)
        response=call('/api/bridge/intelligence/batch',body,auth=False,feed=True)
        assert response['broker_execution_authorized'] is False
        last_body=body
    state=call('/api/alpha/intelligence/')
    check(len(state['lanes'])==12 and sum(l['snapshot']['readiness']=='READY' for l in state['lanes'])==11,'all feature families compute from real API records; a gap blocks its lane')
    missing_lane=next(l for l in state['lanes'] if l['symbol']=='EURUSD' and l['timeframe']=='M1')
    check(missing_lane['last_batch_complete'] is False and 'PARTIAL_HISTORY_BATCH' in missing_lane['last_error'],'partial nonempty batch is recorded without claiming complete requested history')
    retry_at=missing_lane['recovery_retry_after_ms']
    pending_plan=call('/api/bridge/intelligence/plan',auth=False,feed=True)
    pending=next(l for l in pending_plan['lanes'] if l['symbol']=='EURUSD' and l['timeframe']=='M1')
    check(pending['requests'][0]['not_before_ms']==retry_at and pending['recovery_failures']==1,'durable recovery retry deadline is supplied after partial ingestion')
    tail=copy.deepcopy(gapped_body);latest=tail['bars'][-1]
    tail.update(from_open=latest['timestamp'],to_open=latest['timestamp'],bars=[latest],purpose='TAIL')
    tail_response=call('/api/bridge/intelligence/batch',tail,auth=False,feed=True)
    check(tail_response['batch_complete'] and not tail_response['recovery_complete'] and tail_response['recovery_retry_after_ms']==retry_at and tail_response['recovery_failures']==1,'successful latest-bar batch preserves an older recovery failure and its backoff')
    call('/api/alpha/intelligence/aligned/',auth=False,expected=401)
    aligned_frozen=call('/api/alpha/intelligence/aligned/',{'symbol':'EURUSD'})
    check(aligned_frozen['snapshot']['readiness']=='BLOCKED' and aligned_frozen['snapshot']['required_ready']==5,'common-cutoff snapshot abstains for one missing required timeframe')
    aligned_query={'symbol':'EURUSD','as_of_ms':aligned_frozen['snapshot']['as_of_ms'],'knowledge_sequence':aligned_frozen['snapshot']['knowledge_sequence']}

    check(missing_lane['next_recovery_open']==hole['from_open'] and not missing_lane['history_complete'],'persistent recovery cursor stops at the missing bar')
    frozen=call('/api/alpha/intelligence/snapshots/',{'symbol':'EURUSD','timeframe':'M1'})
    check(frozen['snapshot']['readiness']=='BLOCKED','incomplete point-in-time snapshot is retained with its blockers')
    q={'symbol':'EURUSD','timeframe':'M1','as_of_ms':frozen['snapshot']['as_of_ms'],'knowledge_sequence':frozen['snapshot']['knowledge_sequence']}
    time.sleep(.003)
    check(call('/api/bridge/intelligence/batch',hole,auth=False,feed=True)['recovery_complete'],'late recovery advances the cursor only after filling the gap')
    check(call('/api/alpha/intelligence/snapshots/',q)['id']==frozen['id'],'late gap repair cannot rewrite an earlier point-in-time snapshot')
    old=call('/api/alpha/intelligence/snapshots/'+frozen['id']+'/replay')
    check(old['passed'] and old['snapshot']['readiness']=='BLOCKED','serialized immutable inputs reproduce the original blocked result exactly')
    new=call('/api/alpha/intelligence/snapshots/',{'symbol':'EURUSD','timeframe':'M1'})
    # Rare minute rollover can make the current snapshot require one new bar; recover from the plan.
    if new['snapshot']['readiness']!='READY':
        refreshed=call('/api/bridge/intelligence/plan',auth=False,feed=True)
        lane=next(l for l in refreshed['lanes'] if l['symbol']=='EURUSD' and l['timeframe']=='M1')
        for req in lane['requests']:
            b=copy.deepcopy(hole);b.update(from_open=req['from_open'],to_open=req['to_open'],bars=[])
            for ts in range(req['from_open'],req['to_open']+1,60):
                candle=copy.deepcopy(hole['bars'][0]);candle['timestamp']=ts;b['bars'].append(candle)
            call('/api/bridge/intelligence/batch',b,auth=False,feed=True)
        new=call('/api/alpha/intelligence/snapshots/',{'symbol':'EURUSD','timeframe':'M1'})
    check(new['snapshot']['readiness']=='READY' and new['id']!=frozen['id'],'later knowledge yields a new ready snapshot')
    check(call('/api/alpha/intelligence/aligned/',aligned_query)['id']==aligned_frozen['id'],'late repair does not rewrite a frozen aligned snapshot')
    aligned_old=call('/api/alpha/intelligence/aligned/'+aligned_frozen['id']+'/replay')
    check(aligned_old['passed'] and aligned_old['snapshot']['readiness']=='BLOCKED','blocked aligned evidence replays exactly after history recovery')
    aligned_new=call('/api/alpha/intelligence/aligned/',{'symbol':'EURUSD'})
    check(aligned_new['snapshot']['readiness']=='READY' and len(aligned_new['snapshot']['frames'])==6,'all six native frames share one ready decision cutoff and knowledge ceiling')
    check(all(f['snapshot']['as_of_ms']==aligned_new['snapshot']['as_of_ms'] and f['snapshot']['knowledge_sequence']==aligned_new['snapshot']['knowledge_sequence'] for f in aligned_new['snapshot']['frames']),'aligned per-frame evidence uses the same frozen cutoff and observation sequence')
    aligned_replay=call('/api/alpha/intelligence/aligned/'+aligned_new['id']+'/replay')
    check(aligned_replay['passed'] and not aligned_replay['snapshot']['broker_execution_authorized'],'aligned ready replay verifies both hashes and grants no order authority')
    metadata=call('/api/alpha/intelligence/aligned/?symbol=EURUSD')['results']
    check(any(r['id']==aligned_frozen['id'] for r in metadata) and len(call('/api/alpha/intelligence/')['aligned_snapshots'])==1,'aligned evidence history and current status use persisted API records')
    call('/api/alpha/intelligence/aligned/',{'symbol':'EURUSD','required_timeframes':['M1','M1']},expected=400)
    missing_feature=call('/api/alpha/intelligence/aligned/',{'symbol':'EURUSD','required_features':['missing-feature']})
    check(missing_feature['snapshot']['readiness']=='BLOCKED','unknown required features never become automatic approval')
    replay=call('/api/alpha/intelligence/snapshots/'+new['id']+'/replay')
    check(replay['passed'] and len(replay['snapshot']['strategies'])==2,'ready feature/regime/strategy snapshot replays with matching input and output hashes')
    assert all(not m['broker_execution_authorized'] for m in replay['snapshot']['strategies'])
    with sqlite3.connect(db_path) as db:
        before=db.execute('SELECT observed_at_ms FROM native_candles WHERE config_id=? AND symbol=? AND timeframe=? AND open_time=?',
                          (cid,hole['symbol'],hole['timeframe'],hole['from_open'])).fetchone()[0]
    dupe=call('/api/bridge/intelligence/batch',hole,auth=False,feed=True)
    check(dupe['inserted']==0 and dupe['duplicates']==1,'duplicate delivery is idempotent')
    with sqlite3.connect(db_path) as db:
        after=db.execute('SELECT observed_at_ms FROM native_candles WHERE config_id=? AND symbol=? AND timeframe=? AND open_time=?',
                         (cid,hole['symbol'],hole['timeframe'],hole['from_open'])).fetchone()[0]
        check(before==after,'duplicate retries cannot refresh the original knowledge timestamp')
        try:db.execute('UPDATE native_candles SET observed_at_ms=observed_at_ms+1')
        except sqlite3.IntegrityError:pass
        else:raise AssertionError('SQL history mutation was accepted')
        db.rollback()
        try:db.execute('DELETE FROM feature_snapshots')
        except sqlite3.IntegrityError:pass
        else:raise AssertionError('SQL snapshot deletion was accepted')
        db.rollback()
        for statement in ["DELETE FROM aligned_market_snapshots","UPDATE aligned_market_snapshots SET as_of_ms=as_of_ms+1"]:
            try:db.execute(statement)
            except sqlite3.IntegrityError:pass
            else:raise AssertionError('Aligned evidence mutation was accepted')
            db.rollback()
        check(True,'aligned evidence cannot be overwritten or deleted through SQL')
    conflict=copy.deepcopy(hole);conflict['bars'][0]['close']+=.00001
    call('/api/bridge/intelligence/batch',conflict,auth=False,feed=True,expected=409)
    future=copy.deepcopy(hole);future['from_open']=int(time.time())//60*60;future['to_open']=future['from_open'];future['bars'][0]['timestamp']=future['from_open']
    call('/api/bridge/intelligence/batch',future,auth=False,feed=True,expected=400)
    mismatch=copy.deepcopy(hole);mismatch['bars'][0]['symbol']='TESTUSD'
    call('/api/bridge/intelligence/batch',mismatch,auth=False,feed=True,expected=400)
    check(True,'conflicting, unclosed and mixed-market data are rejected')
    empty=copy.deepcopy(last_body);empty.update(bars=[],error='fixture terminal disconnected')
    call('/api/bridge/intelligence/batch',empty,auth=False,feed=True)
    status=call('/api/alpha/intelligence/')
    lane=next(l for l in status['lanes'] if l['symbol']==empty['symbol'] and l['timeframe']==empty['timeframe'])
    check(lane['last_error']=='fixture terminal disconnected' and lane['consecutive_failures']==1,'synchronization failures are visible on the real status API')
    check(call('/api/alpha/decisions/')==old_decisions and call('/api/alpha/demo/')['commands']==[],'historical synchronization never enters the trading or demo-command queues')
    records=call('/api/alpha/intelligence/snapshots/?symbol=EURUSD&timeframe=M1')['results']
    check(any(r['id']==frozen['id'] for r in records),'snapshot evidence is queryable for dashboard review')
    revised=copy.deepcopy(config);revised['source_id']='SYNTHETIC-HTTP-TEST-v2'
    next_config=call('/api/alpha/intelligence/config/',{'expected_config_id':cid,'config':revised})
    check(next_config['config_id']!=cid,'configuration change creates an isolated dataset generation')
    call('/api/bridge/intelligence/batch',hole,auth=False,feed=True,expected=409)
    check(call('/api/alpha/intelligence/snapshots/'+new['id']+'/replay')['passed'],'previous-generation evidence survives configuration changes')
    check(call('/api/alpha/intelligence/aligned/'+aligned_new['id']+'/replay')['passed'],'previous-generation aligned evidence survives configuration changes')
    fresh_plan=call('/api/bridge/intelligence/plan',auth=False,feed=True)
    fresh_lane=next(l for l in fresh_plan['lanes'] if l['symbol']=='EURUSD' and l['timeframe']=='M1')
    req=fresh_lane['requests'][0]
    candle=copy.deepcopy(hole['bars'][0]);candle['timestamp']=req['from_open']
    bad_candle=copy.deepcopy(candle);bad_candle['timestamp']+=60;bad_candle['high']=0
    rollback_body={'config_id':next_config['config_id'],'source_id':revised['source_id'],'symbol':'EURUSD','timeframe':'M1',
                   'from_open':req['from_open'],'to_open':req['from_open']+60,'bars':[candle,bad_candle],'error':None,'purpose':'RECOVERY'}
    call('/api/bridge/intelligence/batch',rollback_body,auth=False,feed=True,expected=400)
    with sqlite3.connect(db_path) as db:
        count=db.execute('SELECT COUNT(*) FROM native_candles WHERE config_id=?',(next_config['config_id'],)).fetchone()[0]
        cursor=db.execute("SELECT next_open FROM data_lanes WHERE config_id=? AND symbol='EURUSD' AND timeframe='M1'",(next_config['config_id'],)).fetchone()[0]
    check(count==0 and cursor==req['from_open'],'a later invalid candle rolls back earlier inserts and cannot advance recovery')
    return new['id'],next_config['config_id']
