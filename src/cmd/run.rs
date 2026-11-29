use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, ExitStatus};

use super::{CmdError, Ctx};
use crate::instance::{self, InstanceError};
use crate::shim::{CARGO_CONFIG_VAR, ShimDir};
use crate::upstream::Client;

pub async fn run(ctx: &Ctx, command: Vec<OsString>) -> Result<i32, CmdError> {
    let config = ctx.load()?;
    let key = config.origin.key();
    let client = Client::new()?;

    let (run, _) = instance::ensure(&config, &ctx.paths.run, None, &client).await?;
    let addr = run
        .socket_addr()
        .ok_or(InstanceError::NotRunning { config: key })?;
    let shim = ShimDir::create(&ctx.paths.run, addr)?;
    ignore_interrupts();

    let status = run_child(&command, &shim, ctx.paths.path_var.clone()).await?;
    Ok(exit_code(status))
}

async fn run_child(
    command: &[OsString],
    shim: &ShimDir,
    path_var: Option<OsString>,
) -> Result<ExitStatus, CmdError> {
    let (program, args) = command.split_first().expect("clap requires a command");
    let path = shim_first(shim.bin(), path_var);
    let spawn_error = |source| CmdError::Spawn {
        program: program.to_string_lossy().into_owned(),
        source,
    };

    let mut child = Command::new(program)
        .args(args)
        .env("PATH", path)
        .env("CARGO", shim.cargo())
        .env(CARGO_CONFIG_VAR, &shim.cargo_config)
        .spawn()
        .map_err(spawn_error)?;
    let waited = tokio::task::spawn_blocking(move || child.wait()).await?;
    waited.map_err(spawn_error)
}

fn shim_first(bin: PathBuf, path_var: Option<OsString>) -> OsString {
    let rest: Vec<PathBuf> = path_var
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();

    std::env::join_paths(std::iter::once(bin).chain(rest))
        .expect("PATH entries came from PATH itself")
}

/// The terminal's Ctrl-C reaches the child too; kagami waits for it to finish instead
/// of dying first and removing the shim the child runs through.
fn ignore_interrupts() {
    tokio::spawn(async { while tokio::signal::ctrl_c().await.is_ok() {} });
}

fn exit_code(status: ExitStatus) -> i32 {
    {
        use std::os::unix::process::ExitStatusExt;

        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }

    status.code().unwrap_or(1)
}
