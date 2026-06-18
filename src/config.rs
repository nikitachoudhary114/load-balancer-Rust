use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub server: ServerConfig,
    pub logging: LoggingConfig,
    pub metrics: MetricsConfig,
    pub admin: AdminConfig,
    #[serde(default)]
    pub distributed: DistributedConfig,
    pub listeners: Vec<ListenerConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    #[serde(default = "default_drain_secs")]
    pub shutdown_drain_secs: u64,
    #[serde(default = "default_true")]
    pub hot_reload: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggingConfig {
    #[serde(default = "default_log_level")]
    pub level: String,
    #[serde(default = "default_true")]
    pub json: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricsConfig {
    pub bind: String,
    #[serde(default = "default_metrics_path")]
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminConfig {
    pub bind: String,
    #[serde(default)]
    pub cors_origins: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistributedConfig {
    #[serde(default = "default_distributed_backend")]
    pub backend: String,
    #[serde(default)]
    pub etcd_endpoints: Vec<String>,
    #[serde(default = "default_etcd_prefix")]
    pub etcd_prefix: String,
    #[serde(default = "default_consul_addr")]
    pub consul_addr: String,
    #[serde(default = "default_consul_prefix")]
    pub consul_prefix: String,
}

impl Default for DistributedConfig {
    fn default() -> Self {
        Self {
            backend: default_distributed_backend(),
            etcd_endpoints: vec![],
            etcd_prefix: default_etcd_prefix(),
            consul_addr: default_consul_addr(),
            consul_prefix: default_consul_prefix(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListenerConfig {
    pub name: String,
    pub protocol: Protocol,
    pub bind: String,
    #[serde(default = "default_algorithm")]
    pub algorithm: Algorithm,
    #[serde(default)]
    pub sticky_sessions: bool,
    #[serde(default = "default_sticky_cookie")]
    pub sticky_cookie_name: String,
    #[serde(default)]
    pub rate_limit_per_ip: u64,
    #[serde(default)]
    pub tls: Option<TlsConfig>,
    #[serde(default)]
    pub health_check: HealthCheckConfig,
    #[serde(default)]
    pub circuit_breaker: CircuitBreakerConfig,
    #[serde(default)]
    pub retry: RetryConfig,
    pub backends: Vec<BackendConfig>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Http,
    Https,
    Tcp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Algorithm {
    RoundRobin,
    WeightedRoundRobin,
    LeastConnections,
    IpHash,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TlsConfig {
    pub cert_file: String,
    pub key_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendConfig {
    pub id: String,
    pub address: String,
    #[serde(default = "default_weight")]
    pub weight: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthCheckConfig {
    #[serde(default = "default_health_interval")]
    pub active_interval_secs: u64,
    #[serde(default = "default_passive_fail")]
    pub passive_failure_threshold: u32,
    #[serde(default = "default_passive_success")]
    pub passive_success_threshold: u32,
    #[serde(default = "default_health_timeout")]
    pub timeout_secs: u64,
    #[serde(default = "default_health_path")]
    pub path: String,
}

impl Default for HealthCheckConfig {
    fn default() -> Self {
        Self {
            active_interval_secs: default_health_interval(),
            passive_failure_threshold: default_passive_fail(),
            passive_success_threshold: default_passive_success(),
            timeout_secs: default_health_timeout(),
            path: default_health_path(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CircuitBreakerConfig {
    #[serde(default = "default_cb_failures")]
    pub failure_threshold: u32,
    #[serde(default = "default_cb_success")]
    pub success_threshold: u32,
    #[serde(default = "default_cb_open_duration")]
    pub open_duration_secs: u64,
}

impl Default for CircuitBreakerConfig {
    fn default() -> Self {
        Self {
            failure_threshold: default_cb_failures(),
            success_threshold: default_cb_success(),
            open_duration_secs: default_cb_open_duration(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryConfig {
    #[serde(default = "default_retry_attempts")]
    pub max_attempts: u32,
    #[serde(default = "default_retry_backoff")]
    pub backoff_ms: u64,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_attempts: default_retry_attempts(),
            backoff_ms: default_retry_backoff(),
        }
    }
}

fn default_drain_secs() -> u64 {
    30
}
fn default_true() -> bool {
    true
}
fn default_log_level() -> String {
    "info".into()
}
fn default_metrics_path() -> String {
    "/metrics".into()
}
fn default_distributed_backend() -> String {
    "none".into()
}
fn default_etcd_prefix() -> String {
    "/load-balancer/".into()
}
fn default_consul_addr() -> String {
    "http://127.0.0.1:8500".into()
}
fn default_consul_prefix() -> String {
    "load-balancer/".into()
}
fn default_algorithm() -> Algorithm {
    Algorithm::RoundRobin
}
fn default_sticky_cookie() -> String {
    "LB_SESSION".into()
}
fn default_weight() -> u32 {
    1
}
fn default_health_interval() -> u64 {
    10
}
fn default_passive_fail() -> u32 {
    3
}
fn default_passive_success() -> u32 {
    2
}
fn default_health_timeout() -> u64 {
    5
}
fn default_health_path() -> String {
    "/health".into()
}
fn default_cb_failures() -> u32 {
    5
}
fn default_cb_success() -> u32 {
    2
}
fn default_cb_open_duration() -> u64 {
    30
}
fn default_retry_attempts() -> u32 {
    3
}
fn default_retry_backoff() -> u64 {
    50
}

impl Config {
    pub fn from_file(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let config: Config = toml::from_str(&content)?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        if self.listeners.is_empty() {
            anyhow::bail!("at least one listener is required");
        }
        for listener in &self.listeners {
            if listener.backends.is_empty() {
                anyhow::bail!(
                    "listener '{}' must have at least one backend",
                    listener.name
                );
            }
            if listener.protocol == Protocol::Https && listener.tls.is_none() {
                anyhow::bail!(
                    "listener '{}' requires tls config for https protocol",
                    listener.name
                );
            }
        }
        Ok(())
    }
}
