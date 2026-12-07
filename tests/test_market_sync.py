import importlib.util
from pathlib import Path
from types import SimpleNamespace as Obj
import unittest

spec=importlib.util.spec_from_file_location('mt5_history',Path(__file__).resolve().parents[1]/'market-sync/mt5_history.py')
worker=importlib.util.module_from_spec(spec);spec.loader.exec_module(worker)

def fixture():
    lane={'symbol':'EURUSD','broker_symbol':'EURUSDm','timeframe':'M1','seconds':60,'point_size':.00001,'requests':[{'from_open':120,'to_open':180}]}
    rate={'time':120,'open':1.1,'high':1.2,'low':1.,'close':1.15,'tick_volume':10,'spread':5}
    mt5=Obj(TIMEFRAME_M1=1,symbol_select=lambda *_:True,symbol_info=lambda _:Obj(point=.00001),copy_rates_range=lambda *_:[rate],
            terminal_info=lambda:Obj(connected=True),account_info=lambda:Obj(server='TEST',login=1),last_error=lambda:(-1,'unavailable'))
    return lane,rate,mt5

class MarketSyncTests(unittest.TestCase):
    def test_utc_range_alias_and_closed_candle(self):
        lane,rate,mt5=fixture();calls=[]
        def fetch(*args):calls.append(args);return [dict(rate,time=180),rate]
        mt5.copy_rates_range=fetch
        rows=worker.fetch_bars(mt5,lane,lane['requests'][0],180000)
        self.assertEqual([r['timestamp'] for r in rows],[120])
        self.assertEqual(rows[0]['symbol'],'EURUSD');self.assertEqual(calls[0][0],'EURUSDm')
        self.assertEqual(calls[0][2].utcoffset().total_seconds(),0)
    def test_missing_history_is_error_not_empty_success(self):
        lane,_,mt5=fixture();mt5.copy_rates_range=lambda *_:None
        with self.assertRaisesRegex(RuntimeError,'unavailable'):worker.fetch_bars(mt5,lane,lane['requests'][0],240000)
    def test_wrong_point_size_is_rejected(self):
        lane,_,mt5=fixture();mt5.symbol_info=lambda _:Obj(point=.001)
        with self.assertRaisesRegex(RuntimeError,'point size'):worker.fetch_bars(mt5,lane,lane['requests'][0],240000)
    def test_wrong_terminal_identity(self):
        _,_,mt5=fixture()
        with self.assertRaisesRegex(RuntimeError,'identity'):worker.verify_terminal(mt5,'DIFFERENT')
        with self.assertRaisesRegex(RuntimeError,'identity'):worker.verify_terminal(mt5,'TEST',2)
    def test_partial_and_empty_ranges_are_reported_for_server_gap_recovery(self):
        lane,_,mt5=fixture();mt5.copy_rates_range=lambda *_:[];calls=[]
        api=Obj(call=lambda path,body:calls.append(body) or {'last_error':'NO_BARS_RETURNED'})
        result=worker.sync_lane(api,mt5,{'config_id':'id','source_id':'test','as_of_ms':240000},lane,'TEST')
        self.assertFalse(result['ok']);self.assertEqual(calls[0]['bars'],[]);self.assertIn('NO_BARS',result['errors'][0]);self.assertEqual(len(calls),1)
    def test_tail_is_attempted_after_history_failure(self):
        lane,rate,mt5=fixture();lane['requests'].append({'from_open':240,'to_open':240})
        def fetch(_sym,_tf,start,_end):
            if start.timestamp()==120:raise RuntimeError('old range missing')
            return [dict(rate,time=240)]
        mt5.copy_rates_range=fetch;calls=[];api=Obj(call=lambda path,body:calls.append(body) or {'last_error':None})
        result=worker.sync_lane(api,mt5,{'config_id':'id','source_id':'test','as_of_ms':300000},lane,'TEST')
        self.assertFalse(result['ok']);self.assertEqual(calls[0]['bars'][0]['timestamp'],240)
        self.assertIn('old range missing',calls[-1]['error'])
    def test_remote_plaintext_or_url_secrets_are_rejected(self):
        for url in ['http://example.com','https://user:pass@example.com','https://example.com/?token=bad']:
            with self.assertRaises(ValueError):worker.Api(url,'x'*32)
    def test_no_order_api_in_worker(self):
        import ast
        tree=ast.parse(Path(worker.__file__).read_text())
        names={node.attr for node in ast.walk(tree) if isinstance(node,ast.Attribute) and isinstance(node.value,ast.Name) and node.value.id=='mt5'}
        self.assertFalse(names & {'order_send','order_check','orders_get'})

    def test_nonempty_partial_batch_does_not_report_recovery_success(self):
        lane,_,mt5=fixture()
        api=Obj(call=lambda *_:{'batch_complete':False,'batch_error':'PARTIAL_HISTORY_BATCH','recovery_complete':False})
        result=worker.sync_lane(api,mt5,{'config_id':'id','source_id':'test','as_of_ms':240000},lane,'TEST')
        self.assertFalse(result['ok']);self.assertFalse(result['recovery_complete'])
        self.assertIn('PARTIAL_HISTORY_BATCH',result['errors'][0])
    def test_persistent_server_backoff_allows_tail_after_worker_restart(self):
        lane,rate,mt5=fixture()
        lane['requests'][0].update(purpose='RECOVERY',not_before_ms=400000)
        lane['requests'].append({'purpose':'TAIL','from_open':240,'to_open':240})
        mt5.copy_rates_range=lambda *_:[dict(rate,time=240)]
        calls=[];api=Obj(call=lambda path,body:calls.append(body) or {'batch_complete':True,'batch_error':None,'last_error':'older gap','recovery_complete':False})
        result=worker.sync_lane(api,mt5,{'config_id':'id','source_id':'test','as_of_ms':300000},lane,'TEST')
        self.assertEqual(result['deferred'],['RECOVERY']);self.assertTrue(result['ok'])
        self.assertEqual([r['purpose'] for r in calls],['TAIL'])
        self.assertFalse(result['recovery_complete'])
    def test_local_backoff_is_per_purpose_and_exponential(self):
        lane,rate,mt5=fixture();lane['requests'][0]['purpose']='RECOVERY'
        lane['requests'].append({'purpose':'TAIL','from_open':240,'to_open':240})
        calls=[]
        def fetch(_sym,_tf,start,_end):
            calls.append(int(start.timestamp()))
            if start.timestamp()==120:raise RuntimeError('history gap')
            return [dict(rate,time=240)]
        mt5.copy_rates_range=fetch
        api=Obj(call=lambda *_:{'batch_complete':True,'batch_error':None,'recovery_complete':False})
        plan={'config_id':'id','source_id':'test','as_of_ms':300000};retry={}
        worker.sync_lane(api,mt5,plan,lane,'TEST',retry=retry,clock=lambda:10)
        key=('id','EURUSD','M1','RECOVERY');self.assertEqual(retry[key],(1,12))
        result=worker.sync_lane(api,mt5,plan,lane,'TEST',retry=retry,clock=lambda:11)
        self.assertEqual(calls,[120,240,240]);self.assertEqual(result['deferred'],['RECOVERY'])
        worker.sync_lane(api,mt5,plan,lane,'TEST',retry=retry,clock=lambda:12)
        self.assertEqual(retry[key],(2,16))
