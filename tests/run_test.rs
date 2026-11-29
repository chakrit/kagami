//! `kagami run` and its cargo shim, `kagami inject`, and the background lifecycle
//! (`docs/spec/cli.md`). A fake `cargo` on PATH records what the shim hands it.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Output, Stdio};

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

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The registry line the shim handed cargo, which names the server's address.
fn registry_line(output: &Output) -> String {
    stdout(output)
        .lines()
        .find(|l| l.starts_with("registry = "))
        .expect("registry line")
        .to_string()
}

fn read_json(path: &Path) -> serde_json::Value {
    let text = std::fs::read_to_string(path).expect("run file");
    serde_json::from_str(&text).expect("run file json")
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
fn a_server_started_by_run_keeps_serving_later_runs() {
    let (env, _registry) = setup();

    let first = env
        .kagami()
        .args(["run", "cargo", "fetch"])
        .output()
        .expect("first run");
    let status = env.kagami().arg("status").output().expect("status");
    let second = env
        .kagami()
        .args(["run", "cargo", "fetch"])
        .output()
        .expect("second run");

    assert!(first.status.success(), "{}", stderr(&first));
    assert!(
        stdout(&status).contains("kagami.toml  http://127.0.0.1:"),
        "{}",
        stdout(&status)
    );
    assert_eq!(registry_line(&first), registry_line(&second));
}

#[test]
fn two_runs_at_once_share_one_server() {
    let (env, _registry) = setup();

    let runs: Vec<_> = (0..2)
        .map(|_| {
            env.kagami()
                .args(["run", "cargo", "fetch"])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("spawn run")
        })
        .collect();
    let outputs: Vec<Output> = runs
        .into_iter()
        .map(|run| run.wait_with_output().expect("wait run"))
        .collect();

    for output in &outputs {
        assert!(output.status.success(), "{}", stderr(output));
    }
    assert_eq!(registry_line(&outputs[0]), registry_line(&outputs[1]));
}

#[test]
fn a_second_server_for_one_config_is_refused() {
    let (env, _registry) = setup();

    let mut servers: Vec<Child> = (0..2)
        .map(|_| {
            env.kagami()
                .args(["serve", "--listen", "127.0.0.1:0"])
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .expect("spawn serve")
        })
        .collect();
    let first_exited = common::wait_for(|| {
        servers
            .iter_mut()
            .position(|server| server.try_wait().expect("try_wait").is_some())
    });
    let loser = servers
        .remove(first_exited)
        .wait_with_output()
        .expect("loser output");
    let mut winner = servers.remove(0);
    let winner_runs = winner.try_wait().expect("try_wait").is_none();
    winner.kill().expect("kill winner");
    winner.wait().expect("reap winner");

    assert!(winner_runs, "both servers exited");
    assert!(!loser.status.success());
    assert!(
        stderr(&loser).contains("already runs at http://127.0.0.1:"),
        "{}",
        stderr(&loser)
    );
}

#[test]
fn a_server_of_another_kagami_version_is_refused() {
    let (env, _registry) = setup();
    let started = env.kagami().arg("start").output().expect("start");
    let run_file = common::first_run_file(&env.run_dir()).expect("run file");
    let mut json = read_json(&run_file);
    json["version"] = "0.0.1".into();
    std::fs::write(&run_file, json.to_string()).expect("rewrite run file");

    let output = env
        .kagami()
        .args(["run", "sh", "-c", "true"])
        .output()
        .expect("run");

    assert!(started.status.success(), "{}", stderr(&started));
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains(&format!(
            "version mismatch: server v0.0.1, client v{}",
            env!("CARGO_PKG_VERSION")
        )),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_run_file_left_by_a_dead_server_is_replaced() {
    let (env, _registry) = setup();
    let started = env.kagami().arg("start").output().expect("start");
    let run_file = common::first_run_file(&env.run_dir()).expect("run file");
    let mut json = read_json(&run_file);
    let stopped = env.kagami().arg("stop").output().expect("stop");
    // Above every PID macOS hands out (99998) and Linux's default limit (4194304).
    json["pid"] = 4_194_305.into();
    std::fs::write(&run_file, json.to_string()).expect("leave a dead run file");

    let output = env
        .kagami()
        .args(["run", "cargo", "fetch"])
        .output()
        .expect("run");

    assert!(started.status.success(), "{}", stderr(&started));
    assert!(stopped.status.success(), "{}", stderr(&stopped));
    assert!(output.status.success(), "{}", stderr(&output));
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
