use crate::backend::{BackendPool, SharedBackend, SharedPool};
use crate::config::HealthCheckConfig;
use std::sync::Arc;
use std::time::Duration;
use tokio::time;

pub async fn run_health_checker(pools: Vec<SharedPool>) {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .expect("health check client");

    loop {
        for pool in &pools {
            check_pool(&client, pool).await;
        }
        let min_interval = pools
            .iter()
            .map(|p| p.health_config().active_interval_secs)
            .min()
            .unwrap_or(10);
        time::sleep(Duration::from_secs(min_interval)).await;
    }
}

async fn check_pool(client: &reqwest::Client, pool: &BackendPool) {
    let config = pool.health_config();
    let timeout = Duration::from_secs(config.timeout_secs);

    for backend in pool.backends() {
        if !*backend.enabled.read() {
            continue;
        }

        let url = format!(
            "http://{}{}",
            backend.address,
            ensure_path(&backend.health_path)
        );

        let result = time::timeout(timeout, client.get(&url).send()).await;

        match result {
            Ok(Ok(resp)) if resp.status().is_success() => {
                backend.set_healthy(true);
                backend.on_success();
                tracing::debug!(
                    backend = %backend.id,
                    pool = %pool.name,
                    "active health check passed"
                );
            }
            Ok(Ok(resp)) => {
                backend.set_healthy(false);
                tracing::warn!(
                    backend = %backend.id,
                    pool = %pool.name,
                    status = %resp.status(),
                    "active health check failed: bad status"
                );
            }
            Ok(Err(e)) => {
                backend.set_healthy(false);
                tracing::warn!(
                    backend = %backend.id,
                    pool = %pool.name,
                    error = %e,
                    "active health check failed: request error"
                );
            }
            Err(_) => {
                backend.set_healthy(false);
                tracing::warn!(
                    backend = %backend.id,
                    pool = %pool.name,
                    "active health check failed: timeout"
                );
            }
        }
    }
}

fn ensure_path(path: &str) -> String {
    if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    }
}

pub fn update_metrics_for_pool(pool: &BackendPool) {
    for backend in pool.backends() {
        crate::metrics::set_active_connections(
            &pool.name,
            &backend.id,
            backend.active_connections.load(std::sync::atomic::Ordering::Relaxed) as f64,
        );
        crate::metrics::update_error_rates(
            &pool.name,
            &backend.id,
            backend.error_count.load(std::sync::atomic::Ordering::Relaxed),
            backend.total_requests.load(std::sync::atomic::Ordering::Relaxed),
        );
    }
}
