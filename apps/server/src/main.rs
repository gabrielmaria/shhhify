use std::{fs, sync::Arc};

use shhhhify_server::{
    config::AppConfig,
    db,
    navidrome::client::http_client,
    routes,
    secrets::{KeychainStore, SecretStore},
    state::AppState,
};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("shhhhify_server=info,tower_http=info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .compact()
        .init();

    let config = AppConfig::from_env().map_err(std::io::Error::other)?;
    fs::create_dir_all(&config.data_dir)?;
    fs::create_dir_all(config.data_dir.join("covers"))?;

    let database_path = config.data_dir.join("shhhhify.db");
    let pool = db::connect(&database_path).await?;
    let keychain_service = std::env::var("SHHHHIFY_KEYCHAIN_SERVICE")
        .unwrap_or_else(|_| "com.shhhhify.desktop".into());
    let secrets: Arc<dyn SecretStore> = Arc::new(KeychainStore::new(keychain_service));

    let state = AppState::new(
        pool,
        secrets,
        http_client(),
        config.data_dir.join("covers"),
        config.web_dir.clone(),
    );
    let app = routes::router(state);
    let listener = TcpListener::bind(config.bind).await?;
    tracing::info!(
        address = %config.bind,
        data_dir = %config.data_dir.display(),
        web_dir = %config.web_dir.display(),
        "Shhhhify backend listening"
    );

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
