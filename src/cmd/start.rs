use std::net::SocketAddr;

use super::{CmdError, Ctx};
use crate::instance;
use crate::upstream::Client;

pub async fn run(ctx: &Ctx, listen: Option<SocketAddr>) -> Result<i32, CmdError> {
    let config = ctx.load()?;
    let key = config.origin.key();
    let client = Client::new()?;

    let (run, found) = instance::ensure(&config, &ctx.paths.run, listen, &client).await?;
    println!(
        "kagami: {} for {key} on http://{}",
        found.label(),
        run.address
    );
    Ok(0)
}
