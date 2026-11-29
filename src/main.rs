#![deny(warnings)]

mod cargo;
mod checksum;
mod cmd;
mod config;
mod instance;
mod layer;
mod paths;
mod process;
mod reply;
mod runfile;
mod server;
mod shim;
mod size;
mod upstream;

use clap::Parser;

fn main() {
    let mut args = std::env::args_os();
    let argv0 = args.next().unwrap_or_default();
    if shim::is_cargo(&argv0) {
        std::process::exit(run_cargo_shim(args.collect()));
    }

    rustls::crypto::ring::default_provider()
        .install_default()
        .expect("no TLS provider is installed before main");
    let cli = cmd::Cli::parse();
    let paths = match paths::Paths::from_env() {
        Ok(paths) => paths,
        Err(e) => std::process::exit(cmd::report_paths_error(e)),
    };

    std::process::exit(cmd::run(cli, paths));
}

/// Started under the name `cargo` from a `kagami run` shim directory.
fn run_cargo_shim(args: Vec<std::ffi::OsString>) -> i32 {
    let path_var = std::env::var_os("PATH");
    let config = std::env::var_os(shim::CARGO_CONFIG_VAR);

    match shim::run_cargo(args, path_var, config) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("kagami (cargo shim): {e}");
            2
        }
    }
}
