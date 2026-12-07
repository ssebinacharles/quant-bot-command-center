//+------------------------------------------------------------------+
//| SnailAI_ReadOnly_Bridge.mq5 -- multi-symbol, closed M1 telemetry  |
//| Sends candles only. NEVER issues or modifies trading orders.     |
//+------------------------------------------------------------------+
#property strict
#property version   "1.10"
#property description "Read-only multi-market M1 telemetry to Rust backend"

input string ApiEndpoint = "http://127.0.0.1:3000/api/bridge/market/candle";
input string BridgeToken = ""; // Strong random secret; HTTPS for remote use.
input string SymbolsCSV = ""; // e.g. "XAUUSDm,EURUSDm,USDJPYm"; blank=current chart
input int PollSeconds = 2;
input int HistoryWarmupBars = 120; // Closed M1 bars; 0 disables warmup
input int MaxRequestsPerCycle = 3; // Avoid blocking MT5 while markets are unavailable
input bool DebugLogs = true;
// MqlRates.time is interpreted as broker-server wall clock. Confirm its
// UTC offset explicitly; change it when the broker switches daylight time.
// Example broker UTC+2 => 120. An incorrect setting is FAIL-CLOSED.
input int BrokerUtcOffsetMinutes = 0;
input bool ConfirmBrokerUTCOffset = false;

string trackedSymbols[];
datetime lastSubmittedBars[];
bool historyPrimed[];
bool haltedSymbols[];
int nextSymbolIndex = 0;

bool AlreadyTracked(const string symbol)
{
   for(int i=0; i<ArraySize(trackedSymbols); i++)
      if(trackedSymbols[i] == symbol) return true;
   return false;
}

void AddTrackedSymbol(string symbol)
{
   StringTrimLeft(symbol);
   StringTrimRight(symbol);
   if(StringLen(symbol)==0 || AlreadyTracked(symbol)) return;
   if(ArraySize(trackedSymbols)>=16) return;
   if(!SymbolSelect(symbol,true))
   {
      Print("SnailAI: broker symbol unavailable: ",symbol," lastError=",GetLastError());
      return;
   }
   int index=ArraySize(trackedSymbols);
   ArrayResize(trackedSymbols,index+1);
   ArrayResize(lastSubmittedBars,index+1);
   ArrayResize(historyPrimed,index+1);
   ArrayResize(haltedSymbols,index+1);
   haltedSymbols[index]=false;
   trackedSymbols[index]=symbol;
   lastSubmittedBars[index]=0;
   historyPrimed[index]=(HistoryWarmupBars==0);
}

int OnInit()
{
   if(StringLen(BridgeToken)<32)
   {
      Print("SnailAI: set SNAIL_BRIDGE_TOKEN with 32+ unpredictable characters.");
      return INIT_FAILED;
   }
   if(PollSeconds<1 || MaxRequestsPerCycle<1 || MaxRequestsPerCycle>16 || HistoryWarmupBars<0 || HistoryWarmupBars>200)
      return INIT_PARAMETERS_INCORRECT;
   if(!ConfirmBrokerUTCOffset || BrokerUtcOffsetMinutes < -840 || BrokerUtcOffsetMinutes > 840)
   {
      Print("SnailAI: CONFIRM broker server UTC offset before telemetry. Incorrect offset causes stale/future bars. Offset minutes=", BrokerUtcOffsetMinutes);
      return INIT_PARAMETERS_INCORRECT;
   }
   if(StringLen(SymbolsCSV)==0)
      AddTrackedSymbol(_Symbol);
   else
   {
      string requested[];
      ushort comma=StringGetCharacter(",",0);
      int count=StringSplit(SymbolsCSV,comma,requested);
      for(int i=0;i<count && i<16;i++) AddTrackedSymbol(requested[i]);
   }
   if(ArraySize(trackedSymbols)==0)
   {
      Print("SnailAI: no valid broker symbols; check SymbolsCSV and Market Watch.");
      return INIT_FAILED;
   }
   EventSetTimer(PollSeconds);
   Print("SnailAI read-only telemetry started: ",ArraySize(trackedSymbols)," markets; orders DISABLED");
   return INIT_SUCCEEDED;
}

void OnDeinit(const int reason) { EventKillTimer(); }

string CandleJSON(const string symbol, const MqlRates &bar)
{
   int digits=(int)SymbolInfoInteger(symbol,SYMBOL_DIGITS);
   return "{\"symbol\":\""+symbol+"\",\"timeframe\":\"M1\","+
      "\"timestamp\":"+IntegerToString((long)bar.time-(long)BrokerUtcOffsetMinutes*60)+","+
      "\"open\":"+DoubleToString(bar.open,digits)+","+
      "\"high\":"+DoubleToString(bar.high,digits)+","+
      "\"low\":"+DoubleToString(bar.low,digits)+","+
      "\"close\":"+DoubleToString(bar.close,digits)+","+
      "\"tick_volume\":"+IntegerToString((long)bar.tick_volume)+","+
      "\"spread_points\":"+IntegerToString((long)bar.spread)+"}";
}

