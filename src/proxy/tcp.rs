use crate::backend::SharedPool;
use crate::config::Config;
use std::sync::Arc;
use tokio::io::copy_bidirectional;
use tokio::net::TcpListener;

pub async fn serve_tcp(pool: SharedPool, bind: &str, listener_name: &str) -> anyhow::Result<()> {
    let listener = TcpListener::bind(bind).await?;
    tracing::info!(bind = %bind, listener = %listener_name, "TCP listener started");

    loop {
        let (mut client, remote) = listener.accept().await?;
        let pool = pool.clone();
        let name = listener_name.to_string();

        tokio::spawn(async move {
            let client_ip = remote.ip().to_string();
            let backend = match pool.select(Some(&client_ip), None) {
                Some(b) => b,
                None => {
                    tracing::warn!(client = %remote, "no healthy TCP backends");
                    return;
                }
            };

            let start = std::time::Instant::now();
            backend.record_request_start();

            let mut upstream = match tokio::net::TcpStream::connect(&backend.address).await {
                Ok(s) => s,
                Err(e) => {
                    backend.record_request_end(false, start.elapsed());
                    tracing::warn!(backend = %backend.id, error = %e, "TCP upstream connect failed");
                    return;
                }
            };

            let result = copy_bidirectional(&mut client, &mut upstream).await;
            let latency = start.elapsed();
            let success = result.is_ok();
            backend.record_request_end(success, latency);
            crate::metrics::record_request(&name, &backend.id, success, latency);
            crate::health::update_metrics_for_pool(&pool);

            if let Err(e) = result {
                tracing::debug!(error = %e, "TCP proxy connection ended");
            }
        });
    }
}

pub fn spawn_tcp_listeners(config: &Config, pools: Vec<SharedPool>) -> Vec<tokio::task::JoinHandle<()>> {
    let mut handles = Vec::new();

    for (listener, pool) in config.listeners.iter().zip(pools.iter()) {
        if listener.protocol != crate::config::Protocol::Tcp {
            continue;
        }
        let bind = listener.bind.clone();
        let name = listener.name.clone();
        let pool = pool.clone();
        handles.push(tokio::spawn(async move {
            if let Err(e) = serve_tcp(pool, &bind, &name).await {
                tracing::error!(error = %e, "TCP listener error");
            }
        }));
    }

    handles
}
