//! Database-backed revocable bearer tokens. No credentials in the React bundle.
//! Frontend stores the short-lived token only in memory (login again after refresh).
use crate::{error::ApiError, AppState};
use argon2::{Argon2, PasswordHash, PasswordVerifier};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::Row;

#[derive(Deserialize)]
pub struct LoginRequest {
    username: String,
    password: String,
}
#[derive(Serialize)]
pub struct LoginResponse {
    token: String,
    username: String,
    expires_at: i64,
}
fn unix_time() -> i64 {
    chrono::Utc::now().timestamp()
}
fn digest(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub async fn require_auth(headers: &HeaderMap, state: &AppState) -> Result<(), ApiError> {
    let raw = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .ok_or_else(ApiError::unauthorized)?;
    let token = raw
        .strip_prefix("Bearer ")
        .ok_or_else(ApiError::unauthorized)?;
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ApiError::unauthorized());
    }
    let row = sqlx::query("SELECT expires_at FROM auth_sessions WHERE token_hash = ?")
        .bind(digest(token))
        .fetch_optional(&state.pool)
        .await?;
    if row
        .map(|r| r.get::<i64, _>("expires_at") > unix_time())
        .unwrap_or(false)
    {
        Ok(())
    } else {
        Err(ApiError::unauthorized())
    }
}
pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, ApiError> {
    let cfg = &state.cfg;
    if cfg.admin_password_hash.is_empty() {
        return Err(ApiError::unavailable(
            "Login disabled: configure SNAIL_ADMIN_PASSWORD_HASH",
        ));
    }
    let now = unix_time();
    // A single administrative identity is intentional; bound unknown usernames too.
    let throttle = sqlx::query(
        "SELECT failures,window_started,blocked_until FROM login_throttle WHERE identity='admin'",
    )
    .fetch_optional(&state.pool)
    .await?;
    let mut prior_failures = 0i64;
    let mut window_started = now;
    if let Some(row) = throttle {
        let blocked_until: i64 = row.get("blocked_until");
        if blocked_until > now {
            return Err(ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "Login temporarily locked; retry later".into(),
            ));
        }
        let prior_window: i64 = row.get("window_started");
        if now - prior_window < 900 {
            prior_failures = row.get("failures");
            window_started = prior_window;
        }
    }
    let parsed = PasswordHash::new(&cfg.admin_password_hash)
        .map_err(|_| ApiError::unavailable("Invalid admin password hash configuration"))?;
    let password_valid = Argon2::default()
        .verify_password(req.password.as_bytes(), &parsed)
        .is_ok();
    if req.username != cfg.admin_username || !password_valid {
        let failures = prior_failures.saturating_add(1);
        let blocked_until = if failures >= 5 { now + 900 } else { 0 };
        sqlx::query("INSERT INTO login_throttle(identity,failures,window_started,blocked_until) VALUES ('admin',?,?,?) ON CONFLICT(identity) DO UPDATE SET failures=excluded.failures,window_started=excluded.window_started,blocked_until=excluded.blocked_until")
            .bind(failures).bind(window_started).bind(blocked_until).execute(&state.pool).await?;
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "Invalid username or password".into(),
        ));
    }
    sqlx::query("DELETE FROM login_throttle WHERE identity='admin'")
        .execute(&state.pool)
        .await?;
    let mut secret = [0u8; 32];
    OsRng.fill_bytes(&mut secret);
    let token = hex::encode(secret);
    let expires_at = now + 8 * 3600;
    sqlx::query(
        "INSERT INTO auth_sessions (token_hash,username,expires_at,created_at) VALUES (?,?,?,?)",
    )
    .bind(digest(&token))
    .bind(&req.username)
    .bind(expires_at)
    .bind(now)
    .execute(&state.pool)
    .await?;
    Ok(Json(LoginResponse {
        token,
        username: req.username,
        expires_at,
    }))
}

pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    require_auth(&headers, &state).await?;
    let raw = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    let token = raw
        .strip_prefix("Bearer ")
        .ok_or_else(ApiError::unauthorized)?;
    sqlx::query("DELETE FROM auth_sessions WHERE token_hash = ?")
        .bind(digest(token))
        .execute(&state.pool)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
