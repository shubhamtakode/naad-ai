mod api;
mod auth;
mod setup;

use std::net::SocketAddr;
use std::path::PathBuf;

use naad_core::{default_data_dir, load_or_create_api_token, validate_config};
use naad_pipeline::NaadRuntime;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("naad=info".parse()?))
        .init();

    let data_dir = std::env::var("NAAD_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|_| default_data_dir())?;
    let runtime = NaadRuntime::bootstrap(data_dir)?;
    {
        let cfg = runtime.config.read().await;
        validate_config(&cfg)?;
    }
    runtime.log_provider_health().await;
    let api_token = {
        let store = runtime.store.lock().unwrap();
        load_or_create_api_token(&runtime.data_dir, &store)?
    };
    let bind: SocketAddr = runtime
        .config
        .read()
        .await
        .api
        .bind_addr
        .parse()?;

    let app = api::router(runtime, api_token);
  tracing::info!(%bind, "naad daemon listening");
    let listener = tokio::net::TcpListener::bind(bind).await?;
    axum::serve(listener, app).await?;
    Ok(())
}