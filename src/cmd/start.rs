use std::fs::{self, OpenOptions};
use std::net::SocketAddr;
use std::process::{Command, Stdio};
use std::time::Duration;

use super::{CmdError, Ctx};
use crate::config::Origin;
use crate::instance::{self, InstanceError};
use crate::runfile;
use crate::upstream::Client;

/// A server binds and writes its run file within milliseconds; this many checks spaced
/// this far apart is the start's whole allowance before it is reported failed.
const CHECKS: u32 = 40;
const CHECK_EVERY: Duration = Duration::from_millis(50);

pub async fn run(ctx: &Ctx, listen: Option<SocketAddr>) -> Result<i32, CmdError> {
    let config = ctx.load()?;
    let key = config.origin.key();
    let client = Client::new()?;
    match instance::find_live(&ctx.paths.run, &key, &client).await {
        Ok(run) => {
            println!(
                "kagami: already running for {key} on http://{}",
                run.address
            );
            return Ok(0);
        }
        Err(InstanceError::NotRunning { .. }) => {}
        Err(e) => return Err(e.into()),
    }

    let log = runfile::log_path(&ctx.paths.run, &key);
    let mut child = spawn_server(&config.origin, listen, &ctx.paths.run, &log)?;
    for _ in 0..CHECKS {
        tokio::time::sleep(CHECK_EVERY).await;
        if child
            .try_wait()
            .map_err(|source| CmdError::Io {
                path: log.clone(),
                source,
            })?
            .is_some()
        {
            return Err(CmdError::StartFailed { log });
        }
        if let Ok(run) = instance::find_live(&ctx.paths.run, &key, &client).await {
            println!("kagami: started for {key} on http://{}", run.address);
            return Ok(0);
        }
    }

    Err(CmdError::StartFailed { log })
}

/// Starts `kagami serve` detached from this terminal, its output going to `log`.
fn spawn_server(
    origin: &Origin,
    listen: Option<SocketAddr>,
    run_dir: &std::path::Path,
    log: &std::path::Path,
) -> Result<std::process::Child, CmdError> {
    let io = |source| CmdError::Io {
        path: log.to_path_buf(),
        source,
    };
    fs::create_dir_all(run_dir).map_err(|source| CmdError::Io {
        path: run_dir.to_path_buf(),
        source,
    })?;
    let out = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .map_err(io)?;
    let err = out.try_clone().map_err(io)?;
    let exe = std::env::current_exe().map_err(|source| CmdError::Spawn {
        program: "kagami".to_string(),
        source,
    })?;

    let mut command = Command::new(exe);
    if let Origin::File(path) = origin {
        command.arg("--config").arg(path);
    }
    command.arg("serve");
    if let Some(addr) = listen {
        command.arg("--listen").arg(addr.to_string());
    }
    command.stdin(Stdio::null()).stdout(out).stderr(err);
    detach(&mut command);

    command.spawn().map_err(|source| CmdError::Spawn {
        program: "kagami serve".to_string(),
        source,
    })
}

/// Its own process group, so the terminal's Ctrl-C reaches only the foreground job.
#[cfg(unix)]
fn detach(command: &mut Command) {
    use std::os::unix::process::CommandExt;

    command.process_group(0);
}

#[cfg(not(unix))]
fn detach(_command: &mut Command) {}
