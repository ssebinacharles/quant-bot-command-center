import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from types import SimpleNamespace as Obj

ROOT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('mt5_demo',ROOT/'broker-adapter/mt5_demo.py')
adapter=importlib.util.module_from_spec(spec);spec.loader.exec_module(adapter)

class AdapterFaultTests(unittest.TestCase):
    def test_lost_send_response_is_not_retried(self):
        with tempfile.TemporaryDirectory() as tmp:
            j=adapter.Journal(Path(tmp)/'journal.db')
            calls=[]
            def send(_):
                calls.append(1)
                raise TimeoutError('lost response')
            mt5=Obj(order_send=send)
            c={'id':7,'expires_at_ms':adapter.now_ms()+3000}
            with patch.object(adapter,'build_request',return_value={}),patch.object(adapter,'identity'):
                self.assertEqual(adapter.dispatch(mt5,{},j,c),'ATTEMPTED')
                self.assertEqual(adapter.dispatch(mt5,{},j,c),'ALREADY_RESERVED')
                j.close(); j=adapter.Journal(Path(tmp)/'journal.db')
                self.assertEqual(adapter.dispatch(mt5,{},j,c),'ALREADY_RESERVED')
            self.assertEqual(len(calls),1);j.close()

    def test_preflight_never_sends(self):
        with tempfile.TemporaryDirectory() as tmp:
            j=adapter.Journal(Path(tmp)/'journal.db')
            with patch.object(adapter,'build_request',side_effect=ValueError('risk')):
                self.assertEqual(adapter.dispatch(Obj(),{},j,{'id':1}),'NOT_SENT')
            self.assertEqual(j.state(1),'NOT_SENT');j.close()

    def test_reserved_before_send(self):
        with tempfile.TemporaryDirectory() as tmp:
            j=adapter.Journal(Path(tmp)/'journal.db')
            def send(_):
                self.assertEqual(j.state(1),'RESERVED')
                return None
            with patch.object(adapter,'build_request',return_value={}),patch.object(adapter,'identity'):
                adapter.dispatch(Obj(order_send=send),{},j,{'id':1,'expires_at_ms':adapter.now_ms()+1000})
            self.assertEqual(j.state(1),'ATTEMPTED');j.close()

    def test_real_account_refused(self):
        mt5=Obj(ACCOUNT_TRADE_MODE_DEMO=0,account_info=lambda:Obj(trade_mode=2),terminal_info=lambda:Obj())
        with self.assertRaisesRegex(ValueError,'REAL'):
            adapter.identity(mt5,{})

    def test_execution_disabled(self):
        with self.assertRaisesRegex(ValueError,'disabled'):
            adapter.build_request(Obj(),{'execute_demo':False},{})

    def test_network_scope(self):
        for url in ['https://example.com','http://localhost:8000','http://127.0.0.1:8000?token=bad','http://user:pass@127.0.0.1']:
            with self.assertRaises(ValueError):adapter.Client(url,'x'*32)
        adapter.Client('http://127.0.0.1:8000','x'*32)

    def test_journal_excludes_second_process_handle(self):
        with tempfile.TemporaryDirectory() as tmp:
            j=adapter.Journal(Path(tmp)/'journal.db')
            with self.assertRaises(OSError):adapter.Journal(Path(tmp)/'journal.db')
            j.close()


class RequestGuardTests(unittest.TestCase):
    def fixture(self):
        a=Obj(trade_mode=0,login=123,server='DEMO',currency='USD',trade_allowed=True,trade_expert=True,equity=10000,margin_free=10000)
        s=Obj(trade_exemode=1,trade_mode=4,point=.00001,trade_tick_size=.00001,volume_min=.01,volume_max=100,volume_step=.01,trade_stops_level=10)
        q=Obj(time_msc=adapter.now_ms(),bid=1.1,ask=1.1002)
        m=Obj(ACCOUNT_TRADE_MODE_DEMO=0,SYMBOL_TRADE_EXECUTION_REQUEST=0,SYMBOL_TRADE_EXECUTION_INSTANT=1,SYMBOL_TRADE_MODE_FULL=4,
            ORDER_TYPE_BUY=0,ORDER_TYPE_SELL=1,TRADE_ACTION_DEAL=1,ORDER_TIME_GTC=0,ORDER_FILLING_FOK=0,
            account_info=lambda:a,terminal_info=lambda:Obj(connected=True,trade_allowed=True),
            positions_get=lambda:(),orders_get=lambda:(),symbol_info=lambda _:s,symbol_info_tick=lambda _:q,
            order_calc_profit=lambda typ,sym,vol,entry,exit:(exit-entry)*100000*vol*(1 if typ==0 else -1),
            order_calc_margin=lambda *args:10,order_check=lambda req:Obj(retcode=0))
        cfg={'execute_demo':True,'account_login':'123','server':'DEMO','currency':'USD','executor_id':'test','engine_hash':'fixture','symbols':['EURUSD'],'max_risk_percent':.25}
        c=dict(cfg,id=1,magic=8700000001,symbol='EURUSD',side='BUY',volume=.01,entry=1.1002,stop=1.099,target=1.103,
            max_loss=2,expires_at_ms=adapter.now_ms()+3000,commission_per_lot=7,slippage_ticks=0,tick_size=.00001,min_net_rr=1.5)
        return m,cfg,c,s,q

    def test_native_protection_and_fok(self):
        m,cfg,c,_,_=self.fixture();req=adapter.build_request(m,cfg,c)
        self.assertEqual((req['sl'],req['tp'],req['type_filling']),(c['stop'],c['target'],m.ORDER_FILLING_FOK))

    def test_adverse_price_and_stale_tick_rejected(self):
        m,cfg,c,_,q=self.fixture();q.ask=1.1003
        with self.assertRaisesRegex(ValueError,'Adverse entry'):adapter.build_request(m,cfg,c)
        q.ask=1.1002;q.time_msc-=3000
        with self.assertRaisesRegex(ValueError,'stale'):adapter.build_request(m,cfg,c)

    def test_market_execution_and_repricing_rejected(self):
        m,cfg,c,s,_=self.fixture();s.trade_exemode=2
        with self.assertRaisesRegex(ValueError,'request/instant'):adapter.build_request(m,cfg,c)
        s.trade_exemode=1;c['max_loss']=1
        with self.assertRaisesRegex(ValueError,'Repriced risk'):adapter.build_request(m,cfg,c)

    def test_missing_profit_calculation_fails_closed(self):
        m,cfg,c,_,_=self.fixture();m.order_calc_profit=lambda *args:None
        with self.assertRaisesRegex(ValueError,'calculations unavailable'):adapter.build_request(m,cfg,c)

if __name__=='__main__':unittest.main()
