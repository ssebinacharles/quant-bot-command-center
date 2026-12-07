//! Broker-neutral, deterministic Snail AI market analysis and risk controls.
//! No network, clocks, API keys or LLM calls. Safe to replay identical inputs.

pub mod alignment;
pub mod backtest;
pub mod causality;
pub mod execution;
pub mod feed;
pub mod indicators;
pub mod intelligence;
pub mod market;
pub mod multidata;
pub mod risk;
pub mod strategy;

pub use indicators::{calculate_features, Features};
pub use market::{Candle, MarketError, Side};
pub use risk::{check_risk, AccountSnapshot, OrderProposal, RiskResult, SymbolSpec};
pub use strategy::{assess, Assessment, StrategyRules};

pub mod governance;

pub mod research;
pub const ENGINE_HASH: &str = env!("SNAIL_ENGINE_HASH");
pub mod orders;
