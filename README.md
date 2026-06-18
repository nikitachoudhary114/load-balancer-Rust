# Production-Grade Load Balancer

A high-performance Layer 4/7 load balancer written in Rust, with a React admin dashboard, Kubernetes deployment manifests, and benchmarking tooling.

## Architecture

```
                    ┌─────────────────────────────────────────────┐
                    │              Load Balancer (Rust)            │
                    │  ┌─────────┐  ┌──────────┐  ┌────────────┐  │
  Clients ─────────►│  │ HTTP/L7 │  │ HTTPS/TLS│  │  TCP/L4    │  │
                    │  │  :8080  │  │  :8443   │  │   :9000    │  │
                    │  └────┬────┘  └────┬─────┘  └─────┬──────┘  │
                    │       │            │               │         │
                    │  ┌────▼────────────▼───────────────▼──────┐  │
                    │  │  Algorithm │ Health │ Circuit Breaker  │  │
                    │  │  Sticky    │ Retry  │ Rate Limit       │  │
                    │  └────────────────┬───────────────────────┘  │
                    │                   │                            │
                    │  ┌────────────────▼───────────────────────┐  │
                    │  │  Admin API :8081  │  Metrics :9090     │  │
                    │  └────────────────────────────────────────┘  │
                    └──────────────────────┬──────────────────────────┘
                                           │
              ┌────────────────────────────┼────────────────────────────┐
              ▼                            ▼                            ▼
        ┌───────────┐              ┌───────────┐              ┌───────────┐
        │ Backend 1 │              │ Backend 2 │              │ Backend 3 │
        └───────────┘              └───────────┘              └───────────┘

  Dashboard (Next.js :3000) ──poll──► Admin API :8081
  Prometheus ──scrape──► Metrics :9090
  etcd/Consul ◄──sync──► Distributed state (optional)
```

## Features

### Phase 1 — Core Load Balancer
- **TCP (L4)** and **HTTP (L7)** proxying via Tokio + Hyper
- **Algorithms:** Round Robin, Weighted Round Robin, Least Connections, IP Hash
- **Health checks:** Active (HTTP polling) and passive (failure counting)
- **Prometheus metrics:** requests/sec, latency histograms, error rate, active connections
- **Structured JSON logging** with per-request ID tracing
- **TOML configuration** for backends, ports, and routing rules

### Phase 2 — Resilience & Advanced Features
- **TLS termination** with tokio-rustls and SNI support
- **Sticky sessions** via HTTP cookies
- **Circuit breaker** per backend (closed → open → half-open)
- **Retry logic** with fallback to healthy backends
- **Connection pooling** (reqwest idle pool) and graceful shutdown with drain
- **Rate limiting** per client IP (token bucket via governor)
- **WebSocket, SSE, and long-polling** passthrough
- **Hot config reload** via file watcher (notify)
- **Admin REST API** for live backend control

### Phase 3 — Dashboard, Infra & Distribution
- **Next.js dashboard** with Recharts real-time graphs
- **Distributed config** via etcd or Consul
- **Docker** multi-stage build + docker-compose demo
- **Kubernetes** Deployment, Service, ConfigMap, HPA
- **Benchmarking** with wrk and k6 vs NGINX and HAProxy

## Project Structure

```
load-balancer/
├── src/                  # Rust load balancer core
├── dashboard/            # Next.js admin UI
├── infra/                # Dockerfile, docker-compose, k8s manifests
├── bench/                # wrk & k6 benchmark scripts
├── config/               # TOML configuration files
└── README.md
```

## Quick Start

### Prerequisites
- Rust 1.75+ (2021 edition)
- Node.js 20+ (for dashboard)
- Docker & Docker Compose (for containerized demo)

### Run with Docker Compose

```bash
cd infra
docker compose up --build
```

| Service        | URL                        |
|----------------|----------------------------|
| Load Balancer  | http://localhost:8080      |
| Admin API      | http://localhost:8081      |
| Prometheus     | http://localhost:9090/metrics |
| Dashboard      | http://localhost:3000      |

### Run Locally (Rust)

```bash
# Build and run
cargo build --release
cargo run -- config/docker.toml

# Or use the full config (requires TLS certs in config/certs/)
cargo run -- config/load-balancer.toml
```

