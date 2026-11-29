//! The directories kagami reads and writes, resolved once in `main` from the environment
//! and passed down (`docs/spec/rust.md`, "Code layout"). XDG first, then Unix convention;
//! an empty variable counts as unset.

use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum PathsError {
    #[error("cannot find the home directory: set HOME")]
    NoHome,
    #[error("cannot read the current directory: {0}")]
    Cwd(std::io::Error),
}

/// Where kagami keeps its files. Every field already ends in kagami's own folder.
#[derive(Debug, Clone)]
pub struct Paths {
    pub cwd: PathBuf,
    /// `$XDG_CONFIG_HOME/kagami`
    pub config: PathBuf,
    /// `$XDG_CACHE_HOME/kagami`
    pub cache: PathBuf,
    /// `$XDG_RUNTIME_DIR/kagami`, else `run/` under the cache folder (macOS has no
    /// runtime directory).
    pub run: PathBuf,
    /// `$CARGO_HOME`, else `~/.cargo`, where `kagami inject` edits cargo's config.
    pub cargo_home: PathBuf,
    /// `PATH`, for `kagami run` to put its shim first.
    pub path_var: Option<OsString>,
}

impl Paths {
    pub fn from_env() -> Result<Self, PathsError> {
        let cwd = std::env::current_dir().map_err(PathsError::Cwd)?;
        resolve(cwd, |key| std::env::var_os(key))
    }
}

fn resolve(cwd: PathBuf, get: impl Fn(&str) -> Option<OsString>) -> Result<Paths, PathsError> {
    let home = base_dir(&get, HOME_VAR).ok_or(PathsError::NoHome)?;

    let config_home = base_dir(&get, CONFIG_VAR).unwrap_or_else(|| home.join(CONFIG_FALLBACK));
    let cache_home = base_dir(&get, CACHE_VAR).unwrap_or_else(|| home.join(CACHE_FALLBACK));
    let cache = cache_home.join("kagami");
    let from_runtime =
        non_empty(get("XDG_RUNTIME_DIR")).map(|dir| PathBuf::from(dir).join("kagami"));
    let run = from_runtime.unwrap_or_else(|| cache.join("run"));
    let cargo_home = base_dir(&get, "CARGO_HOME").unwrap_or_else(|| home.join(".cargo"));

    Ok(Paths {
        cwd,
        config: config_home.join("kagami"),
        cache,
        run,
        cargo_home,
        path_var: get("PATH"),
    })
}

#[cfg(unix)]
const HOME_VAR: &str = "HOME";
#[cfg(windows)]
const HOME_VAR: &str = "USERPROFILE";

#[cfg(unix)]
const CONFIG_VAR: &str = "XDG_CONFIG_HOME";
#[cfg(windows)]
const CONFIG_VAR: &str = "APPDATA";

#[cfg(unix)]
const CACHE_VAR: &str = "XDG_CACHE_HOME";
#[cfg(windows)]
const CACHE_VAR: &str = "LOCALAPPDATA";

const CONFIG_FALLBACK: &str = ".config";
const CACHE_FALLBACK: &str = ".cache";

fn base_dir(get: &impl Fn(&str) -> Option<OsString>, key: &str) -> Option<PathBuf> {
    non_empty(get(key)).map(PathBuf::from)
}

fn non_empty(value: Option<OsString>) -> Option<OsString> {
    value.filter(|v| !v.is_empty())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let map: HashMap<String, OsString> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), OsString::from(v)))
            .collect();
        move |key| map.get(key).cloned()
    }

    fn cwd() -> PathBuf {
        PathBuf::from("/work")
    }

    #[test]
    fn xdg_variables_win() {
        let paths = resolve(
            cwd(),
            env(&[
                ("HOME", "/h"),
                ("XDG_CONFIG_HOME", "/c"),
                ("XDG_CACHE_HOME", "/k"),
                ("XDG_RUNTIME_DIR", "/r"),
            ]),
        )
        .expect("resolves");

        assert_eq!(paths.config, PathBuf::from("/c/kagami"));
        assert_eq!(paths.cache, PathBuf::from("/k/kagami"));
        assert_eq!(paths.run, PathBuf::from("/r/kagami"));
    }

    #[test]
    fn empty_variables_fall_back_to_home() {
        let paths = resolve(
            cwd(),
            env(&[
                ("HOME", "/h"),
                ("XDG_CONFIG_HOME", ""),
                ("XDG_RUNTIME_DIR", ""),
            ]),
        )
        .expect("resolves");

        assert_eq!(paths.config, PathBuf::from("/h/.config/kagami"));
        assert_eq!(paths.cache, PathBuf::from("/h/.cache/kagami"));
        assert_eq!(paths.run, PathBuf::from("/h/.cache/kagami/run"));
    }

    #[test]
    fn missing_home_is_an_error() {
        let result = resolve(cwd(), env(&[("XDG_CONFIG_HOME", "/c")]));

        assert!(matches!(result, Err(PathsError::NoHome)));
    }
}