int PostJSON(const string url,const string json)
{
   char body[];
   int copied=StringToCharArray(json,body,0,WHOLE_ARRAY,CP_UTF8);
   if(copied<=1) return -1;
   ArrayResize(body,copied-1);
   char response[];
   string headers="Content-Type: application/json\r\nX-Snail-Bridge-Token: "+BridgeToken+"\r\n";
   string responseHeaders;
   ResetLastError();
   return WebRequest("POST",url,headers,5000,body,response,responseHeaders);
}

bool UploadHistory(const int index)
{
   if(HistoryWarmupBars==0) return true;
   string symbol=trackedSymbols[index];
   MqlRates bars[];
   ArraySetAsSeries(bars,true);
   int count=CopyRates(symbol,PERIOD_M1,2,HistoryWarmupBars,bars);
   if(count<=0) return false;
   string payload="[";
   for(int i=count-1;i>=0;i--)
   {
      if(i<count-1) payload+=",";
      payload+=CandleJSON(symbol,bars[i]);
   }
   payload+="]";
   string url=ApiEndpoint;
   if(StringReplace(url,"/market/candle","/market/history")!=1)
   {
      Print("SnailAI: invalid ApiEndpoint; expected /market/candle suffix");
      return false;
   }
   int code=PostJSON(url,payload);
   if(code==200)
   {
      if(DebugLogs) Print("SnailAI: primed ",symbol," with ",count," past M1 bars (NO historic decisions)");
      return true;
   }
   if(DebugLogs) Print("SnailAI: historical warmup failed ",symbol," HTTP=",code,
                       " lastError=",GetLastError());
   return false;
}

bool UploadRecovery(const int index, const int missing)
{
   if(missing<=0) return true;
   string symbol=trackedSymbols[index];
   MqlRates bars[];
   ArraySetAsSeries(bars,true);
   int count=CopyRates(symbol,PERIOD_M1,2,missing,bars);
   if(count!=missing) return false;
   string payload="[";
   for(int i=count-1;i>=0;i--)
   {
      if(i<count-1) payload+=",";
      payload+=CandleJSON(symbol,bars[i]);
   }
   payload+="]";
   string url=ApiEndpoint;
   if(StringReplace(url,"/market/candle","/market/history")!=1) return false;
   int code=PostJSON(url,payload);
   if(DebugLogs) Print("SnailAI: gap recovery ",symbol," ",count," bars HTTP=",code);
   return code==200;
}

void SendLatestClosedBar(const int index)
{
   if(haltedSymbols[index]) return;
   string symbol=trackedSymbols[index];
   if(!historyPrimed[index])
   {
      historyPrimed[index]=UploadHistory(index);
      if(!historyPrimed[index]) return; // Retry next timer pass.
   }
   MqlRates bar[];
   ArraySetAsSeries(bar,true);
   if(CopyRates(symbol,PERIOD_M1,1,1,bar)!=1) return;
   datetime t=bar[0].time;
   if(t<=0 || t<=lastSubmittedBars[index]) return;
   // After a disconnection, recover intermediate closed bars *before*
   // submitting the newest live candle. Gap-only API insertion is guarded
   // against modifying historical bars that already influenced decisions.
   if(lastSubmittedBars[index]>0 && t>lastSubmittedBars[index])
   {
      // Count actual M1 bars, not elapsed minutes: weekends and trading
      // session closures must not be treated as missing market candles.
      int submittedShift=iBarShift(symbol,PERIOD_M1,lastSubmittedBars[index],true);
      if(submittedShift<0)
      {
         Print("SnailAI: submitted bar not found in MT5 history; manual resync needed: ",symbol);
         return;
      }
      int missing=submittedShift-2; // current=0, latest CLOSED=1
      if(missing>HistoryWarmupBars || missing>200)
      {
         Print("SnailAI: too many unrecovered market bars; manual resync: ",symbol," count=",missing);
         return;
      }
      if(missing>0 && !UploadRecovery(index,missing)) return;
   }
   int status=PostJSON(ApiEndpoint,CandleJSON(symbol,bar[0]));
   if(status==200)
   {
      lastSubmittedBars[index]=t;
      if(DebugLogs) Print("SnailAI: ",symbol," M1 candle delivered ",TimeToString(t));
   }
   else if(status==409 || status==422)
   {
      haltedSymbols[index]=true;
      Print("SnailAI: HALTED read feed for ",symbol," HTTP=",status,
            " - resolve source history/UTC error and restart EA. No broker orders exist.");
   }
   else if(DebugLogs)
      Print("SnailAI: delivery failure ",symbol," HTTP=",status," MQL=",GetLastError());
}

void OnTimer()
{
   int count=ArraySize(trackedSymbols);
   if(count<=0) return;
   int amount=(int)MathMin(MaxRequestsPerCycle,count);
   for(int i=0;i<amount;i++)
   {
      int index=nextSymbolIndex;
      nextSymbolIndex=(nextSymbolIndex+1)%count;
      SendLatestClosedBar(index);
   }
}
//+------------------------------------------------------------------+
