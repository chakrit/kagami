//! Finding and reading `kagami.toml`, seen through `kagami layers`
//! (`docs/spec/config.md`).

mod common;

use common::TestEnv;

fn layers(env: &TestEnv) -> (i32, String, String) {
    let output = env
        .kagami()
        .arg("layers")
        .output()
        .expect("run kagami layers");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    (output.status.code().expect("exit code"), stdout, stderr)
}

#[test]
fn without_a_file_the_defaults_are_a_disk_cache_before_crates_io() {
    let env = TestEnv::new();

    let (code, stdout, _) = layers(&env);

    assert_eq!(code, 0);
    assert!(stdout.contains("defaults"));
    let cache = env.root.join("cache").join("kagami");
    assert!(stdout.contains(&format!("disk  local  {}  lru  max 5.0GB", cache.display())));
    assert!(stdout.contains("cargo  public  https://index.crates.io/"));
}

#[test]
fn the_nearest_parent_file_wins_over_the_user_file() {
    let env = TestEnv::new();
    env.write(
        "config/kagami/kagami.toml",
        "[sources.cargo]\nmirrors = [\"public\"]\n",
    );
    let nearest = env.write("kagami.toml", "");

    let (_, stdout, _) = layers(&env);

    assert!(stdout.contains(&format!("config: {}", nearest.display())));
}

#[test]
fn the_user_file_is_used_when_no_parent_has_one() {
    let env = TestEnv::new();
    let user = env.write("config/kagami/kagami.toml", "");

    let (_, stdout, _) = layers(&env);

    assert!(stdout.contains(&format!("config: {}", user.display())));
}

#[test]
fn layer_settings_and_variables_are_applied() {
    let env = TestEnv::new();
    env.write(
        "work/kagami.toml",
        "layers = [\"disk\"]\n[layer.disk]\nkind = \"local\"\npath = \"$CACHE_DIR\"\n[layer.disk.cache]\nmode = \"full\"\nmax_size = \"20GB\"\n",
    );

    let output = env
        .kagami()
        .env("CACHE_DIR", "/srv/cache")
        .arg("layers")
        .output()
        .expect("run");

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("disk  local  /srv/cache  full  max 20.0GB"));
    assert!(stdout.contains("no source layer"));
}

/// chakrit, 2026-11-29: a layer left out of the `layers` list is kept for later, like code
/// commented out (`docs/spec/config.md`, "Shape").
#[test]
fn layers_left_out_of_the_list_are_unused_and_not_checked() {
    let env = TestEnv::new();
    env.write(
        "work/kagami.toml",
        "layers = [\"disk\"]\n[layer.disk]\nkind = \"local\"\n[layer.r2]\nkind = \"r2\"\nregion = \"singapore\"\nkey = \"$UNSET_R2_KEY\"\n",
    );

    let (code, stdout, stderr) = layers(&env);

    assert_eq!(code, 0, "{stderr}");
    assert!(
        stdout.contains("unused (not in the layers list): r2"),
        "{stdout}"
    );
}

#[test]
fn an_empty_list_keeps_the_default_chain() {
    let env = TestEnv::new();
    env.write("work/kagami.toml", "[layer.spare]\nkind = \"local\"\n");

    let (code, stdout, stderr) = layers(&env);

    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("disk  local"), "{stdout}");
    assert!(
        stdout.contains("unused (not in the layers list): spare"),
        "{stdout}"
    );
}

#[test]
fn invalid_configs_fail_with_a_usage_error_naming_the_problem() {
    let cases = [
        ("layers = [\"x\"]\n", "has no [layer.x]"),
        (
            "layers = [\"source\", \"disk\"]\n[layer.source]\nkind = \"source\"\n[layer.disk]\nkind = \"local\"\n",
            "must come last",
        ),
        (
            "layers = [\"d\"]\n[layer.d]\nkind = \"r2\"\n",
            "supported kinds",
        ),
        (
            "layers = [\"d\"]\n[layer.d]\nkind = \"local\"\n[layer.d.cache]\nmax_size = \"lots\"\n",
            "not a size",
        ),
        (
            "[sources.cargo]\nmirrors = [\"nope\"]\n",
            "has no [mirrors.nope]",
        ),
        ("path = \"$UNSET_VARIABLE\"\n", "UNSET_VARIABLE is not set"),
        (
            "layers = [\"disk\"]\n[layers.disk]\nkind = \"local\"\n",
            "kagami.toml",
        ),
    ];

    for (text, message) in cases {
        let env = TestEnv::new();
        env.write("work/kagami.toml", text);

        let (code, _, stderr) = layers(&env);

        assert_eq!(code, 1, "exit code for {text:?}");
        assert!(
            stderr.contains(message),
            "{stderr:?} should mention {message:?}"
        );
    }
}

#[test]
fn a_missing_config_flag_path_is_an_error() {
    let env = TestEnv::new();

    let output = env
        .kagami()
        .args(["--config", "absent.toml", "layers"])
        .output()
        .expect("run");

    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no such config file"));
}
