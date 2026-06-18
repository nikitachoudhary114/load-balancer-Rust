use crate::backend::SharedPool;
use crate::config::DistributedConfig;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistributedState {
    pub backends: Vec<BackendStateEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendStateEntry {
    pub listener: String,
    pub backend_id: String,
    pub enabled: bool,
    pub healthy: bool,
}

pub trait DistributedStore: Send + Sync {
    fn publish_state(&self, state: &DistributedState) -> anyhow::Result<()>;
    fn fetch_state(&self) -> anyhow::Result<Option<DistributedState>>;
}

pub struct NoopStore;

impl DistributedStore for NoopStore {
    fn publish_state(&self, _state: &DistributedState) -> anyhow::Result<()> {
        Ok(())
    }

    fn fetch_state(&self) -> anyhow::Result<Option<DistributedState>> {
        Ok(None)
    }
}

pub struct EtcdStore {
    endpoints: Vec<String>,
    prefix: String,
    client: reqwest::Client,
}

impl EtcdStore {
    pub fn new(config: &DistributedConfig) -> Self {
        Self {
            endpoints: config.etcd_endpoints.clone(),
            prefix: config.etcd_prefix.clone(),
            client: reqwest::Client::new(),
        }
    }

    fn endpoint(&self) -> &str {
        self.endpoints.first().map(|s| s.as_str()).unwrap_or("http://127.0.0.1:2379")
    }
}

use base64::{engine::general_purpose::STANDARD, Engine};

impl DistributedStore for EtcdStore {
    fn publish_state(&self, state: &DistributedState) -> anyhow::Result<()> {
        let key = format!("{}state", self.prefix);
        let value = serde_json::to_string(state)?;
        let url = format!("{}/v3/kv/put", self.endpoint());
        let body = serde_json::json!({
            "key": STANDARD.encode(key.as_bytes()),
            "value": STANDARD.encode(value.as_bytes()),
        });
        let _ = self.client.post(&url).json(&body).send();
        Ok(())
    }

    fn fetch_state(&self) -> anyhow::Result<Option<DistributedState>> {
        let key = format!("{}state", self.prefix);
        let url = format!("{}/v3/kv/range", self.endpoint());
        let body = serde_json::json!({
            "key": STANDARD.encode(key.as_bytes()),
        });
        let resp = self.client.post(&url).json(&body).send();
        if let Ok(r) = resp {
            if let Ok(text) = r.text() {
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Some(kvs) = parsed.get("kvs").and_then(|v| v.as_array()) {
                        if let Some(first) = kvs.first() {
                            if let Some(val_b64) = first.get("value").and_then(|v| v.as_str()) {
                                if let Ok(bytes) = STANDARD.decode(val_b64) {
                                    if let Ok(json) = String::from_utf8(bytes) {
                                        if let Ok(state) = serde_json::from_str::<DistributedState>(&json) {
                                            return Ok(Some(state));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(None)
    }
}

pub struct ConsulStore {
    addr: String,
    prefix: String,
    client: reqwest::Client,
}

impl ConsulStore {
    pub fn new(config: &DistributedConfig) -> Self {
        Self {
            addr: config.consul_addr.clone(),
            prefix: config.consul_prefix.clone(),
            client: reqwest::Client::new(),
        }
    }
}

impl DistributedStore for ConsulStore {
    fn publish_state(&self, state: &DistributedState) -> anyhow::Result<()> {
        let key = format!("{}state", self.prefix);
        let url = format!("{}/v1/kv/{}", self.addr, key);
        let value = serde_json::to_string(state)?;
        let _ = self.client.put(&url).body(value).send();
        Ok(())
    }

    fn fetch_state(&self) -> anyhow::Result<Option<DistributedState>> {
        let key = format!("{}state", self.prefix);
        let url = format!("{}/v1/kv/{}?raw", self.addr, key);
        let resp = self.client.get(&url).send();
        if let Ok(r) = resp {
            if r.status().is_success() {
                if let Ok(text) = r.text() {
                    if let Ok(state) = serde_json::from_str::<DistributedState>(&text) {
                        return Ok(Some(state));
                    }
                }
            }
        }
        Ok(None)
    }
}

pub fn create_store(config: &DistributedConfig) -> Arc<dyn DistributedStore> {
    match config.backend.as_str() {
        "etcd" => Arc::new(EtcdStore::new(config)),
        "consul" => Arc::new(ConsulStore::new(config)),
        _ => Arc::new(NoopStore),
    }
}

pub fn build_state(pools: &[SharedPool]) -> DistributedState {
    let mut backends = Vec::new();
    for pool in pools {
        for b in pool.backends() {
            backends.push(BackendStateEntry {
                listener: pool.name.clone(),
                backend_id: b.id.clone(),
                enabled: *b.enabled.read(),
                healthy: *b.healthy.read(),
            });
        }
    }
    DistributedState { backends }
}

pub async fn sync_loop(store: Arc<dyn DistributedStore>, pools: Vec<SharedPool>) {
    loop {
        let state = build_state(&pools);
        let _ = store.publish_state(&state);

        if let Ok(Some(remote)) = store.fetch_state() {
            apply_remote_state(&pools, &remote);
        }

        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    }
}

fn apply_remote_state(pools: &[SharedPool], state: &DistributedState) {
    for entry in &state.backends {
        if let Some(pool) = pools.iter().find(|p| p.name == entry.listener) {
            if let Some(backend) = pool.backends().iter().find(|b| b.id == entry.backend_id) {
                *backend.enabled.write() = entry.enabled;
            }
        }
    }
}

