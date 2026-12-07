//! Durable, receive-only market intelligence. No calls to paper execution or broker dispatch.
use crate::{auth::require_auth, error::ApiError, telemetry::bridge_auth, AppState};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use snail_core::{
    alignment::{align, default_required_features, AlignmentInput, ALIGNMENT_VERSION},
    intelligence::{evaluate, AnalysisInput, FeatureSnapshot, FEATURE_VERSION, REGIME_VERSION},
    multidata::{DataConfig, ObservedCandle, Timeframe, DATA_VERSION, FEATURE_WINDOW, MAX_SCAN},
    Candle, StrategyRules, ENGINE_HASH,
};
use sqlx::{Row, SqliteConnection};
use std::collections::BTreeSet;
fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
fn hash(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}
fn conflict(s: &str) -> ApiError {
    ApiError(StatusCode::CONFLICT, s.into())
}
async fn active(c: &mut SqliteConnection) -> Result<Option<(String, DataConfig, i64)>, ApiError> {
    let r=sqlx::query("SELECT d.id,d.config_json,d.created_at_ms FROM data_active a JOIN data_configs d ON d.id=a.config_id WHERE a.id=1").fetch_optional(c).await?;
    r.map(|r| {
        Ok((
            r.get("id"),
            serde_json::from_str(&r.get::<String, _>("config_json"))?,
            r.get("created_at_ms"),
        ))
    })
    .transpose()
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Configure {
    pub expected_config_id: Option<String>,
    pub config: DataConfig,
}
pub async fn configure(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(q): Json<Configure>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    q.config.validate().map_err(|e| ApiError::invalid(&e))?;
    let encoded = serde_json::to_string(&q.config)?;
    let id = hash(&encoded);
    let t = now();
    let _guard = s.ingest_lock.lock().await;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    let old = active(&mut tx).await?;
    if old.as_ref().map(|x| x.0.as_str()) != q.expected_config_id.as_deref() {
        return Err(conflict(
            "Data configuration changed; reload it before applying an edit",
        ));
    }
    if old.as_ref().is_some_and(|x| x.0 == id) {
        return Ok(Json(json!({"status":"UNCHANGED","config_id":id})));
    }
    if sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM data_configs WHERE id=?")
        .bind(&id)
        .fetch_one(&mut *tx)
        .await?
        > 0
    {
        return Err(conflict("This historical configuration already exists; use a new source_id for a new dataset generation"));
    }
    sqlx::query("INSERT INTO data_configs VALUES(?,?,?)")
        .bind(&id)
        .bind(&encoded)
        .bind(t)
        .execute(&mut *tx)
        .await?;
    for m in &q.config.markets {
        for f in &m.timeframes {
            let times = m.expected_tail(f, t, q.config.history_bars);
            if times.len() != q.config.history_bars {
                return Err(ApiError::invalid("Insufficient scheduled bars inside bounded calendar scan; review windows/closures or reduce history_bars"));
            }
            let start = times[0];
            sqlx::query("INSERT INTO data_lanes(config_id,symbol,timeframe,history_start,next_open) VALUES(?,?,?,?,?)").bind(&id).bind(&m.symbol).bind(f.timeframe.name()).bind(start).bind(start).execute(&mut *tx).await?;
        }
    }
    sqlx::query("INSERT INTO data_active VALUES(1,?) ON CONFLICT(id) DO UPDATE SET config_id=excluded.config_id").bind(&id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(
        json!({"status":"CONFIGURED","config_id":id,"broker_execution_authorized":false}),
    ))
}
/// Current bounded recovery plan. A persistent prefix cursor cannot skip a missing expected bar.
pub async fn plan(State(s): State<AppState>, h: HeaderMap) -> Result<Json<Value>, ApiError> {
    bridge_auth(&h, &s)?;
    let mut tx = s.pool.begin().await?;
    let Some((id, cfg, _)) = active(&mut tx).await? else {
        return Ok(Json(json!({"configured":false,"lanes":[]})));
    };
    let t = now();
    let mut lanes = vec![];
    for m in &cfg.markets {
        for f in &m.timeframes {
            let row = sqlx::query(
                "SELECT * FROM data_lanes WHERE config_id=? AND symbol=? AND timeframe=?",
            )
            .bind(&id)
            .bind(&m.symbol)
            .bind(f.timeframe.name())
            .fetch_one(&mut *tx)
            .await?;
            let cursor: i64 = row.get("next_open");
            let end = f.latest_closed(t);
            let d = f.timeframe.seconds();
            let mut requests = vec![];
            let retry_after: Option<i64> = row.get("recovery_retry_after_ms");
            if cursor <= end {
                requests.push(json!({"purpose":"RECOVERY","from_open":cursor,"to_open":end.min(cursor+511*d),"not_before_ms":retry_after}));
            }
            if let Some(&tail) = m.expected_tail(f, t, 1).last() {
                if retry_after.is_some_and(|at| at > t) && tail != cursor
                    || requests
                        .first()
                        .is_none_or(|r| tail > r["to_open"].as_i64().unwrap())
                {
                    requests.push(json!({"purpose":"TAIL","from_open":tail,"to_open":tail,"not_before_ms":null}));
                }
            }
            lanes.push(json!({"symbol":m.symbol,"broker_symbol":m.broker_symbol,"timeframe":f.timeframe,"seconds":d,"offset_seconds":f.offset_seconds,"point_size":m.point_size,"history_start":row.get::<i64,_>("history_start"),"requests":requests,"last_error":row.get::<Option<String>,_>("last_error"),"consecutive_failures":row.get::<i64,_>("consecutive_failures"),"recovery_failures":row.get::<i64,_>("recovery_failures"),"recovery_retry_after_ms":retry_after}));
        }
    }
    tx.commit().await?;
    Ok(Json(
        json!({"configured":true,"data_version":DATA_VERSION,"config_id":id,"source_id":cfg.source_id,"as_of_ms":t,"max_batch_bars":512,"lanes":lanes}),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    pub config_id: String,
    pub source_id: String,
    pub symbol: String,
    pub timeframe: Timeframe,
    pub from_open: i64,
    pub to_open: i64,
    pub bars: Vec<Candle>,
    pub error: Option<String>,
    pub purpose: Option<SyncPurpose>,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SyncPurpose {
    Recovery,
    Tail,
}
async fn input_at(
    c: &mut SqliteConnection,
    id: &str,
    cfg: &DataConfig,
    symbol: &str,
    tf: Timeframe,
    t: i64,
    sequence: Option<i64>,
) -> Result<AnalysisInput, ApiError> {
    let (m, f) = cfg
        .lane(symbol, tf)
        .ok_or_else(|| ApiError::invalid("Unconfigured lane"))?;
    let cutoff = sqlx::query_scalar::<_, i64>(
        "SELECT COALESCE(MAX(id),0) FROM native_candles WHERE observed_at_ms<=?",
    )
    .bind(t)
    .fetch_one(&mut *c)
    .await?;
    let seq = sequence.unwrap_or(cutoff);
    if seq < 0 || seq > cutoff {
        return Err(ApiError::invalid(
            "Knowledge sequence exceeds observations available at the cutoff",
        ));
    }
    let earliest = m
        .expected_tail(f, t, FEATURE_WINDOW)
        .first()
        .copied()
        .unwrap_or(t / 1000);
    let rows=sqlx::query("SELECT id,observed_at_ms,candle_json FROM native_candles WHERE config_id=? AND symbol=? AND timeframe=? AND open_time>=? AND open_time<=? AND observed_at_ms<=? AND id<=? ORDER BY open_time LIMIT 240")
        .bind(id).bind(symbol).bind(tf.name()).bind(earliest).bind(f.latest_closed(t)).bind(t).bind(seq).fetch_all(&mut *c).await?;
    let mut records = vec![];
    for r in rows {
        records.push(ObservedCandle {
            sequence: r.get("id"),
            observed_at_ms: r.get("observed_at_ms"),
            candle: serde_json::from_str(&r.get::<String, _>("candle_json"))?,
        });
    }
    // Explicit frozen default reference rules. This is NOT an activated research playbook.
    let input = AnalysisInput {
        market: m.clone(),
        frame: f.clone(),
        as_of_ms: t,
        knowledge_sequence: seq,
        records,
        baseline_rules: StrategyRules::default(),
    };
    Ok(input)
}
async fn capture(
    c: &mut SqliteConnection,
    id: &str,
    cfg: &DataConfig,
    symbol: &str,
    tf: Timeframe,
    t: i64,
    sequence: Option<i64>,
) -> Result<(String, FeatureSnapshot), ApiError> {
    let input = input_at(c, id, cfg, symbol, tf, t, sequence).await?;
    let snapshot = evaluate(&input).map_err(|e| ApiError::invalid(&e))?;
    let input_json = serde_json::to_string(&input)?;
    let result_json = serde_json::to_string(&snapshot)?;
    let input_hash = hash(&input_json);
    let result_hash = hash(&result_json);
    let key = hash(&format!("{id}:{ENGINE_HASH}:{input_hash}"));
    sqlx::query("INSERT OR IGNORE INTO feature_snapshots(id,config_id,symbol,timeframe,as_of_ms,knowledge_sequence,engine_hash,input_sha256,result_sha256,input_json,snapshot_json,created_at_ms) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&key).bind(id).bind(symbol).bind(tf.name()).bind(t).bind(input.knowledge_sequence).bind(ENGINE_HASH).bind(input_hash).bind(result_hash).bind(input_json).bind(result_json).bind(now()).execute(&mut *c).await?;
    Ok((key, snapshot))
}
pub async fn ingest(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(q): Json<Batch>,
) -> Result<Json<Value>, ApiError> {
    bridge_auth(&h, &s)?;
    let _guard = s.ingest_lock.lock().await;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    let (id, cfg, created) = active(&mut tx)
        .await?
        .ok_or_else(|| ApiError::invalid("Configure market data first"))?;
    if id != q.config_id || cfg.source_id != q.source_id {
        return Err(conflict("Stale configuration or mismatched source"));
    }
    let (m, f) = cfg
        .lane(&q.symbol, q.timeframe)
        .ok_or_else(|| ApiError::invalid("Unconfigured market/timeframe"))?;
    let t = now();
    let d = q.timeframe.seconds();
    let previous =
        sqlx::query_scalar::<_, i64>("SELECT COALESCE(MAX(observed_at_ms),0) FROM native_candles")
            .fetch_one(&mut *tx)
            .await?;
    if t < created || t < previous {
        return Err(ApiError::unavailable(
            "Clock rollback; native data admission paused",
        ));
    }
    let lane =
        sqlx::query("SELECT * FROM data_lanes WHERE config_id=? AND symbol=? AND timeframe=?")
            .bind(&id)
            .bind(&q.symbol)
            .bind(q.timeframe.name())
            .fetch_one(&mut *tx)
            .await?;
    let start: i64 = lane.get("history_start");
    let cursor: i64 = lane.get("next_open");
    if q.from_open < start
        || q.to_open < q.from_open
        || q.to_open - q.from_open > 511 * d
        || f.floor(q.from_open) != q.from_open
        || f.floor(q.to_open) != q.to_open
        || q.to_open > f.latest_closed(t)
        || q.bars.len() > 512
        || q.error
            .as_ref()
            .is_some_and(|e| e.is_empty() || e.len() > 500)
        || (q.error.is_some() && !q.bars.is_empty())
    {
        return Err(ApiError::invalid("Invalid bounded synchronization batch"));
    }
    let mut keys = BTreeSet::new();
    let mut added = 0;
    for b in &q.bars {
        m.validate_bar(f, b, t).map_err(|e| ApiError::invalid(&e))?;
        if b.timestamp < q.from_open || b.timestamp > q.to_open || !keys.insert(b.timestamp) {
            return Err(ApiError::invalid(
                "Duplicate candle or candle outside requested range",
            ));
        }
        let raw = serde_json::to_string(b)?;
        let old=sqlx::query_scalar::<_,String>("SELECT candle_json FROM native_candles WHERE config_id=? AND symbol=? AND timeframe=? AND open_time=?").bind(&id).bind(&q.symbol).bind(q.timeframe.name()).bind(b.timestamp).fetch_optional(&mut *tx).await?;
        if let Some(old) = old {
            if old != raw {
                return Err(conflict("Candle conflicts with immutable native history; review source/calendar and create a new dataset generation"));
            }
        } else {
            sqlx::query("INSERT INTO native_candles(config_id,symbol,timeframe,open_time,observed_at_ms,candle_json) VALUES(?,?,?,?,?,?)").bind(&id).bind(&q.symbol).bind(q.timeframe.name()).bind(b.timestamp).bind(t).bind(raw).execute(&mut *tx).await?;
            added += 1;
        }
    }
    let end = f.latest_closed(t);
    let scan_end = end.min(cursor + (MAX_SCAN as i64 - 1) * d);
    let present: BTreeSet<i64>=sqlx::query_scalar("SELECT open_time FROM native_candles WHERE config_id=? AND symbol=? AND timeframe=? AND open_time>=? AND open_time<=?")
        .bind(&id).bind(&q.symbol).bind(q.timeframe.name()).bind(cursor).bind(scan_end).fetch_all(&mut *tx).await?.into_iter().collect();
    let mut next = cursor;
    while next <= scan_end {
        if m.expects(next, d) && !present.contains(&next) {
            break;
        }
        next += d;
    }
    let old_id: Option<String> = lane.get("last_snapshot_id");
    let old_snapshot = if let Some(key) = &old_id {
        sqlx::query_scalar::<_, String>(
            "SELECT snapshot_json FROM feature_snapshots WHERE id=? AND engine_hash=?",
        )
        .bind(key)
        .bind(ENGINE_HASH)
        .fetch_optional(&mut *tx)
        .await?
        .map(|x| serde_json::from_str::<FeatureSnapshot>(&x))
        .transpose()?
    } else {
        None
    };
    let expected = m.expected_tail(f, t, 1).last().copied();
    let snapshot_id = if added > 0
        || old_snapshot
            .as_ref()
            .is_none_or(|r| r.expected_latest_open != expected)
    {
        Some(
            capture(&mut tx, &id, &cfg, &q.symbol, q.timeframe, t, None)
                .await?
                .0,
        )
    } else {
        old_id
    };
    let present_in_batch: BTreeSet<i64> = sqlx::query_scalar("SELECT open_time FROM native_candles WHERE config_id=? AND symbol=? AND timeframe=? AND open_time>=? AND open_time<=?")
        .bind(&id).bind(&q.symbol).bind(q.timeframe.name()).bind(q.from_open).bind(q.to_open)
        .fetch_all(&mut *tx).await?.into_iter().collect();
    let missing_requested: Vec<_> = (q.from_open..=q.to_open)
        .step_by(d as usize)
        .filter(|&ts| m.expects(ts, d) && !present_in_batch.contains(&ts))
        .collect();
    let batch_error = q.error.clone().or_else(|| {
        (!missing_requested.is_empty()).then(|| {
            format!(
                "PARTIAL_HISTORY_BATCH: {} expected bars missing in requested range",
                missing_requested.len()
            )
        })
    });
    let is_recovery = matches!(q.purpose, Some(SyncPurpose::Recovery))
        || q.purpose.is_none() && q.from_open <= cursor && cursor <= q.to_open;
    let recovery_error: Option<String> = if next > end {
        None
    } else if is_recovery {
        batch_error.clone()
    } else {
        lane.get("last_recovery_error")
    };
    let failures: i64 = if next > end || is_recovery && batch_error.is_none() {
        0
    } else if is_recovery {
        lane.get::<i64, _>("recovery_failures")
            .saturating_add(1)
            .min(30)
    } else {
        lane.get("recovery_failures")
    };
    let retry_after: Option<i64> = if failures == 0 {
        None
    } else if is_recovery {
        Some(t + (1_i64 << failures.min(6)).min(60) * 1000)
    } else {
        lane.get("recovery_retry_after_ms")
    };
    let error = batch_error.clone().or_else(|| recovery_error.clone());
    sqlx::query("UPDATE data_lanes SET next_open=?,last_attempt_ms=?,last_success_ms=CASE WHEN ? THEN ? ELSE last_success_ms END,last_error=?,consecutive_failures=CASE WHEN ? THEN consecutive_failures+1 WHEN ? THEN consecutive_failures ELSE 0 END,last_snapshot_id=?,last_batch_complete=?,last_recovery_error=?,recovery_failures=?,recovery_retry_after_ms=? WHERE config_id=? AND symbol=? AND timeframe=?")
        .bind(next).bind(t).bind(batch_error.is_none()).bind(t).bind(&error).bind(batch_error.is_some()).bind(recovery_error.is_some()).bind(&snapshot_id)
        .bind(batch_error.is_none()).bind(&recovery_error).bind(failures).bind(retry_after)
        .bind(&id).bind(&q.symbol).bind(q.timeframe.name()).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(
        json!({"status":"RECORDED","inserted":added,"duplicates":q.bars.len()-added,"batch_complete":batch_error.is_none(),"batch_error":batch_error,"missing_requested":missing_requested,"next_open":next,"recovery_complete":next>end,"recovery_error":recovery_error,"recovery_failures":failures,"recovery_retry_after_ms":retry_after,"last_error":error,"snapshot_id":snapshot_id,"broker_execution_authorized":false}),
    ))
}
pub async fn status(State(s): State<AppState>, h: HeaderMap) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    let mut tx = s.pool.begin().await?;
    let Some((id, cfg, created)) = active(&mut tx).await? else {
        return Ok(Json(
            json!({"configured":false,"lanes":[],"feature_version":FEATURE_VERSION,"data_version":DATA_VERSION}),
        ));
    };
    let t = now();
    let rows=sqlx::query("SELECT l.*,f.snapshot_json,f.engine_hash FROM data_lanes l LEFT JOIN feature_snapshots f ON f.id=l.last_snapshot_id WHERE l.config_id=? ORDER BY l.symbol,l.timeframe").bind(&id).fetch_all(&mut *tx).await?;
    let mut lanes = vec![];
    for r in rows {
        let symbol: String = r.get("symbol");
        let tf: Timeframe = serde_json::from_value(json!(r.get::<String, _>("timeframe")))?;
        let (m, f) = cfg
            .lane(&symbol, tf)
            .ok_or_else(|| ApiError::unavailable("Stored lane missing from contract"))?;
        let report: Option<FeatureSnapshot> = r
            .get::<Option<String>, _>("snapshot_json")
            .map(|s| serde_json::from_str(&s))
            .transpose()?;
        let expected = m.expected_tail(f, t, 1).last().copied();
        let last_attempt: Option<i64> = r.get("last_attempt_ms");
        let cursor: i64 = r.get("next_open");
        let current_build = r
            .get::<Option<String>, _>("engine_hash")
            .is_some_and(|h| h == ENGINE_HASH);
        let current = current_build
            && report
                .as_ref()
                .is_some_and(|r| r.readiness == "READY" && r.latest_closed_open == expected);
        let worker_fresh = last_attempt.is_some_and(|a| t >= a && t - a <= 120000);
        let next_issue = if cursor <= f.latest_closed(t) {
            Some(cursor)
        } else {
            None
        };
        lanes.push(json!({"symbol":symbol,"timeframe":tf,"seconds":tf.seconds(),"expected_latest_open":expected,"history_start":r.get::<i64,_>("history_start"),"next_recovery_open":next_issue,"history_complete":next_issue.is_none(),"feature_current":current,"current_build":current_build,"worker_fresh":worker_fresh,"last_attempt_ms":last_attempt,"last_success_ms":r.get::<Option<i64>,_>("last_success_ms"),"last_error":r.get::<Option<String>,_>("last_error"),"consecutive_failures":r.get::<i64,_>("consecutive_failures"),"last_batch_complete":r.get::<i64,_>("last_batch_complete")==1,"last_recovery_error":r.get::<Option<String>,_>("last_recovery_error"),"recovery_failures":r.get::<i64,_>("recovery_failures"),"recovery_retry_after_ms":r.get::<Option<i64>,_>("recovery_retry_after_ms"),"snapshot_id":r.get::<Option<String>,_>("last_snapshot_id"),"snapshot":report}));
    }
    let alignment:Vec<_>=cfg.markets.iter().map(|m|{let rows:Vec<_>=lanes.iter().filter(|r|r["symbol"]==m.symbol).collect();json!({"symbol":m.symbol,"ready_timeframes":rows.iter().filter(|r|r["feature_current"]==true).count(),"configured_timeframes":rows.len(),"all_current":rows.iter().all(|r|r["feature_current"]==true),"as_of_ms":t})}).collect();
    let mut aligned_snapshots = vec![];
    for m in &cfg.markets {
        if let Some(r) = sqlx::query("SELECT id,engine_hash,snapshot_json FROM aligned_market_snapshots WHERE config_id=? AND symbol=? ORDER BY created_at_ms DESC,id DESC LIMIT 1")
            .bind(&id).bind(&m.symbol).fetch_optional(&mut *tx).await? {
            let snapshot: snail_core::alignment::AlignedMarketSnapshot = serde_json::from_str(&r.get::<String,_>("snapshot_json"))?;
            let current = r.get::<String,_>("engine_hash") == ENGINE_HASH && snapshot.frames.iter().filter(|f|f.required).all(|f| {
                cfg.lane(&m.symbol,f.snapshot.timeframe).is_some_and(|(m,c)| f.snapshot.latest_closed_open == m.expected_tail(c,t,1).last().copied())
            });
            aligned_snapshots.push(json!({"id":r.get::<String,_>("id"),"current":current,"snapshot":snapshot}));
        }
    }
    tx.commit().await?;
    Ok(Json(
        json!({"configured":true,"config_id":id,"config":cfg,"created_at_ms":created,"as_of_ms":t,"feature_version":FEATURE_VERSION,"regime_version":REGIME_VERSION,"data_version":DATA_VERSION,"lanes":lanes,"alignment":alignment,"alignment_version":ALIGNMENT_VERSION,"aligned_snapshots":aligned_snapshots,"broker_execution_authorized":false}),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnapshotRequest {
    pub symbol: String,
    pub timeframe: Timeframe,
    pub as_of_ms: Option<i64>,
    pub knowledge_sequence: Option<i64>,
}
pub async fn snapshot(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(q): Json<SnapshotRequest>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    let _guard = s.ingest_lock.lock().await;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    let (id, cfg, created) = active(&mut tx)
        .await?
        .ok_or_else(|| ApiError::invalid("Configure market data first"))?;
    let t = q.as_of_ms.unwrap_or_else(now);
    if t < created || t > now() {
        return Err(ApiError::invalid("Cutoff must lie between configuration creation and server time; historical import is not past knowledge"));
    }
    let (key, report) = capture(
        &mut tx,
        &id,
        &cfg,
        &q.symbol,
        q.timeframe,
        t,
        q.knowledge_sequence,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":key,"snapshot":report})))
}
#[derive(Deserialize)]
pub struct SnapshotQuery {
    pub symbol: Option<String>,
    pub timeframe: Option<Timeframe>,
}
pub async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(q): Query<SnapshotQuery>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    let rows=sqlx::query("SELECT id,config_id,symbol,timeframe,as_of_ms,knowledge_sequence,engine_hash,input_sha256,result_sha256 FROM feature_snapshots WHERE (? IS NULL OR symbol=?) AND (? IS NULL OR timeframe=?) ORDER BY created_at_ms DESC,id DESC LIMIT 50")
        .bind(&q.symbol).bind(&q.symbol).bind(q.timeframe.map(Timeframe::name)).bind(q.timeframe.map(Timeframe::name)).fetch_all(&s.pool).await?;
    Ok(Json(
        json!({"results":rows.iter().map(|r|json!({"id":r.get::<String,_>("id"),"config_id":r.get::<String,_>("config_id"),"symbol":r.get::<String,_>("symbol"),"timeframe":r.get::<String,_>("timeframe"),"as_of_ms":r.get::<i64,_>("as_of_ms"),"knowledge_sequence":r.get::<i64,_>("knowledge_sequence"),"engine_hash":r.get::<String,_>("engine_hash"),"input_sha256":r.get::<String,_>("input_sha256"),"result_sha256":r.get::<String,_>("result_sha256")})).collect::<Vec<_>>()}),
    ))
}
pub async fn replay(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    let r = sqlx::query("SELECT * FROM feature_snapshots WHERE id=?")
        .bind(&id)
        .fetch_optional(&s.pool)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Snapshot not found".into()))?;
    if r.get::<String, _>("engine_hash") != ENGINE_HASH {
        return Err(conflict(
            "Replay requires the recorded engine build; use the matching preserved release",
        ));
    }
    let input_raw: String = r.get("input_json");
    let input: AnalysisInput = serde_json::from_str(&input_raw)?;
    let input_ok = hash(&input_raw) == r.get::<String, _>("input_sha256");
    let result = evaluate(&input).map_err(|e| ApiError::invalid(&e))?;
    let raw = serde_json::to_string(&result)?;
    let result_ok = hash(&raw) == r.get::<String, _>("result_sha256")
        && raw == r.get::<String, _>("snapshot_json");
    Ok(Json(
        json!({"id":id,"passed":input_ok && result_ok,"input_sha256_matches":input_ok,"result_sha256_matches":result_ok,"snapshot":result,"input":input,"engine_hash":ENGINE_HASH,"broker_execution_authorized":false}),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlignedRequest {
    pub symbol: String,
    pub as_of_ms: Option<i64>,
    pub knowledge_sequence: Option<i64>,
    pub required_timeframes: Option<Vec<Timeframe>>,
    pub required_features: Option<Vec<String>>,
}
pub async fn aligned_snapshot(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(q): Json<AlignedRequest>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    let _guard = s.ingest_lock.lock().await;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    let (id, cfg, created) = active(&mut tx)
        .await?
        .ok_or_else(|| ApiError::invalid("Configure market data first"))?;
    let t = q.as_of_ms.unwrap_or_else(now);
    if t < created || t > now() {
        return Err(ApiError::invalid(
            "Cutoff must lie between configuration creation and server time",
        ));
    }
    let market = cfg
        .markets
        .iter()
        .find(|m| m.symbol == q.symbol)
        .cloned()
        .ok_or_else(|| ApiError::invalid("Unconfigured market"))?;
    let cutoff: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(id),0) FROM native_candles WHERE observed_at_ms<=?",
    )
    .bind(t)
    .fetch_one(&mut *tx)
    .await?;
    let sequence = q.knowledge_sequence.unwrap_or(cutoff);
    if sequence < 0 || sequence > cutoff {
        return Err(ApiError::invalid(
            "Knowledge sequence exceeds observations available at cutoff",
        ));
    }
    let mut records = vec![];
    for f in &market.timeframes {
        records.extend(
            input_at(
                &mut tx,
                &id,
                &cfg,
                &q.symbol,
                f.timeframe,
                t,
                Some(sequence),
            )
            .await?
            .records,
        );
    }
    let mut required = q
        .required_timeframes
        .unwrap_or_else(|| market.timeframes.iter().map(|f| f.timeframe).collect());
    required.sort();
    let mut required_features = q
        .required_features
        .unwrap_or_else(default_required_features);
    required_features.sort();
    let input = AlignmentInput {
        market,
        as_of_ms: t,
        knowledge_sequence: sequence,
        records,
        required_timeframes: required,
        required_features,
        baseline_rules: StrategyRules::default(),
    };
    let snapshot = align(&input).map_err(|e| ApiError::invalid(&e))?;
    let input_json = serde_json::to_string(&input)?;
    let snapshot_json = serde_json::to_string(&snapshot)?;
    let input_hash = hash(&input_json);
    let result_hash = hash(&snapshot_json);
    let key = hash(&format!("aligned:{id}:{ENGINE_HASH}:{input_hash}"));
    sqlx::query("INSERT OR IGNORE INTO aligned_market_snapshots(id,config_id,symbol,as_of_ms,knowledge_sequence,engine_hash,input_sha256,result_sha256,input_json,snapshot_json,created_at_ms) VALUES(?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&key).bind(&id).bind(&q.symbol).bind(t).bind(sequence).bind(ENGINE_HASH).bind(input_hash).bind(result_hash)
        .bind(input_json).bind(snapshot_json).bind(now()).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(
        json!({"id":key,"snapshot":snapshot,"broker_execution_authorized":false}),
    ))
}
#[derive(Deserialize)]
pub struct AlignedQuery {
    pub symbol: Option<String>,
}
pub async fn aligned_list(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(q): Query<AlignedQuery>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    let rows=sqlx::query("SELECT id,config_id,symbol,as_of_ms,knowledge_sequence,engine_hash,input_sha256,result_sha256 FROM aligned_market_snapshots WHERE (? IS NULL OR symbol=?) ORDER BY created_at_ms DESC,id DESC LIMIT 50")
        .bind(&q.symbol).bind(&q.symbol).fetch_all(&s.pool).await?;
    Ok(Json(
        json!({"results":rows.iter().map(|r|json!({"id":r.get::<String,_>("id"),"config_id":r.get::<String,_>("config_id"),"symbol":r.get::<String,_>("symbol"),"as_of_ms":r.get::<i64,_>("as_of_ms"),"knowledge_sequence":r.get::<i64,_>("knowledge_sequence"),"engine_hash":r.get::<String,_>("engine_hash"),"input_sha256":r.get::<String,_>("input_sha256"),"result_sha256":r.get::<String,_>("result_sha256")})).collect::<Vec<_>>()}),
    ))
}
pub async fn aligned_replay(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    let r = sqlx::query("SELECT * FROM aligned_market_snapshots WHERE id=?")
        .bind(&id)
        .fetch_optional(&s.pool)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Aligned snapshot not found".into()))?;
    if r.get::<String, _>("engine_hash") != ENGINE_HASH {
        return Err(conflict(
            "Replay requires the recorded engine build; use the matching preserved release",
        ));
    }
    let raw: String = r.get("input_json");
    let input: AlignmentInput = serde_json::from_str(&raw)?;
    let snapshot = align(&input).map_err(|e| ApiError::invalid(&e))?;
    let result = serde_json::to_string(&snapshot)?;
    let input_ok = hash(&raw) == r.get::<String, _>("input_sha256");
    let result_ok = hash(&result) == r.get::<String, _>("result_sha256")
        && result == r.get::<String, _>("snapshot_json");
    Ok(Json(
        json!({"id":id,"passed":input_ok&&result_ok,"input_sha256_matches":input_ok,"result_sha256_matches":result_ok,"snapshot":snapshot,"input":input,"engine_hash":ENGINE_HASH,"broker_execution_authorized":false}),
    ))
}
