mod body_sniffer;
mod client_ip;
mod config;
mod logger;
mod nginx;
mod proxy;
mod server;

use config::{Cli, Command, RunConfig};
use clap::Parser;
use std::io::Write as _;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let _ = writeln!(
        std::io::stderr(),
        "proxy-agent {VERSION} (pid {})",
        std::process::id()
    );

    let cli = Cli::parse();

    let result = match cli.command {
        Some(Command::Nginx(cfg)) => nginx::run(cfg),
        Some(Command::Run(cfg)) => run_server(cfg),
        None => run_server(cli.run),
    };

    if let Err(err) = result {
        eprintln!("proxy-agent failed: {err}");
        let mut source = err.source();
        while let Some(cause) = source {
            eprintln!("  caused by: {cause}");
            source = cause.source();
        }
        std::process::exit(1);
    }
}

fn run_server(
    config: RunConfig,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    rt.block_on(server::run(config))
}
