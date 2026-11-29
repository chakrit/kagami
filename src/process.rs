//! Other kagami processes: whether one still runs, and asking one to stop.

#[derive(Debug, thiserror::Error)]
pub enum ProcessError {
    #[cfg(unix)]
    #[error("cannot signal process {pid}: {reason}")]
    Signal { pid: u32, reason: String },
    #[cfg(not(unix))]
    #[error("stopping a server is not supported on this platform yet")]
    Unsupported,
}

#[cfg(unix)]
pub fn is_alive(pid: u32) -> bool {
    use nix::errno::Errno;
    use nix::sys::signal::kill;
    use nix::unistd::Pid;

    let Ok(raw) = i32::try_from(pid) else {
        return false;
    };

    match kill(Pid::from_raw(raw), None) {
        Ok(()) | Err(Errno::EPERM) => true,
        Err(_) => false,
    }
}

/// Without a liveness check, every holder counts as running, so its locks and run files
/// are never broken.
#[cfg(not(unix))]
pub fn is_alive(_pid: u32) -> bool {
    true
}

/// Sends SIGTERM, which `kagami serve` handles by shutting down cleanly.
#[cfg(unix)]
pub fn terminate(pid: u32) -> Result<(), ProcessError> {
    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;

    let raw = i32::try_from(pid).map_err(|_| ProcessError::Signal {
        pid,
        reason: "process ID out of range".to_string(),
    })?;

    kill(Pid::from_raw(raw), Signal::SIGTERM).map_err(|errno| ProcessError::Signal {
        pid,
        reason: errno.desc().to_string(),
    })
}

#[cfg(not(unix))]
pub fn terminate(_pid: u32) -> Result<(), ProcessError> {
    Err(ProcessError::Unsupported)
}