### Run Dashboard

```bash
cd dashboard
npm install
NEXT_PUBLIC_ADMIN_API_URL=http://localhost:8081 npm run dev
```

Open http://localhost:3000

## Configuration

Edit `config/load-balancer.toml` (or `config/docker.toml` for Docker):

```toml
[[listeners]]
name = "http-main"
protocol = "http"          # http | https | tcp
bind = "0.0.0.0:8080"
algorithm = "round_robin"    # round_robin | weighted_round_robin | least_connections | ip_hash
sticky_sessions = true
rate_limit_per_ip = 1000

[[listeners.backends]]
id = "backend-1"
address = "127.0.0.1:3001"
weight = 1
enabled = true
```

Config hot-reload is enabled by default — edit the TOML file and changes apply without restart.

## Admin API

| Method | Endpoint | Description |
|--------|----------|-------------|
| GET | `/api/health` | Health check |
| GET | `/api/status` | All listeners and backend status |
| GET | `/api/metrics/summary` | Aggregated metrics for dashboard |
| POST | `/api/listeners/:name/backends/:id` | Enable/disable backend `{"enabled": true}` |
| POST | `/api/reload` | Force config reload |

## Prometheus Metrics

| Metric | Type | Labels |
|--------|------|--------|
| `lb_requests_total` | Counter | listener, backend, status |
| `lb_request_duration_seconds` | Histogram | listener, backend |
| `lb_active_connections` | Gauge | listener, backend |
| `lb_error_rate` | Gauge | listener, backend |
| `lb_requests_per_second` | Gauge | listener |

## Kubernetes

```bash
kubectl apply -f infra/k8s/manifests.yaml
```

Includes Deployment (2 replicas), LoadBalancer Service, ConfigMap, and HPA (2–10 pods, CPU/memory targets).

## Distributed Config

Set in TOML:

```toml
[distributed]
backend = "etcd"   # or "consul" or "none"
etcd_endpoints = ["http://127.0.0.1:2379"]
```

Start etcd with Docker Compose:

```bash
docker compose --profile distributed up etcd
```

## Benchmarking

Spin up comparison environment (Rust LB + NGINX + HAProxy):

```bash
cd infra
docker compose -f docker-compose.bench.yml up --build -d
```

Run comparative benchmarks:

```bash
chmod +x bench/run-benchmarks.sh bench/run-wrk.sh
./bench/run-benchmarks.sh
```

Run k6 load test:

```bash
k6 run bench/k6-script.js -e TARGET=http://localhost:8080
```

### Sample Benchmark Results

Results are written to `bench/results/benchmark-*.md`. Example output:

| Proxy | Requests/sec | Avg Latency | p50 | p99 | Transfer/sec |
|-------|-------------|-------------|-----|-----|--------------|
| Rust LB | *run benchmarks* | — | — | — | — |
| NGINX | *run benchmarks* | — | — | — | — |
| HAProxy | *run benchmarks* | — | — | — | — |

> Run `./bench/run-benchmarks.sh` on your hardware to populate real numbers.

## TLS Setup

Generate self-signed certs for local HTTPS testing:

```bash
mkdir -p config/certs
openssl req -x509 -newkey rsa:4096 -keyout config/certs/server-key.pem \
  -out config/certs/server.pem -days 365 -nodes \
  -subj "/CN=localhost"
```

## Graceful Shutdown

On `SIGTERM` / `SIGINT` (or Ctrl+C on Windows), the load balancer:
1. Enters drain mode (`shutdown_drain_secs` from config, default 30s)
2. Stops accepting new connections
3. Waits for in-flight requests to complete
4. Exits cleanly

## Tech Stack

| Component | Technology |
|-----------|-----------|
| Core | Rust, Tokio, Hyper, tokio-rustls |
| Config | Serde, TOML |
| Metrics | prometheus crate |
| Logging | tracing, tracing-subscriber (JSON) |
| Admin API | Axum |
| Dashboard | React, Next.js 14, Recharts |
| Infra | Docker, Kubernetes, etcd, Consul |
| Benchmarks | wrk, k6 |

## License

MIT
