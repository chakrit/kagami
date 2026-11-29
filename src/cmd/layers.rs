use super::{CmdError, Ctx};
use crate::config::{CacheKind, Origin};
use crate::size;

pub fn run(ctx: &Ctx) -> Result<i32, CmdError> {
    let config = ctx.load()?;

    match &config.origin {
        Origin::File(path) => println!("config: {}", path.display()),
        Origin::Defaults => println!("config: defaults (no kagami.toml found)"),
    }
    for layer in &config.layers {
        let kind = match &layer.kind {
            CacheKind::Memory => "memory".to_string(),
            CacheKind::Local { path } => format!("local  {}", path.display()),
        };
        println!(
            "{}  {kind}  {}  max {}",
            layer.name,
            layer.mode.label(),
            size::format(layer.max_size)
        );
    }
    match &config.source {
        Some(source) => {
            println!("{}  source", source.name);
            for upstream in &source.cargo {
                println!("  cargo  {}  {}", upstream.name, upstream.url);
            }
        }
        None => println!("no source layer: a miss in every layer is a miss"),
    }
    if !config.unused.is_empty() {
        println!(
            "unused (not in the layers list): {}",
            config.unused.join(", ")
        );
    }
    Ok(0)
}
