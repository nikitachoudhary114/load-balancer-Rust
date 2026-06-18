use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::time;

pub struct ShutdownCoordinator {
    draining: AtomicBool,
    drain_duration: Duration,
}

impl ShutdownCoordinator {
    pub fn new(drain_secs: u64) -> Arc<Self> {
        Arc::new(Self {
            draining: AtomicBool::new(false),
            drain_duration: Duration::from_secs(drain_secs),
        })
    }

    pub fn is_draining(&self) -> bool {
        self.draining.load(Ordering::SeqCst)
    }

    pub async fn initiate_shutdown(self: &Arc<Self>) {
        self.draining.store(true, Ordering::SeqCst);
        tracing::info!(
            drain_secs = self.drain_duration.as_secs(),
            "graceful shutdown: draining connections"
        );
        time::sleep(self.drain_duration).await;
        tracing::info!("graceful shutdown complete");
    }
}

pub async fn wait_for_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut sigterm = signal(SignalKind::terminate()).expect("SIGTERM handler");
        let mut sigint = signal(SignalKind::interrupt()).expect("SIGINT handler");

        tokio::select! {
            _ = sigterm.recv() => tracing::info!("received SIGTERM"),
            _ = sigint.recv() => tracing::info!("received SIGINT"),
        }
    }

    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c()
            .await
            .expect("ctrl-c handler");
        tracing::info!("received shutdown signal");
    }
}
