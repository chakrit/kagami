//! The memory layer: a per-process LRU in front of the others (`docs/spec/caching.md`,
//! "Layer kinds" and "Build order").

mod common;

use common::{FakeRegistry, TestEnv};

/// A config with the given lookup list and layer tables, with the fake registry as the
/// only cargo upstream.
fn config(registry: &FakeRegistry, list: &str, tables: &str) -> String {
    format!(
        "layers = [{list}]\n\n{tables}\n[layer.source]\nkind = \"source\"\n\n[sources.cargo]\nmirrors = [\"fake\"]\n\n[mirrors.fake]\nkind = \"cargo\"\nurls = [\"{}\"]\n",
        registry.index_url()
    )
}

const MEMORY: &str = "[layer.mem]\nkind = \"memory\"\n";
const DISK: &str = "[layer.disk]\nkind = \"local\"\npath = \"cache\"\n";

fn disk_copy(env: &TestEnv, sum: &str) -> std::path::PathBuf {
    env.work()
        .join("cache")
        .join("sha256")
        .join(&sum[..2])
        .join(sum)
}

#[test]
fn the_memory_layer_serves_what_it_holds_without_the_layers_below() {
    let env = TestEnv::new();
    let registry = FakeRegistry::start();
    let sum = registry.publish("demo", "1.0.0", b"demo crate bytes");
    let tables = format!("{MEMORY}{DISK}");
    env.write(
        "work/kagami.toml",
        &config(&registry, "\"mem\", \"disk\", \"source\"", &tables),
    );
    let server = env.serve();
    let path = format!("/cargo/dl/demo/1.0.0/{sum}");

    server.get(&path);
    std::fs::remove_file(disk_copy(&env, &sum)).expect("disk copy stored");
    let again = server.get(&path);

    assert_eq!(again.status, 200);
    assert_eq!(again.body, b"demo crate bytes");
    assert_eq!(registry.count("/dl/demo/1.0.0/download"), 1);
}

#[test]
fn a_hit_in_a_lower_layer_is_copied_into_memory() {
    let env = TestEnv::new();
    let registry = FakeRegistry::start();
    let sum = registry.publish("demo", "1.0.0", b"demo crate bytes");
    let path = format!("/cargo/dl/demo/1.0.0/{sum}");
    env.write(
        "work/kagami.toml",
        &config(&registry, "\"disk\", \"source\"", DISK),
    );
    let first = env.serve();
    first.get(&path);
    first.terminate();

    let tables = format!("{MEMORY}{DISK}");
    env.write(
        "work/kagami.toml",
        &config(&registry, "\"mem\", \"disk\", \"source\"", &tables),
    );
    let server = env.serve();
    server.get(&path);
    std::fs::remove_file(disk_copy(&env, &sum)).expect("disk copy stored");
    let from_memory = server.get(&path);

    assert_eq!(from_memory.status, 200);
    assert_eq!(from_memory.body, b"demo crate bytes");
    assert_eq!(registry.count("/dl/demo/1.0.0/download"), 1);
}

#[test]
fn memory_evicts_the_least_recently_used_to_stay_within_max_size() {
    let env = TestEnv::new();
    let registry = FakeRegistry::start();
    let old = registry.publish("old", "1.0.0", &[b'o'; 25]);
    let new = registry.publish("new", "1.0.0", &[b'n'; 25]);
    let tables = format!("{MEMORY}[layer.mem.cache]\nmax_size = \"40B\"\n");
    env.write(
        "work/kagami.toml",
        &config(&registry, "\"mem\", \"source\"", &tables),
    );
    let server = env.serve();

    server.get(&format!("/cargo/dl/old/1.0.0/{old}"));
    server.get(&format!("/cargo/dl/new/1.0.0/{new}"));
    server.get(&format!("/cargo/dl/new/1.0.0/{new}"));
    server.get(&format!("/cargo/dl/old/1.0.0/{old}"));

    assert_eq!(registry.count("/dl/new/1.0.0/download"), 1);
    assert_eq!(registry.count("/dl/old/1.0.0/download"), 2);
}

#[test]
fn status_reports_memory_usage() {
    let env = TestEnv::new();
    let registry = FakeRegistry::start();
    let sum = registry.publish("demo", "1.0.0", &[b'd'; 100]);
    env.write(
        "work/kagami.toml",
        &config(&registry, "\"mem\", \"source\"", MEMORY),
    );
    let server = env.serve();
    server.get(&format!("/cargo/dl/demo/1.0.0/{sum}"));

    let response = server.get("/_kagami/status");

    let json: serde_json::Value = serde_json::from_slice(&response.body).expect("json");
    assert_eq!(json["layers"][0]["name"], "mem");
    assert_eq!(json["layers"][0]["used"], 100);
    assert_eq!(json["layers"][0]["max_size"], 512_000_000);
}

#[test]
fn layers_shows_a_memory_layer_with_its_default_size() {
    let env = TestEnv::new();
    let registry = FakeRegistry::start();
    env.write(
        "work/kagami.toml",
        &config(&registry, "\"mem\", \"source\"", MEMORY),
    );

    let output = env.kagami().arg("layers").output().expect("run layers");

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(stdout.contains("mem  memory  lru  max 512.0MB"), "{stdout}");
}

#[test]
fn a_memory_layer_takes_no_path() {
    let env = TestEnv::new();
    let registry = FakeRegistry::start();
    let tables = "[layer.mem]\nkind = \"memory\"\npath = \"/tmp/x\"\n";
    env.write(
        "work/kagami.toml",
        &config(&registry, "\"mem\", \"source\"", tables),
    );

    let output = env.kagami().arg("layers").output().expect("run layers");

    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("takes no `path`"));
}
