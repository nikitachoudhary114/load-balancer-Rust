use crate::backend::{BackendPool, SharedPool};
use crate::config::Config;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

pub fn watch_config(
    path: String,
    pools: std::sync::Arc<parking_lot::RwLock<Vec<SharedPool>>>,
) -> notify::Result<()> {
    let (tx, rx) = mpsc::channel();
    let mut watcher = RecommendedWatcher::new(
        move |res: notify::Result<Event>| {
            if let Ok(event) = res {
                let _ = tx.send(event);
            }
        },
        notify::Config::default().with_poll_interval(Duration::from_secs(2)),
    )?;

    watcher.watch(Path::new(&path), RecursiveMode::NonRecursive)?;

    std::thread::spawn(move || {
        loop {
            match rx.recv() {
                Ok(event) => {
                    if matches!(
                        event.kind,
                        notify::EventKind::Modify(_) | notify::EventKind::Create(_)
                    ) {
                        reload_config(&path, &pools);
                    }
                }
                Err(_) => break,
            }
        }
    });

    Ok(())
}

fn reload_config(path: &str, pools: &parking_lot::RwLock<Vec<SharedPool>>) {
    match Config::from_file(path) {
        Ok(config) => {
            let mut pools_guard = pools.write();
            for pool in pools_guard.iter() {
                if let Some(listener) = config.listeners.iter().find(|l| l.name == pool.name) {
                    pool.update_backends(
                        &listener.backends,
                        &listener.health_check,
                        &listener.circuit_breaker,
                    );
                }
            }
            tracing::info!(path = %path, "hot config reload applied");
        }
        Err(e) => {
            tracing::error!(path = %path, error = %e, "hot config reload failed");
        }
    }
}

pub fn build_pools(config: &Config) -> Vec<SharedPool> {
    config
        .listeners
        .iter()
        .map(|listener| {
            std::sync::Arc::new(BackendPool::new(
                listener.name.clone(),
                listener.algorithm,
                &listener.backends,
                &listener.health_check,
                &listener.circuit_breaker,
            ))
        })
        .collect()
}
