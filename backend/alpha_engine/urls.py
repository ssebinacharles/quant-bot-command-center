from django.urls import path, include
from rest_framework.routers import DefaultRouter
from .views import (
    MarketStateViewSet, 
    TradeMemoryViewSet, 
    TradeExecutionView, 
    PerformanceDashboardView,
    evaluate_market_view, 
    record_trade_view,
    get_recent_trades,  # <-- newly added
    bot_control         # <-- newly added
)

router = DefaultRouter()
router.register(r'market-states', MarketStateViewSet, basename='marketstate')
router.register(r'trades', TradeMemoryViewSet, basename='tradememory')

urlpatterns = [
    # REST API endpoints for the React frontend dashboard
    path('', include(router.urls)),
    
    # New endpoints for React dashboard control
    path('api/recent-trades/', get_recent_trades, name='api_recent_trades'),
    path('api/bot-control/', bot_control, name='api_bot_control'),
    
    path('dashboard/analytics/', PerformanceDashboardView.as_view(), name='dashboard_analytics'),
    
    # Live execution & evaluation channels for the Python MT5 Bridge
    path('execute/', TradeExecutionView.as_view(), name='trade_execute'),
    path('evaluate/', evaluate_market_view, name='evaluate-live-market'),
    path('log-trade/', record_trade_view, name='log-executed-trade'),
]