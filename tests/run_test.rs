//! `kagami run` and its cargo shim, `kagami inject`, and the background lifecycle
//! (`docs/spec/cli.md`). A fake `cargo` on PATH records what the shim hands it.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::process::Output;

use common::{FakeRegistry, TestEnv, config_with_fake};

/// Prints its arguments, `CARGO`, and the file given after `--config`.
const FAKE_CARGO: &str = r#"#!/bin/sh
echo "args: $*"
echo "CARGO=$CARGO"
prev=""
for arg in "$@"; do
  if [ "$prev" = "--config" ]; then cat "$arg"; fi
  prev="$arg"
done
"#;

fn setup() -> (TestEnv, FakeRegistry) {
    let env = TestEnv::new();
    let registry = FakeRegistry::start();
    env.write("work/kagami.toml", &config_with_fake(&registry, ""));
    let cargo = env.write("bin/cargo", FAKE_CARGO);
    std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    (env, registry)
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn the_shim_adds_the_replacement_config_after_the_toolchain() {
    let (env, _registry) = setup();

    let output = env
        .kagami()
        .args(["run", "cargo", "+stable", "build", "--release"])
        .output()
        .expect("run");

    let text = stdout(&output);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("args: +stable --config "), "{text}");
    assert!(text.contains(" build --release\n"), "{text}");
    assert!(
        text.contains("[source.crates-io]\nreplace-with = \"kagami\""),
        "{text}"
    );
    assert!(
        text.contains("registry = \"sparse+http://127.0.0.1:"),
        "{text}"
    );
}

#[test]
fn cargo_is_pointed_at_the_shim_for_build_scripts_and_subcommands() {
    let (env, _registry) = setup();

    let output = env
        .kagami()
        .args(["run", "cargo", "check"])
        .output()
        .expect("run");

    let text = stdout(&output);
    let cargo_line = text
        .lines()
        .find(|l| l.starts_with("CARGO="))
        .expect("CARGO line");
    assert!(cargo_line.ends_with("/bin/cargo"), "{cargo_line}");
    assert!(cargo_line.contains("shim-"), "{cargo_line}");
}

#[test]
fn nested_runs_add_the_settings_once() {
    let (env, _registry) = setup();
    let inner = format!("{} run cargo fetch", common::KAGAMI);

    let output = env
        .kagami()
        .args(["run", "sh", "-c", &inner])
        .output()
        .expect("run");

    let text = stdout(&output);
    assert!(
        output.status.success(),
        "{text} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(text.matches("--config").count(), 1, "{text}");
}

#[test]
fn run_exits_with_the_commands_own_code() {
    let (env, _registry) = setup();

    let output = env
        .kagami()
        .args(["run", "sh", "-c", "exit 7"])
        .output()
        .expect("run");

    assert_eq!(output.status.code(), Some(7));
}

#[test]
fn run_uses_a_running_server_and_leaves_it_running() {
    let (env, _registry) = setup();
    let server = env.serve();

    let output = env
        .kagami()
        .args(["run", "cargo", "fetch"])
        .output()
        .expect("run");

    let text = stdout(&output);
    assert!(
        text.contains(&format!("sparse+http://{}/cargo/index/", server.addr)),
        "{text}"
    );
    assert_eq!(server.get("/_kagami/status").status, 200);
}

#[test]
fn a_server_started_for_one_run_stops_with_it() {
    let (env, _registry) = setup();

    let output = env
        .kagami()
        .args(["run", "sh", "-c", "true"])
        .output()
        .expect("run");

    assert!(output.status.success());
    let leftovers: Vec<_> = std::fs::read_dir(env.run_dir())
        .expect("run dir")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn start_status_and_stop_manage_a_background_server() {
    let (env, _registry) = setup();

    let started = env.kagami().arg("start").output().expect("start");
    let again = env.kagami().arg("start").output().expect("start again");
    let status = env.kagami().arg("status").output().expect("status");
    let stopped = env.kagami().arg("stop").output().expect("stop");
    let after = env.kagami().arg("status").output().expect("status after");
    let stop_again = env.kagami().arg("stop").output().expect("stop again");

    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    assert!(stdout(&started).contains("started for"));
    assert!(stdout(&again).contains("already running"));
    assert!(
        stdout(&status).contains("kagami.toml  http://127.0.0.1:"),
        "{}",
        stdout(&status)
    );
    assert!(
        stdout(&status).contains("  disk  0B of 5.0GB"),
        "{}",
        stdout(&status)
    );
    assert!(
        stopped.status.success(),
        "{}",
        String::from_utf8_lossy(&stopped.stderr)
    );
    assert!(stdout(&after).contains("no servers running"));
    assert_eq!(stop_again.status.code(), Some(2));
}

#[test]
fn inject_adds_the_replacement_to_cargos_config_and_keeps_the_rest() {
    let (env, _registry) = setup();
    let config = env.cargo_home().join("config.toml");
    env.write(
        "home/.cargo/config.toml",
        "# my settings\n[build]\njobs = 2\n",
    );

    let output = env.kagami().arg("inject").output().expect("inject");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = std::fs::read_to_string(config).expect("cargo config");
    assert!(
        text.starts_with("# my settings\n[build]\njobs = 2\n"),
        "{text}"
    );
    assert!(text.contains("replace-with = \"kagami\""), "{text}");
    assert!(
        text.contains("registry = \"sparse+http://127.0.0.1:"),
        "{text}"
    );
}
