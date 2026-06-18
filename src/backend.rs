use crate::circuit_breaker::{CircuitBreaker, CircuitState};
use crate::config::{Algorithm, BackendConfig, CircuitBreakerConfig, HealthCheckConfig};
use parking_lot::RwLock;
use serde::Serialize;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize)]
pub struct BackendSnapshot {
    pub id: String,
    pub address: String,
    pub weight: u32,
    pub enabled: bool,
    pub healthy: bool,
    pub active_connections: u32,
    pub total_requests: u64,
    pub error_count: u64,
    pub avg_latency_ms: f64,
    pub circuit_state: String,
    pub passive_failures: u32,
}

#[derive(Debug)]
pub struct Backend {
    pub id: String,
    pub address: String,
    pub weight: u32,
    pub enabled: RwLock<bool>,
    pub healthy: RwLock<bool>,
    pub active_connections: AtomicU32,
    pub total_requests: AtomicU64,
    pub error_count: AtomicU64,
    pub latency_sum_us: AtomicU64,
    pub passive_failures: AtomicU32,
    pub passive_successes: AtomicU32,
    pub circuit_breaker: CircuitBreaker,
    pub health_path: String,
    pub passive_failure_threshold: u32,
    pub passive_success_threshold: u32,
}

impl Backend {
    pub fn from_config(cfg: &BackendConfig, health: &HealthCheckConfig, cb: &CircuitBreakerConfig) -> Self {
        Self {
            id: cfg.id.clone(),
            address: cfg.address.clone(),
            weight: cfg.weight,
            enabled: RwLock::new(cfg.enabled),
            healthy: RwLock::new(true),
            active_connections: AtomicU32::new(0),
            total_requests: AtomicU64::new(0),
            error_count: AtomicU64::new(0),
            latency_sum_us: AtomicU64::new(0),
            passive_failures: AtomicU32::new(0),
            passive_successes: AtomicU32::new(0),
            circuit_breaker: CircuitBreaker::new(
                cb.failure_threshold,
                cb.success_threshold,
                Duration::from_secs(cb.open_duration_secs),
            ),
            health_path: health.path.clone(),
            passive_failure_threshold: health.passive_failure_threshold,
            passive_success_threshold: health.passive_success_threshold,
        }
    }

    pub fn is_available(&self) -> bool {
        *self.enabled.read()
            && *self.healthy.read()
            && self.circuit_breaker.state() != CircuitState::Open
    }

    pub fn record_request_start(&self) {
        self.active_connections.fetch_add(1, Ordering::Relaxed);
        self.total_requests.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_request_end(&self, success: bool, latency: Duration) {
        self.active_connections.fetch_sub(1, Ordering::Relaxed);
        self.latency_sum_us.fetch_add(
            latency.as_micros() as u64,
            Ordering::Relaxed,
        );
        if success {
            self.on_success();
        } else {
            self.on_failure();
        }
    }

    pub fn on_success(&self) {
        self.circuit_breaker.record_success();
        let threshold = self.passive_success_threshold;
        let successes = self.passive_successes.fetch_add(1, Ordering::Relaxed) + 1;
        self.passive_failures.store(0, Ordering::Relaxed);
        if successes >= threshold {
            *self.healthy.write() = true;
        }
    }

    pub fn on_failure(&self) {
        self.error_count.fetch_add(1, Ordering::Relaxed);
        self.circuit_breaker.record_failure();
        self.passive_successes.store(0, Ordering::Relaxed);
        let failures = self.passive_failures.fetch_add(1, Ordering::Relaxed) + 1;
        if failures >= self.passive_failure_threshold {
            *self.healthy.write() = false;
        }
    }

    pub fn set_healthy(&self, healthy: bool) {
        *self.healthy.write() = healthy;
        if healthy {
            self.passive_failures.store(0, Ordering::Relaxed);
        }
    }

    pub fn snapshot(&self) -> BackendSnapshot {
        let total = self.total_requests.load(Ordering::Relaxed);
        let latency_sum = self.latency_sum_us.load(Ordering::Relaxed);
        let avg_latency_ms = if total > 0 {
            (latency_sum as f64 / total as f64) / 1000.0
        } else {
            0.0
        };

        BackendSnapshot {
            id: self.id.clone(),
            address: self.address.clone(),
            weight: self.weight,
            enabled: *self.enabled.read(),
            healthy: *self.healthy.read(),
            active_connections: self.active_connections.load(Ordering::Relaxed),
            total_requests: total,
            error_count: self.error_count.load(Ordering::Relaxed),
            avg_latency_ms,
            circuit_state: self.circuit_breaker.state().to_string(),
            passive_failures: self.passive_failures.load(Ordering::Relaxed),
        }
    }
}

pub type SharedBackend = Arc<Backend>;

pub struct BackendPool {
    pub name: String,
    pub algorithm: Algorithm,
    backends: RwLock<Vec<SharedBackend>>,
    round_robin_index: RwLock<usize>,
    weighted_index: RwLock<usize>,
    weighted_expanded: RwLock<Vec<usize>>,
    health_config: HealthCheckConfig,
    last_health_check: RwLock<Instant>,
}

impl BackendPool {
    pub fn new(
        name: String,
        algorithm: Algorithm,
        backend_configs: &[BackendConfig],
        health: &HealthCheckConfig,
        cb: &CircuitBreakerConfig,
    ) -> Self {
        let backends: Vec<SharedBackend> = backend_configs
            .iter()
            .map(|c| Arc::new(Backend::from_config(c, health, cb)))
            .collect();

        let mut weighted_expanded = Vec::new();
        for (idx, b) in backends.iter().enumerate() {
            for _ in 0..b.weight {
                weighted_expanded.push(idx);
            }
        }

        Self {
            name,
            algorithm,
            backends: RwLock::new(backends),
            round_robin_index: RwLock::new(0),
            weighted_index: RwLock::new(0),
            weighted_expanded: RwLock::new(weighted_expanded),
            health_config: health.clone(),
            last_health_check: RwLock::new(Instant::now()),
        }
    }

