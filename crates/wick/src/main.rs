#![recursion_limit = "256"]

use rust_embed::RustEmbed;
use tracing_subscriber::EnvFilter;

#[derive(RustEmbed)]
#[folder = "../../web/build"]
struct Assets;

const VERSION: &str = env!("WICK_BUILD_VERSION");

fn embedded_asset(path: &str) -> Option<std::borrow::Cow<'static, [u8]>> {
    Assets::get(path).map(|f| f.data)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_env_filter(EnvFilter::from_default_env())
        .try_init();
    wick_daemon::run_cli(wick_daemon::parse_cli(VERSION), VERSION, embedded_asset).await
}
