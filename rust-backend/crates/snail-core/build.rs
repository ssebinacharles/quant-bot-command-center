use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
fn files(p: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(p).expect("source directory").flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|s| s != "target" && s != ".git") {
                files(&p, out);
            }
        } else if p.extension().is_some_and(|s| s == "rs" || s == "sql")
            || p.file_name()
                .is_some_and(|s| s == "Cargo.toml" || s == "Cargo.lock")
        {
            out.push(p);
        }
    }
}
fn main() {
    let p = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = p.parent().unwrap().parent().unwrap();
    let mut paths = vec![];
    files(root, &mut paths);
    let adapter = root.parent().unwrap().join("broker-adapter/mt5_demo.py");
    if adapter.exists() {
        paths.push(adapter);
    }
    let history_worker = root.parent().unwrap().join("market-sync/mt5_history.py");
    if history_worker.exists() {
        paths.push(history_worker);
    }
    paths.sort();
    let mut h = Sha256::new();
    for p in paths {
        println!("cargo:rerun-if-changed={}", p.display());
        h.update(
            p.strip_prefix(root.parent().unwrap())
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
                .as_bytes(),
        );
        h.update([0]);
        h.update(fs::read(p).unwrap());
        h.update([0]);
    }
    println!("cargo:rustc-env=SNAIL_ENGINE_HASH={:x}", h.finalize());
}
