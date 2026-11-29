//! The PATH shim for tools that environment variables cannot point at kagami
//! (`docs/spec/cli.md`, "How `kagami run` injects"). The shim is the kagami binary
//! itself, linked under the tool's name; started under that name, it finds the real
//! tool and runs it with kagami's settings.

use std::ffi::OsString;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cargo::{self, CargoError};

/// The cargo config file holding the source replacement, set by `kagami run`.
pub const CARGO_CONFIG_VAR: &str = "KAGAMI_CARGO_CONFIG";

const CARGO: &str = "cargo";

#[derive(Debug, thiserror::Error)]
pub enum ShimError {
    #[error("{CARGO_CONFIG_VAR} is not set; run cargo through `kagami run`")]
    NoConfig,
    #[error("no `{0}` found on PATH besides kagami's shim")]
    NotFound(&'static str),
    #[error("cannot run {}: {source}", path.display())]
    Exec {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("cannot set up the shim in {}: {source}", path.display())]
    Setup {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(transparent)]
    Cargo(#[from] CargoError),
}

/// True when kagami was started under the cargo shim's name.
pub fn is_cargo(argv0: &OsString) -> bool {
    Path::new(argv0)
        .file_stem()
        .is_some_and(|stem| stem == CARGO)
}

/// Runs the real cargo with the replacement config. `--config` goes after a leading
/// `+toolchain`, which rustup's proxy must see first. On Unix this replaces the shim's
/// process and returns only on failure.
pub fn run_cargo(
    args: Vec<OsString>,
    path_var: Option<OsString>,
    config: Option<OsString>,
) -> Result<i32, ShimError> {
    let config = config.ok_or(ShimError::NoConfig)?;
    let real = find_real(CARGO, path_var.as_ref())?;
    let (toolchain, rest) = match args.first() {
        Some(first) if first.to_string_lossy().starts_with('+') => {
            (Some(first.clone()), &args[1..])
        }
        _ => (None, &args[..]),
    };

    let mut command = Command::new(&real);
    command
        .args(toolchain)
        .arg("--config")
        .arg(config)
        .args(rest);
    exec(command, &real)
}

#[cfg(unix)]
fn exec(mut command: Command, path: &Path) -> Result<i32, ShimError> {
    use std::os::unix::process::CommandExt;

    let source = command.exec();
    Err(ShimError::Exec {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(not(unix))]
fn exec(mut command: Command, path: &Path) -> Result<i32, ShimError> {
    let status = command.status().map_err(|source| ShimError::Exec {
        path: path.to_path_buf(),
        source,
    })?;

    Ok(status.code().unwrap_or(1))
}

/// The first `tool` on PATH that is not kagami itself, so stacked shims from nested
/// `kagami run`s add the settings once and never call each other.
fn find_real(tool: &'static str, path_var: Option<&OsString>) -> Result<PathBuf, ShimError> {
    let me = std::env::current_exe()
        .and_then(|exe| exe.canonicalize())
        .ok();
    let file = format!("{tool}{}", std::env::consts::EXE_SUFFIX);

    path_var
        .map(std::env::split_paths)
        .into_iter()
        .flatten()
        .map(|dir| dir.join(&file))
        .filter(|candidate| candidate.is_file())
        .find(|candidate| candidate.canonicalize().ok() != me)
        .ok_or(ShimError::NotFound(tool))
}

/// A shim directory for one `kagami run`, removed when dropped.
pub struct ShimDir {
    dir: tempfile::TempDir,
    pub cargo_config: PathBuf,
}

impl ShimDir {
    pub fn create(run_dir: &Path, addr: SocketAddr) -> Result<Self, ShimError> {
        let setup = |source| ShimError::Setup {
            path: run_dir.to_path_buf(),
            source,
        };
        std::fs::create_dir_all(run_dir).map_err(setup)?;
        let dir = tempfile::Builder::new()
            .prefix("shim-")
            .tempdir_in(run_dir)
            .map_err(setup)?;

        let me = std::env::current_exe().map_err(setup)?;
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).map_err(setup)?;
        link(
            &me,
            &bin.join(format!("{CARGO}{}", std::env::consts::EXE_SUFFIX)),
        )
        .map_err(setup)?;
        let cargo_config = dir.path().join("cargo-config.toml");
        cargo::write_replacement(&cargo_config, addr)?;

        Ok(Self { dir, cargo_config })
    }

    pub fn bin(&self) -> PathBuf {
        self.dir.path().join("bin")
    }

    pub fn cargo(&self) -> PathBuf {
        self.bin()
            .join(format!("{CARGO}{}", std::env::consts::EXE_SUFFIX))
    }
}

#[cfg(unix)]
fn link(target: &Path, at: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

/// Symlinks need privileges on Windows; a copy of the binary works the same.
#[cfg(not(unix))]
fn link(target: &Path, at: &Path) -> std::io::Result<()> {
    std::fs::copy(target, at).map(|_| ())
}
