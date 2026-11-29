//! `kagami serve` speaking cargo's sparse protocol in front of a fake registry
//! (`docs/spec/ecosystems.md`, `docs/spec/caching.md`).

mod common;

use common::{FakeRegistry, TestEnv, config_with_fake, dep_path, http_get, sha256};

fn setup(cache: &str) -> (TestEnv, FakeRegistry) {
    let env = TestEnv::new();
    let registry = FakeRegistry::start();
    env.write("work/kagami.toml", &config_with_fake(&registry, cache));
    (env, registry)
}

#[test]
fn config_json_points_downloads_back_at_kagami_with_the_checksum() {
    let (env, _registry) = setup("");
    let server = env.serve();

    let response = server.get("/cargo/index/config.json");

    assert_eq!(response.status, 200);
    let json: serde_json::Value = serde_json::from_slice(&response.body).expect("json");
    let expected = format!(
        "http://{}/cargo/dl/{{crate}}/{{version}}/{{sha256-checksum}}",
        server.addr
    );
    assert_eq!(json["dl"], expected);
}

#[test]
fn index_files_are_fetched_once_per_process_and_revalidate_with_304() {
    let (env, registry) = setup("");
    let sum = registry.publish("demo", "1.0.0", b"demo crate bytes");
    let server = env.serve();
    let path = format!("/cargo/index/{}", dep_path("demo"));

    let first = server.get(&path);
    let etag = first.headers.get("etag").expect("etag").clone();
    let second = http_get(server.addr, &path, &[("If-None-Match", &etag)]);
    let third = server.get(&path);

    assert_eq!(first.status, 200);
    assert!(first.text().contains(&sum));
    assert_eq!(second.status, 304);
    assert_eq!(third.body, first.body);
    assert_eq!(registry.count(&format!("/index/{}", dep_path("demo"))), 1);
}

#[test]
fn unknown_crates_are_not_found() {
    let (env, _registry) = setup("");
    let server = env.serve();

    let response = server.get(&format!("/cargo/index/{}", dep_path("nothing")));

    assert_eq!(response.status, 404);
}

#[test]
fn downloads_are_stored_by_checksum_and_served_from_the_layer_after() {
    let (env, registry) = setup("");
    let data = b"demo crate bytes";
    let sum = registry.publish("demo", "1.0.0", data);
    let server = env.serve();
    let path = format!("/cargo/dl/demo/1.0.0/{sum}");

    let first = server.get(&path);
    let second = server.get(&path);

    assert_eq!(first.status, 200);
    assert_eq!(first.body, data);
    assert_eq!(second.body, data);
    assert_eq!(registry.count("/dl/demo/1.0.0/download"), 1);
    let stored = env
        .work()
        .join("cache")
        .join("sha256")
        .join(&sum[..2])
        .join(&sum);
    assert_eq!(std::fs::read(stored).expect("stored artifact"), data);
}

#[test]
fn a_download_that_does_not_match_its_checksum_is_refused_and_not_stored() {
    let (env, registry) = setup("");
    registry.publish("demo", "1.0.0", b"demo crate bytes");
    let wrong = sha256(b"something else");
    let server = env.serve();

    let response = server.get(&format!("/cargo/dl/demo/1.0.0/{wrong}"));

    assert_eq!(response.status, 502);
    assert!(
        !env.work()
            .join("cache")
            .join("sha256")
            .join(&wrong[..2])
            .join(&wrong)
            .exists()
    );
}

#[test]
fn malformed_paths_are_not_found() {
    let (env, _registry) = setup("");
    let server = env.serve();

    assert_eq!(server.get("/cargo/index/../../etc/passwd").status, 404);
    assert_eq!(
        server.get("/cargo/dl/demo/1.0.0/not-a-checksum").status,
        404
    );
    assert_eq!(server.get("/elsewhere").status, 404);
}

#[test]
fn the_run_file_is_removed_when_the_server_stops() {
    let (env, _registry) = setup("");
    let server = env.serve();
    let run_file = server.run_file.clone();

    let status = server.terminate();

    assert!(status.success());
    assert!(!run_file.exists());
}

// -- size limit (`docs/spec/caching.md`, "Size limit") --

#[test]
fn lru_evicts_the_least_recently_used_artifact_to_stay_within_max_size() {
    let (env, registry) = setup("max_size = \"40B\"");
    let old = registry.publish("old", "1.0.0", &[b'o'; 25]);
    let new = registry.publish("new", "1.0.0", &[b'n'; 25]);
    let server = env.serve();

    server.get(&format!("/cargo/dl/old/1.0.0/{old}"));
    server.get(&format!("/cargo/dl/new/1.0.0/{new}"));

    let layer = env.work().join("cache").join("sha256");
    assert!(!layer.join(&old[..2]).join(&old).exists());
    assert!(layer.join(&new[..2]).join(&new).exists());
}

#[test]
fn full_mode_never_evicts_and_passes_through_what_does_not_fit() {
    let (env, registry) = setup("mode = \"full\"\nmax_size = \"40B\"");
    let old = registry.publish("old", "1.0.0", &[b'o'; 25]);
    let new = registry.publish("new", "1.0.0", &[b'n'; 25]);
    let server = env.serve();

    server.get(&format!("/cargo/dl/old/1.0.0/{old}"));
    let response = server.get(&format!("/cargo/dl/new/1.0.0/{new}"));

    let layer = env.work().join("cache").join("sha256");
    assert_eq!(response.body, vec![b'n'; 25]);
    assert!(layer.join(&old[..2]).join(&old).exists());
    assert!(!layer.join(&new[..2]).join(&new).exists());
}

#[test]
fn an_artifact_larger_than_max_size_is_passed_through_and_not_stored() {
    let (env, registry) = setup("max_size = \"10B\"");
    let big = registry.publish("big", "1.0.0", &[b'b'; 25]);
    let server = env.serve();

    let response = server.get(&format!("/cargo/dl/big/1.0.0/{big}"));

    assert_eq!(response.status, 200);
    assert!(
        !env.work()
            .join("cache")
            .join("sha256")
            .join(&big[..2])
            .join(&big)
            .exists()
    );
}

#[test]
fn status_reports_layer_usage() {
    let (env, registry) = setup("max_size = \"1MB\"");
    let sum = registry.publish("demo", "1.0.0", &[b'd'; 100]);
    let server = env.serve();
    server.get(&format!("/cargo/dl/demo/1.0.0/{sum}"));

    let response = server.get("/_kagami/status");

    let json: serde_json::Value = serde_json::from_slice(&response.body).expect("json");
    assert_eq!(json["layers"][0]["name"], "disk");
    assert_eq!(json["layers"][0]["used"], 100);
    assert_eq!(json["layers"][0]["max_size"], 1_000_000);
}
