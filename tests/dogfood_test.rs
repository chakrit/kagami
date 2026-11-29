//! Real cargo against real crates.io through kagami, with the defaults: the
//! self-dogfooding check (`docs/spec/ecosystems.md`, "Build order"). Run with
//! `cargo test -- --ignored`; it needs the network.

mod common;

use common::TestEnv;

#[test]
#[ignore = "reaches crates.io"]
fn cargo_fetch_through_kagami_fills_the_disk_cache() {
    let env = TestEnv::new();
    env.write(
        "work/Cargo.toml",
        "[package]\nname = \"probe\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[dependencies]\nitoa = \"=1.0.15\"\n",
    );
    env.write("work/src/main.rs", "fn main() {}\n");
    let cargo_dir = std::env::var_os("CARGO")
        .map(std::path::PathBuf::from)
        .expect("cargo test sets CARGO");
    let toolchain_bin = cargo_dir.parent().expect("cargo's directory").to_path_buf();

    let output = env
        .kagami()
        .env("PATH", format!("{}:/usr/bin:/bin", toolchain_bin.display()))
        .env("CARGO_HOME", env.cargo_home())
        .args(["run", "cargo", "fetch"])
        .output()
        .expect("run cargo fetch");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let layer = env.root.join("cache").join("kagami").join("sha256");
    let stored = std::fs::read_dir(&layer)
        .expect("layer has artifacts")
        .count();
    assert!(stored >= 1, "no artifact stored under {}", layer.display());
    let registry = env.cargo_home().join("registry").join("cache");
    let dirs: Vec<String> = std::fs::read_dir(registry)
        .expect("cargo registry cache")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(dirs.iter().all(|d| d.starts_with("127.0.0.1-")), "{dirs:?}");
}
