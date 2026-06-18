mod admin;
mod backend;
mod circuit_breaker;
mod config;
mod distributed;
mod health;
mod logging;
mod metrics;
mod proxy;
mod rate_limit;
mod reload;
mod shutdown;
mod sticky;
mod tls;

use crate::admin::AdminServer;
use crate::config::Config;
use crate::distributed::{create_store, sync_loop};
use crate::health::run_health_checker;
use crate::proxy::http;
use crate::proxy::tcp;
use crate::reload::{build_pools, watch_config};
use crate::shutdown::{wait_for_signal, ShutdownCoordinator};
use std::env;
use std::sync::Arc;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config_path = env::args()
        .nth(1)
        .unwrap_or_else(|| "config/load-balancer.toml".to_string());

    let config = Config::from_file(&config_path)?;
    logging::init(&config.logging.level, config.logging.json);

    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        config = %config_path,
        listeners = config.listeners.len(),
        "starting load balancer"
    );

    let pools = build_pools(&config);
    let pools_arc = Arc::new(parking_lot::RwLock::new(pools.clone()));
    let shutdown = ShutdownCoordinator::new(config.server.shutdown_drain_secs);

    if config.server.hot_reload {
        let pools_for_watch = pools_arc.clone();
        if let Err(e) = watch_config(config_path.clone(), pools_for_watch) {
            tracing::warn!(error = %e, "config hot-reload watcher failed to start");
        }
    }

    let health_pools = pools.clone();
    tokio::spawn(async move {
        run_health_checker(health_pools).await;
    });

    let distributed_store = create_store(&config.distributed);
    if config.distributed.backend != "none" {
        let sync_pools = pools.clone();
        let store = distributed_store.clone();
        tokio::spawn(async move {
            sync_loop(store, sync_pools).await;
        });
    }

    let metrics_bind = config.metrics.bind.clone();
    let metrics_path = config.metrics.path.clone();
    tokio::spawn(async move {
        if let Err(e) = admin::serve_metrics_endpoint(&metrics_bind, &metrics_path).await {
            tracing::error!(error = %e, "metrics server error");
        }
    });

    let admin = AdminServer::new(
        config.admin.bind.clone(),
        config.admin.cors_origins.clone(),
        pools.clone(),
        config_path.clone(),
    );
    let admin_pools = admin.pools_handle();
    tokio::spawn(async move {
        if let Err(e) = admin.serve().await {
            tracing::error!(error = %e, "admin server error");
        }
    });

    let _http_handles = http::spawn_listeners(&config, pools.clone());
    let _tcp_handles = tcp::spawn_tcp_listeners(&config, pools.clone());

    wait_for_signal().await;
    shutdown.initiate_shutdown().await;

    *admin_pools.write() = pools;
    Ok(())
}
