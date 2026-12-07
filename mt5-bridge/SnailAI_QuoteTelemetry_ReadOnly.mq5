//+------------------------------------------------------------------+
//| SnailAI_QuoteTelemetry_ReadOnly.mq5                               |
//| Complementary v0.5 feed: timestamped quotes and broker snapshots. |
//| NO OrderSend, OrderModify, closing, or signal execution.          |
//+------------------------------------------------------------------+
#property strict
#property version "1.20"
#property description "Read-only sampled bid/ask and MT5 account telemetry for Snail AI Rust"

input string ApiRoot = "http://127.0.0.1:3000";
input string BridgeToken = "";
input string SymbolsCSV = "";                 // Broker-native symbols, e.g. XAUUSDm,EURUSDm
input int PollSeconds = 2;
input int TelemetryEverySeconds = 10;
input int MaxQuotePostsPerCycle = 4;
input int BrokerUtcOffsetMinutes = 0;         // Confirm against actual tick UTC timestamps
input bool ConfirmBrokerUTCOffset = false;
input bool DebugLogs = false;

string tracked[];
long sentTimeMs[];
double sentBid[],sentAsk[];
bool symbolHalt[];
int nextIndex=0;
datetime lastSnapshot=0;

string EscapeJSON(const string input)
{
   string result="";
   for(int i=0;i<StringLen(input);i++)
   {
      ushort ch=StringGetCharacter(input,i);
      if(ch==34) result+="\\\"";
      else if(ch==92) result+="\\\\";
      else if(ch==10) result+="\\n";
      else if(ch==13) result+="\\r";
      else if(ch==9) result+="\\t";
      else if(ch<32) result+="?";
      else result+=StringSubstr(input,i,1);
   }
   return result;
}
string Q(const string s){return "\""+EscapeJSON(s)+"\"";}
string Num(const double x){return DoubleToString(x,8);}
string Int(const long x){return IntegerToString(x);}
string BoolJson(const bool b){return b ? "true":"false";}

int PostJSON(const string path,const string payload)
{
   char request[];
   int copied=StringToCharArray(payload,request,0,WHOLE_ARRAY,CP_UTF8);
   if(copied<=1) return -1;
   ArrayResize(request,copied-1);
   char response[];
   string headers="Content-Type: application/json\r\nX-Snail-Bridge-Token: "+BridgeToken+"\r\n";
   string replyHeaders;
   ResetLastError();
   return WebRequest("POST",ApiRoot+path,headers,4000,request,response,replyHeaders);
}

void TrackSymbol(string symbol)
{
   StringTrimLeft(symbol);StringTrimRight(symbol);
   if(symbol=="")return;
   for(int i=0;i<ArraySize(tracked);i++)if(tracked[i]==symbol)return;
   if(ArraySize(tracked)>=16 || !SymbolSelect(symbol,true))return;
   int n=ArraySize(tracked);
   ArrayResize(tracked,n+1);ArrayResize(sentTimeMs,n+1);ArrayResize(sentBid,n+1);
   ArrayResize(sentAsk,n+1);ArrayResize(symbolHalt,n+1);
   tracked[n]=symbol;sentTimeMs[n]=0;sentBid[n]=0;sentAsk[n]=0;symbolHalt[n]=false;
}

int OnInit()
{
   if(StringLen(BridgeToken)<32 || PollSeconds<1 || TelemetryEverySeconds<2 ||
      MaxQuotePostsPerCycle<1 || MaxQuotePostsPerCycle>16 ||
      !ConfirmBrokerUTCOffset || BrokerUtcOffsetMinutes < -840 || BrokerUtcOffsetMinutes > 840)
   {
      Print("SnailAI: set secret, polling parameters and CONFIRM broker UTC offset; quote feed DISABLED");
      return INIT_PARAMETERS_INCORRECT;
   }
   string parts[];
   if(SymbolsCSV=="")TrackSymbol(_Symbol);
   else {
      ushort comma=StringGetCharacter(",",0);
      int count=StringSplit(SymbolsCSV,comma,parts);
      for(int i=0;i<count && i<16;i++)TrackSymbol(parts[i]);
   }
   if(ArraySize(tracked)==0)return INIT_FAILED;
   EventSetTimer(PollSeconds);
   Print("SnailAI v0.5 sampled quote + account telemetry; NO BROKER ORDER AUTHORITY; symbols=",ArraySize(tracked));
   return INIT_SUCCEEDED;
}
void OnDeinit(const int reason){EventKillTimer();}

void SendQuote(const int i)
{
   if(symbolHalt[i])return;
   MqlTick quote;
   if(!SymbolInfoTick(tracked[i],quote) || quote.time_msc<=0 || quote.bid<=0 || quote.ask<quote.bid)return;
   long sourceTime=(long)quote.time_msc-(long)BrokerUtcOffsetMinutes*60000;
   if(sourceTime<sentTimeMs[i]){symbolHalt[i]=true;Print("SnailAI: quote timestamp reversed for ",tracked[i]);return;}
   if(sourceTime==sentTimeMs[i] && quote.bid==sentBid[i] && quote.ask==sentAsk[i])return;
   string body="{\"symbol\":"+Q(tracked[i])+",\"event_time_ms\":"+Int(sourceTime)+
      ",\"bid\":"+Num(quote.bid)+",\"ask\":"+Num(quote.ask)+"}";
   int code=PostJSON("/api/bridge/market/tick",body);
   if(code==200){sentTimeMs[i]=sourceTime;sentBid[i]=quote.bid;sentAsk[i]=quote.ask;}
   else if(code==409){symbolHalt[i]=true;Print("SnailAI: out-of-order quote; symbol halted: ",tracked[i]);}
   else if(DebugLogs)Print("SnailAI quote HTTP=",code," ",tracked[i]," MQL=",GetLastError());
}

