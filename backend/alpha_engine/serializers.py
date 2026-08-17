from rest_framework import serializers
# Make sure to import all four models here
from .models import MarketState, TradeMemory, TradeLog, BotState

class MarketStateSerializer(serializers.ModelSerializer):
    class Meta:
        model = MarketState
        fields = '__all__'

class TradeMemorySerializer(serializers.ModelSerializer):
    class Meta:
        model = TradeMemory
        fields = '__all__'

class TradeLogSerializer(serializers.ModelSerializer):
    class Meta:
        model = TradeLog
        fields = '__all__'

class BotStateSerializer(serializers.ModelSerializer):
    class Meta:
        model = BotState
        fields = '__all__'