use std::env;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub listen_addr: String,
    pub db_url: String,
    pub admin_username: String,
    pub admin_password_hash: String,
    pub bridge_token: String,
    pub max_candle_age_seconds: i64,
    pub max_tick_age_ms: i64,
    pub max_forward_quote_gap_ms: i64,
    pub max_telemetry_age_ms: i64,
    pub fast_provider: String,
    pub deep_provider: String,
    pub fast_model: String,
    pub deep_model: String,
    pub groq_key: String,
    pub cerebras_key: String,
    pub openai_key: String,
}

impl AppConfig {
    pub fn from_env() -> Arc<Self> {
        Arc::new(Self {
            listen_addr: env::var("SNAIL_LISTEN").unwrap_or_else(|_| "127.0.0.1:3000".into()),
            db_url: env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://./snail.db".into()),
            admin_username: env::var("SNAIL_ADMIN_USER").unwrap_or_else(|_| "admin".into()),
            admin_password_hash: env::var("SNAIL_ADMIN_PASSWORD_HASH").unwrap_or_default(),
            bridge_token: env::var("SNAIL_BRIDGE_TOKEN").unwrap_or_default(),
            max_candle_age_seconds: env::var("MAX_CANDLE_AGE_SECONDS")
                .ok()
                .and_then(|x| x.parse::<i64>().ok())
                .unwrap_or(180),
            max_tick_age_ms: env::var("MAX_TICK_AGE_MS")
                .ok()
                .and_then(|x| x.parse::<i64>().ok())
                .unwrap_or(5000)
                .clamp(1000, 30000),
            max_forward_quote_gap_ms: env::var("MAX_FORWARD_QUOTE_GAP_MS")
                .ok()
                .and_then(|x| x.parse::<i64>().ok())
                .unwrap_or(15000)
                .clamp(5000, 120000),
            max_telemetry_age_ms: env::var("MAX_BROKER_TELEMETRY_AGE_MS")
                .ok()
                .and_then(|x| x.parse::<i64>().ok())
                .unwrap_or(20000)
                .clamp(2000, 60000),
            fast_provider: env::var("FAST_AI_PROVIDER")
                .unwrap_or_else(|_| "mock".into())
                .to_lowercase(),
            deep_provider: env::var("DEEP_AI_PROVIDER")
                .unwrap_or_else(|_| "mock".into())
                .to_lowercase(),
            fast_model: env::var("FAST_AI_MODEL").unwrap_or_default(),
            deep_model: env::var("DEEP_AI_MODEL").unwrap_or_default(),
            groq_key: env::var("GROQ_API_KEY").unwrap_or_default(),
            cerebras_key: env::var("CEREBRAS_API_KEY").unwrap_or_default(),
            openai_key: env::var("OPENAI_API_KEY").unwrap_or_default(),
        })
    }
}
