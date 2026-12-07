use sha2::{Digest, Sha256};
use snail_core::{
    research::{evaluate, ResearchPlan},
    Candle,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    if a.len() != 4 {
        return Err("usage: snail-research bars.ndjson plan.json report.json".into());
    }
    let data = std::fs::read(&a[1])?;
    let pb = std::fs::read(&a[2])?;
    let bars: Vec<Candle> = std::str::from_utf8(&data)?
        .lines()
        .filter(|s| !s.trim().is_empty())
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    let p: ResearchPlan = serde_json::from_slice(&pb)?;
    let r = evaluate(&bars, &p).map_err(std::io::Error::other)?;
    std::fs::write(
        &a[3],
        serde_json::to_vec_pretty(
            &serde_json::json!({"engine_hash":snail_core::ENGINE_HASH,"engine_version":env!("CARGO_PKG_VERSION"),"dataset_sha256":hex::encode(Sha256::digest(&data)),"plan_sha256":hex::encode(Sha256::digest(&pb)),"report":r}),
        )?,
    )?;
    Ok(())
}
