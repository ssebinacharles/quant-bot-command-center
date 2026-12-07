//! Replay M1 NDJSON. Optional manifest can be imported by the READ-ONLY API.
//! example: snail-backtest candles.ndjson config.json report-manifest.json
use sha2::{Digest, Sha256};
use snail_core::{
    backtest::{replay, ReplayConfig},
    market::Candle,
};
use std::{
    env,
    fs::{self, File},
    io::{self, BufRead, BufReader},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if !(args.len() == 3 || args.len() == 4) {
        eprintln!("usage: snail-backtest <CLOSED_M1_CANDLES.ndjson> <REPLAY_CONFIG.json> [IMPORT_MANIFEST.json]");
        std::process::exit(2);
    }
    let cfg_bytes = fs::read(&args[2])?;
    let cfg: ReplayConfig = serde_json::from_slice(&cfg_bytes)?;
    let data_bytes = fs::read(&args[1])?;
    let reader = BufReader::new(File::open(&args[1])?);
    let mut bars: Vec<Candle> = Vec::new();
    for line in reader.lines() {
        let line = line?;
        if !line.trim().is_empty() {
            bars.push(serde_json::from_str(&line)?);
        }
    }
    let report = replay(&bars, &cfg).map_err(io::Error::other)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    if args.len() == 4 {
        let manifest = serde_json::json!({
            "strategy_id":cfg.rules.version,
            "dataset_sha256":hex::encode(Sha256::digest(&data_bytes)),
            "config_sha256":hex::encode(Sha256::digest(&cfg_bytes)),
            "report":&report
        });
        fs::write(&args[3], serde_json::to_vec_pretty(&manifest)?)?;
        eprintln!("Wrote operator-import manifest to {}", args[3]);
    }
    Ok(())
}
