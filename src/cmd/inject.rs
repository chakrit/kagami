use std::net::{Ipv4Addr, SocketAddr};

use super::{CmdError, Ctx};
use crate::cargo;
use crate::runfile;

/// Writes the replacement for the config's stable port, where `kagami start` and
/// `kagami serve` listen unless told otherwise.
pub fn run(ctx: &Ctx) -> Result<i32, CmdError> {
    let config = ctx.load()?;
    let port = runfile::stable_port(&config.origin.key());
    let addr = SocketAddr::new(Ipv4Addr::LOCALHOST.into(), port);
    let path = ctx.paths.cargo_home.join("config.toml");

    cargo::inject(&path, addr)?;
    println!(
        "kagami: cargo now fetches crates.io through http://{addr}, set in {}",
        path.display()
    );
    println!("kagami: keep a server running there with `kagami start`");
    Ok(0)
}
