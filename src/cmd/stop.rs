use std::time::Duration;

use super::{CmdError, Ctx};
use crate::instance;
use crate::process;
use crate::upstream::Client;

/// A server stops as soon as it has closed its listener; this is the whole allowance.
const CHECKS: u32 = 40;
const CHECK_EVERY: Duration = Duration::from_millis(50);

pub async fn run(ctx: &Ctx) -> Result<i32, CmdError> {
    let config = ctx.load()?;
    let key = config.origin.key();
    let client = Client::new()?;
    let run = instance::find_live(&ctx.paths.run, &key, &client).await?;

    process::terminate(run.pid)?;
    for _ in 0..CHECKS {
        tokio::time::sleep(CHECK_EVERY).await;
        if !process::is_alive(run.pid) {
            println!("kagami: stopped the server for {key}");
            return Ok(0);
        }
    }

    Err(CmdError::StopTimedOut { pid: run.pid })
}