    pub fn backends(&self) -> Vec<SharedBackend> {
        self.backends.read().clone()
    }

    pub fn health_config(&self) -> &HealthCheckConfig {
        &self.health_config
    }

    pub fn available_backends(&self) -> Vec<SharedBackend> {
        self.backends
            .read()
            .iter()
            .filter(|b| b.is_available())
            .cloned()
            .collect()
    }

    pub fn select(&self, client_ip: Option<&str>, sticky_backend_id: Option<&str>) -> Option<SharedBackend> {
        if let Some(id) = sticky_backend_id {
            if let Some(b) = self.backends.read().iter().find(|b| b.id == id && b.is_available()) {
                return Some(b.clone());
            }
        }

        let available = self.available_backends();
        if available.is_empty() {
            return None;
        }

        match self.algorithm {
            Algorithm::RoundRobin => {
                let mut idx = self.round_robin_index.write();
                let selected = available[*idx % available.len()].clone();
                *idx = idx.wrapping_add(1);
                Some(selected)
            }
            Algorithm::WeightedRoundRobin => {
                let weighted_expanded = self.weighted_expanded.read();
                if weighted_expanded.is_empty() {
                    return self.select_round_robin(&available);
                }
                let mut idx = self.weighted_index.write();
                let backend_idx = weighted_expanded[*idx % weighted_expanded.len()];
                *idx = idx.wrapping_add(1);
                let backends = self.backends.read();
                let target = &backends[backend_idx];
                if target.is_available() {
                    Some(target.clone())
                } else {
                    self.select_round_robin(&available)
                }
            }
            Algorithm::LeastConnections => {
                available
                    .iter()
                    .min_by_key(|b| b.active_connections.load(Ordering::Relaxed))
                    .cloned()
            }
            Algorithm::IpHash => {
                let ip = client_ip.unwrap_or("0.0.0.0");
                let hash = ip_hash(ip);
                let idx = hash as usize % available.len();
                Some(available[idx].clone())
            }
        }
    }

    fn select_round_robin(&self, available: &[SharedBackend]) -> Option<SharedBackend> {
        let mut idx = self.round_robin_index.write();
        let selected = available[*idx % available.len()].clone();
        *idx = idx.wrapping_add(1);
        Some(selected)
    }

    pub fn snapshots(&self) -> Vec<BackendSnapshot> {
        self.backends.read().iter().map(|b| b.snapshot()).collect()
    }

    pub fn update_backends(&self, configs: &[BackendConfig], health: &HealthCheckConfig, cb: &CircuitBreakerConfig) {
        let mut backends = self.backends.write();
        for cfg in configs {
            if let Some(existing) = backends.iter().find(|b| b.id == cfg.id) {
                *existing.enabled.write() = cfg.enabled;
            } else {
                backends.push(Arc::new(Backend::from_config(cfg, health, cb)));
            }
        }
        let mut weighted_expanded = self.weighted_expanded.write();
        weighted_expanded.clear();
        for (idx, b) in backends.iter().enumerate() {
            for _ in 0..b.weight {
                weighted_expanded.push(idx);
            }
        }
    }
}

fn ip_hash(ip: &str) -> u64 {
    ip.bytes().fold(0u64, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(b as u64)
    })
}

pub type SharedPool = Arc<BackendPool>;