bool AppendSpec(const string symbol,string &items)
{
   MqlTick quote;
   if(!SymbolInfoTick(symbol,quote) || quote.ask<=0)return false;
   double minLot=SymbolInfoDouble(symbol,SYMBOL_VOLUME_MIN);
   double tickSize=SymbolInfoDouble(symbol,SYMBOL_TRADE_TICK_SIZE);
   double tickValue=SymbolInfoDouble(symbol,SYMBOL_TRADE_TICK_VALUE);
   double step=SymbolInfoDouble(symbol,SYMBOL_VOLUME_STEP);
   double maxLot=SymbolInfoDouble(symbol,SYMBOL_VOLUME_MAX);
   double point=SymbolInfoDouble(symbol,SYMBOL_POINT);
   double calcVolume=minLot;
   double margin=0.0;
   if(minLot<=0 || tickSize<=0 || tickValue<=0 || step<=0 || maxLot<minLot || point<=0 ||
      !OrderCalcMargin(ORDER_TYPE_BUY,symbol,calcVolume,quote.ask,margin) || margin<=0)return false;
   double marginPerLot=margin/calcVolume;
   string body="{\"symbol\":"+Q(symbol)+",\"point_size\":"+Num(point)+
      ",\"tick_size\":"+Num(tickSize)+",\"tick_value_per_lot\":"+Num(tickValue)+
      ",\"min_lot\":"+Num(minLot)+",\"max_lot\":"+Num(maxLot)+
      ",\"lot_step\":"+Num(step)+",\"margin_per_lot\":"+Num(marginPerLot)+"}";
   if(items!="")items+=",";
   items+=body;
   return true;
}

void SendAccount()
{
   string symbolData="";
   for(int i=0;i<ArraySize(tracked);i++)AppendSpec(tracked[i],symbolData);
   if(symbolData==""){
      if(DebugLogs)Print("SnailAI: no valid broker symbol specs; account snapshot not sent");
      return;
   }
   int count=PositionsTotal();
   if(count>200){Print("SnailAI: too many positions; refusing partial account snapshot");return;}
   string positions="";
   for(int i=0;i<count;i++)
   {
      ulong ticket=PositionGetTicket(i);
      if(ticket==0 || !PositionSelectByTicket(ticket))continue;
      string side=(PositionGetInteger(POSITION_TYPE)==POSITION_TYPE_BUY) ? "BUY":"SELL";
      string symbol=PositionGetString(POSITION_SYMBOL);
      string one="{\"ticket\":"+Q(IntegerToString((long)ticket))+
         ",\"symbol\":"+Q(symbol)+",\"side\":"+Q(side)+
         ",\"volume\":"+Num(PositionGetDouble(POSITION_VOLUME))+
         ",\"open_price\":"+Num(PositionGetDouble(POSITION_PRICE_OPEN))+
         ",\"stop_loss\":"+Num(PositionGetDouble(POSITION_SL))+
         ",\"take_profit\":"+Num(PositionGetDouble(POSITION_TP))+
         ",\"profit\":"+Num(PositionGetDouble(POSITION_PROFIT))+"}";
      if(positions!="")positions+=",";
      positions+=one;
   }
   // TimeGMT uses the MT5 machine's UTC clock. Keep it synchronized with NTP.
   long utcMs=(long)TimeGMT()*1000;
   string payload="{\"terminal_time_ms\":"+Int(utcMs)+
      ",\"account_login\":"+Q(IntegerToString(AccountInfoInteger(ACCOUNT_LOGIN)))+
      ",\"server\":"+Q(AccountInfoString(ACCOUNT_SERVER))+
      ",\"currency\":"+Q(AccountInfoString(ACCOUNT_CURRENCY))+
      ",\"balance\":"+Num(AccountInfoDouble(ACCOUNT_BALANCE))+
      ",\"equity\":"+Num(AccountInfoDouble(ACCOUNT_EQUITY))+
      ",\"margin\":"+Num(AccountInfoDouble(ACCOUNT_MARGIN))+
      ",\"free_margin\":"+Num(AccountInfoDouble(ACCOUNT_MARGIN_FREE))+
      ",\"margin_level\":"+Num(AccountInfoDouble(ACCOUNT_MARGIN_LEVEL))+
      ",\"connected\":"+BoolJson(TerminalInfoInteger(TERMINAL_CONNECTED)!=0)+
      ",\"trade_allowed\":"+BoolJson(AccountInfoInteger(ACCOUNT_TRADE_ALLOWED)!=0)+
      ",\"symbols\":["+symbolData+"],\"positions\":["+positions+"]}";
   int result=PostJSON("/api/bridge/broker/snapshot",payload);
   if(DebugLogs)Print("SnailAI broker snapshot HTTP=",result," positions=",count);
}

void OnTimer()
{
   int n=ArraySize(tracked);
   if(n==0)return;
   int batch=(int)MathMin(n,MaxQuotePostsPerCycle);
   for(int i=0;i<batch;i++)
   {
      int ix=nextIndex;
      nextIndex=(nextIndex+1)%n;
      SendQuote(ix);
   }
   if(lastSnapshot==0 || TimeLocal()-lastSnapshot>=TelemetryEverySeconds)
   {
      lastSnapshot=TimeLocal();
      SendAccount();
   }
}
//+------------------------------------------------------------------+
