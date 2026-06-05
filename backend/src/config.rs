use clap::{Parser, Subcommand};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Parser, Debug)]
#[command(
    name = "proxy-agent",
    alias = "moms",
    about = "Reverse proxy with request/response logging",
    args_conflicts_with_subcommands = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,

    #[command(flatten)]
    pub run: RunConfig,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Запуск reverse proxy (те же флаги, что и без подкоманды)
    Run(RunConfig),
    /// Подключить домен к proxy-agent в nginx
    Nginx(NginxConfig),
}

#[derive(Parser, Debug, Clone)]
pub struct RunConfig {
    /// Address and port to listen on
    #[arg(long, default_value = "0.0.0.0:8080")]
    pub listen: String,

    /// Upstream backend URL
    #[arg(long, default_value = "http://127.0.0.1:80")]
    pub upstream: String,

    /// Log file (append). Use `-` for stdout.
    #[arg(long, default_value = "proxy-agent.log")]
    pub log_file: String,

    /// Trust X-Forwarded-For / X-Real-IP / Forwarded for client IP
    #[arg(long, default_value_t = true)]
    pub trust_forwarded: bool,
}

#[derive(Parser, Debug, Clone)]
pub struct NginxConfig {
    /// Domain name (server_name)
    pub domain: String,

    /// proxy-agent listen port on localhost
    #[arg(long, default_value = "7070")]
    pub proxy_port: u16,

    /// nginx configuration root
    #[arg(long, default_value = "/etc/nginx")]
    pub nginx_root: PathBuf,

    /// Path to nginx binary (auto-detect if omitted)
    #[arg(long)]
    pub nginx_bin: Option<PathBuf>,

    /// Print changes without writing
    #[arg(long)]
    pub dry_run: bool,

    /// Do not reload nginx after successful test
    #[arg(long)]
    pub no_reload: bool,

    /// Only run `nginx -t` (no file changes)
    #[arg(long)]
    pub test_only: bool,
}

impl RunConfig {
    pub fn listen_addr(&self) -> Result<SocketAddr, String> {
        self.listen
            .parse()
            .map_err(|e| format!("invalid --listen address: {e}"))
    }

    pub fn upstream_uri(&self) -> Result<http::Uri, String> {
        self.upstream
            .parse()
            .map_err(|e| format!("invalid --upstream URL: {e}"))
    }
}

pub const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(30);
