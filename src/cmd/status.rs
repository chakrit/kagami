use super::{CmdError, Ctx};
use crate::instance;
use crate::process;
use crate::runfile;
use crate::size;
use crate::upstream::Client;

pub async fn run(ctx: &Ctx) -> Result<i32, CmdError> {
    let client = Client::new()?;
    let runs = runfile::list(&ctx.paths.run)?;

    let mut shown = 0;
    for (_, run) in runs {
        if !process::is_alive(run.pid) {
            continue;
        }
        let Ok(status) = instance::probe(&run, &client).await else {
            continue;
        };
        println!(
            "{}  http://{}  pid {}",
            status.config, run.address, status.pid
        );
        for layer in status.layers {
            println!(
                "  {}  {} of {}",
                layer.name,
                size::format(layer.used),
                size::format(layer.max_size)
            );
        }
        shown += 1;
    }

    if shown == 0 {
        println!("kagami: no servers running");
    }
    Ok(0)
}
