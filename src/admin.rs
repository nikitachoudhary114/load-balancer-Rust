use crate::backend::SharedPool;
use crate::config::Config;
use axum::{
    body::Body,
    extract::{Path, State},
    http::{self, header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tower_http::cors::{AllowOrigin, Any, CorsLayer};

#[derive(Clone)]
pub struct AdminState {
    pub pools: Arc<parking_lot::RwLock<Vec<SharedPool>>>,
    pub config_path: String,
    pub start_time: Arc<std::time::Instant>,
}

#[derive(Serialize)]
pub struct StatusResponse {
    pub listeners: Vec<ListenerStatus>,
    pub uptime_secs: u64,
}

#[derive(Serialize)]
pub struct ListenerStatus {
    pub name: String,
    pub backends: Vec<crate::backend::BackendSnapshot>,
}

#[derive(Deserialize)]
pub struct BackendToggleRequest {
    pub enabled: bool,
}

#[derive(Serialize)]
pub struct MetricsSummary {
    pub listeners: Vec<ListenerMetrics>,
}

#[derive(Serialize)]
pub struct ListenerMetrics {
    pub name: String,
    pub requests_per_second: f64,
    pub error_rate: f64,
    pub backends: Vec<BackendMetrics>,
}

#[derive(Serialize)]
pub struct BackendMetrics {
    pub id: String,
    pub avg_latency_ms: f64,
    pub error_rate: f64,
    pub circuit_state: String,
}

pub struct AdminServer {
    bind: String,
    cors_origins: Vec<String>,
    state: AdminState,
}

impl AdminServer {
    pub fn new(bind: String, cors_origins: Vec<String>, pools: Vec<SharedPool>, config_path: String) -> Self {
        Self {
            bind,
            cors_origins,
            state: AdminState {
                pools: Arc::new(parking_lot::RwLock::new(pools)),
                config_path,
                start_time: Arc::new(std::time::Instant::now()),
            },
        }
    }

    pub fn pools_handle(&self) -> Arc<parking_lot::RwLock<Vec<SharedPool>>> {
        self.state.pools.clone()
    }

    pub async fn serve(self) -> anyhow::Result<()> {
        let cors = if self.cors_origins.is_empty() {
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any)
        } else {
            let origins: Vec<http::HeaderValue> = self
                .cors_origins
                .iter()
                .filter_map(|o| o.parse().ok())
                .collect();
            CorsLayer::new()
                .allow_origin(AllowOrigin::list(origins))
                .allow_methods(Any)
                .allow_headers(Any)
        };

        let app = Router::new()
            .route("/api/health", get(health_handler))
            .route("/api/status", get(status_handler))
            .route("/api/metrics/summary", get(metrics_summary_handler))
            .route(
                "/api/listeners/:listener/backends/:backend_id",
                post(toggle_backend_handler),
            )
            .route("/api/reload", post(reload_handler))
            .layer(cors)
            .with_state(self.state);

        let listener = tokio::net::TcpListener::bind(&self.bind).await?;
        tracing::info!(bind = %self.bind, "admin API listening");
        axum::serve(listener, app).await?;
        Ok(())
    }
}

async fn health_handler() -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok" }))
}

async fn status_handler(State(state): State<AdminState>) -> impl IntoResponse {
    let pools = state.pools.read();
    let listeners: Vec<ListenerStatus> = pools
        .iter()
        .map(|p| ListenerStatus {
            name: p.name.clone(),
            backends: p.snapshots(),
        })
        .collect();

    Json(StatusResponse {
        listeners,
        uptime_secs: state.start_time.elapsed().as_secs(),
    })
}

async fn metrics_summary_handler(State(state): State<AdminState>) -> impl IntoResponse {
    let pools = state.pools.read();
    let listeners: Vec<ListenerMetrics> = pools
        .iter()
        .map(|p| {
            let snapshots = p.snapshots();
            let backends: Vec<BackendMetrics> = snapshots
                .iter()
                .map(|b| BackendMetrics {
                    id: b.id.clone(),
                    avg_latency_ms: b.avg_latency_ms,
                    error_rate: if b.total_requests > 0 {
                        b.error_count as f64 / b.total_requests as f64
                    } else {
                        0.0
                    },
                    circuit_state: b.circuit_state.clone(),
                })
                .collect();

            let total_requests: u64 = snapshots.iter().map(|b| b.total_requests).sum();
            let total_errors: u64 = snapshots.iter().map(|b| b.error_count).sum();

            ListenerMetrics {
                name: p.name.clone(),
                requests_per_second: crate::metrics::requests_per_second()
                    .with_label_values(&[&p.name])
                    .get(),
                error_rate: if total_requests > 0 {
                    total_errors as f64 / total_requests as f64
                } else {
                    0.0
                },
                backends,
            }
        })
        .collect();

    Json(MetricsSummary { listeners })
}

async fn toggle_backend_handler(
    State(state): State<AdminState>,
    Path((listener, backend_id)): Path<(String, String)>,
    Json(body): Json<BackendToggleRequest>,
) -> impl IntoResponse {
    let pools = state.pools.read();
    let Some(pool) = pools.iter().find(|p| p.name == listener) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "listener not found" })),
        )
            .into_response();
    };

    let Some(backend) = pool.backends().iter().find(|b| b.id == backend_id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "backend not found" })),
        )
            .into_response();
    };

    *backend.enabled.write() = body.enabled;
    tracing::info!(
        listener = %listener,
        backend = %backend_id,
        enabled = body.enabled,
        "backend toggled via admin API"
    );

    Json(serde_json::json!({
        "listener": listener,
        "backend_id": backend_id,
        "enabled": body.enabled
    }))
    .into_response()
}

async fn reload_handler(State(state): State<AdminState>) -> impl IntoResponse {
    match Config::from_file(&state.config_path) {
        Ok(config) => {
            let mut pools = state.pools.write();
            for pool in pools.iter() {
                if let Some(listener) = config.listeners.iter().find(|l| l.name == pool.name) {
                    pool.update_backends(
                        &listener.backends,
                        &listener.health_check,
                        &listener.circuit_breaker,
                    );
                }
            }
            tracing::info!("config reloaded via admin API");
            Json(serde_json::json!({ "status": "reloaded" })).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn serve_metrics_endpoint(bind: &str, path: &str) -> anyhow::Result<()> {
    let metrics_path = path.to_string();
    let app = Router::new().route(&metrics_path, get(move || {
        let path = metrics_path.clone();
        async move {
            let _ = path;
            let buffer = crate::metrics::gather_metrics();
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "text/plain; version=0.0.4")
                .body(Body::from(buffer))
                .unwrap()
        }
    }));

    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!(bind = %bind, path = %path, "metrics server listening");
    axum::serve(listener, app).await?;
    Ok(())
}
