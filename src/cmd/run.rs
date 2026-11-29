use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, ExitStatus};

use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use super::{CmdError, Ctx};
use crate::instance::{self, InstanceError};
use crate::shim::{CARGO_CONFIG_VAR, ShimDir};
use crate::upstream::Client;

/// A server this run started for itself, stopped when the command ends.
struct Owned {
    stop: oneshot::Sender<()>,
    task: JoinHandle<Result<(), InstanceError>>,
}

pub async fn run(ctx: &Ctx, command: Vec<OsString>) -> Result<i32, CmdError> {
    let config = ctx.load()?;
    let key = config.origin.key();
    let client = Client::new()?;

    let (addr, owned) = match instance::find_live(&ctx.paths.run, &key, &client).await {
        Ok(run) => (
            run.socket_addr().ok_or(InstanceError::NotRunning {
                config: key.clone(),
            })?,
            None,
        ),
        Err(InstanceError::NotRunning { .. }) => {
            let bound = instance::bind(&config, &ctx.paths.run, None, client).await?;
            let addr = bound.addr();
            let (stop, stopped) = oneshot::channel();
            let task = tokio::spawn(bound.serve(async { stopped.await.unwrap_or(()) }));
            (addr, Some(Owned { stop, task }))
        }
        Err(e) => return Err(e.into()),
    };
    let shim = ShimDir::create(&ctx.paths.run, addr)?;
    ignore_interrupts();

    let status = run_child(&command, &shim, ctx.paths.path_var.clone()).await;
    if let Some(Owned { stop, task }) = owned {
        // The receiver is gone only when the server already stopped, which is the goal.
        stop.send(()).unwrap_or(());
        task.await??;
    }
    drop(shim);
    Ok(exit_code(status?))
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
/// of dying first and leaving it without a server.
fn ignore_interrupts() {
    tokio::spawn(async { while tokio::signal::ctrl_c().await.is_ok() {} });
}

fn exit_code(status: ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;

        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }

    status.code().unwrap_or(1)
}
