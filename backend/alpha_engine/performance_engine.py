import os
import django

# Setup Django context for standalone CLI execution
os.environ.setdefault('DJANGO_SETTINGS_MODULE', 'core.settings')
django.setup()

from alpha_engine.models import TradeLog

def calculate_win_rate(queryset):
    """Calculates win rate percentage from a queryset of TradeLog records."""
    total_trades = queryset.filter(status="CLOSED").count()
    if total_trades == 0:
        return 0.0
    
    winning_trades = queryset.filter(status="CLOSED", pnl__gt=0).count()
    return round((winning_trades / total_trades) * 100, 2)


class PerformanceEngine:
    """Analyzes trade logs to surface statistical edges and regime performance."""

    def analyze_regimes(self):
        regimes = ["TREND_UP", "TREND_DOWN", "RANGE", "BULL_CLIMAX", "BEAR_CLIMAX", "HIGH_VOLATILITY"]
        
        print("\n=== QUANT REGIME PERFORMANCE RESEARCH ===")
        for regime in regimes:
            trades = TradeLog.objects.filter(market_regime=regime)
            total = trades.filter(status="CLOSED").count()
            win_rate = calculate_win_rate(trades)
            
            print(f"Regime: {regime:<15} | Total Trades: {total:<4} | Win Rate: {win_rate}%")
        print("=========================================\n")


if __name__ == "__main__":
    engine = PerformanceEngine()
    engine.analyze_regimes()