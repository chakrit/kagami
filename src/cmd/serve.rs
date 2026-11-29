use std::net::SocketAddr;
use std::sync::Arc;

use tokio::sync::Notify;

use super::{CmdError, Ctx};
use crate::instance::{self, InstanceError};
use crate::upstream::Client;

pub async fn run(ctx: &Ctx, listen: Option<SocketAddr>) -> Result<i32, CmdError> {
    let config = ctx.load()?;
    let key = config.origin.key();
    let client = Client::new()?;
    match instance::find_live(&ctx.paths.run, &key, &client).await {
        Ok(run) => {
            return Err(CmdError::AlreadyRunning {
                config: key,
                address: run.address,
            });
        }
        Err(InstanceError::NotRunning { .. }) => {}
        Err(e) => return Err(e.into()),
    }

    let bound = instance::bind(&config, &ctx.paths.run, listen, client).await?;
    println!("kagami: serving {key} on http://{}", bound.addr());
    bound.serve(shutdown_requested()).await?;
    Ok(0)
}

/// Completes on Ctrl-C, or on SIGTERM from `kagami stop`.
async fn shutdown_requested() {
    let notify = Arc::new(Notify::new());

    let on_interrupt = notify.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            on_interrupt.notify_one();
        }
    });
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        let on_terminate = notify.clone();
        let mut terminate = signal(SignalKind::terminate()).expect("SIGTERM can be handled");
        tokio::spawn(async move {
            if terminate.recv().await.is_some() {
                on_terminate.notify_one();
            }
        });
    }

    notify.notified().await;
}
