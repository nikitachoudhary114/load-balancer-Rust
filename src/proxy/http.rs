use crate::backend::SharedPool;
use crate::config::{Config, ListenerConfig, Protocol};
use crate::health;
use crate::metrics;
use crate::rate_limit::RateLimiter;
use crate::sticky::{append_sticky_cookie, extract_sticky_backend};
use crate::tls;
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tokio::net::TcpListener;
use uuid::Uuid;

pub struct HttpListenerContext {
    pub pool: SharedPool,
    pub listener_name: String,
    pub sticky_sessions: bool,
    pub sticky_cookie_name: String,
    pub rate_limiter: Arc<RateLimiter>,
    pub retry_max: u32,
    pub retry_backoff_ms: u64,
    pub http_client: reqwest::Client,
    pub request_counter: Arc<AtomicU64>,
    pub last_rps_check: Arc<parking_lot::Mutex<Instant>>,
}

impl HttpListenerContext {
    pub fn from_config(pool: SharedPool, listener: &ListenerConfig) -> Self {
        Self {
            pool,
            listener_name: listener.name.clone(),
            sticky_sessions: listener.sticky_sessions,
            sticky_cookie_name: listener.sticky_cookie_name.clone(),
            rate_limiter: Arc::new(RateLimiter::new(listener.rate_limit_per_ip)),
            retry_max: listener.retry.max_attempts,
            retry_backoff_ms: listener.retry.backoff_ms,
            http_client: reqwest::Client::builder()
                .pool_max_idle_per_host(32)
                .pool_idle_timeout(std::time::Duration::from_secs(90))
                .build()
                .expect("http client"),
            request_counter: Arc::new(AtomicU64::new(0)),
            last_rps_check: Arc::new(parking_lot::Mutex::new(Instant::now())),
        }
    }
}

pub async fn serve_http(ctx: Arc<HttpListenerContext>, bind: &str) -> anyhow::Result<()> {
    let listener = TcpListener::bind(bind).await?;
    tracing::info!(bind = %bind, listener = %ctx.listener_name, "HTTP listener started");

    loop {
        let (stream, remote) = listener.accept().await?;
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let io = TokioIo::new(stream);
            let service = service_fn(move |req| {
                let ctx = ctx.clone();
                async move { handle_http_request(ctx, req, remote).await }
            });

            if let Err(e) = http1::Builder::new()
                .preserve_header_case(true)
                .title_case_headers(true)
                .serve_connection(io, service)
                .with_upgrades()
                .await
            {
                tracing::debug!(error = %e, "connection closed");
            }
        });
    }
}

pub async fn serve_https(
    ctx: Arc<HttpListenerContext>,
    bind: &str,
    tls_config: &crate::config::TlsConfig,
) -> anyhow::Result<()> {
    let tls = tls::load_tls_config(tls_config)?;
    let acceptor = tokio_rustls::TlsAcceptor::from(tls);
    let listener = TcpListener::bind(bind).await?;
    tracing::info!(bind = %bind, listener = %ctx.listener_name, "HTTPS listener started");

    loop {
        let (stream, remote) = listener.accept().await?;
        let acceptor = acceptor.clone();
        let ctx = ctx.clone();

        tokio::spawn(async move {
            let tls_stream = match acceptor.accept(stream).await {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!(error = %e, "TLS handshake failed");
                    return;
                }
            };

            let io = TokioIo::new(tls_stream);
            let service = service_fn(move |req| {
                let ctx = ctx.clone();
                async move { handle_http_request(ctx, req, remote).await }
            });

            if let Err(e) = http1::Builder::new()
                .preserve_header_case(true)
                .title_case_headers(true)
                .serve_connection(io, service)
                .with_upgrades()
                .await
            {
                tracing::debug!(error = %e, "connection closed");
            }
        });
    }
}

async fn handle_http_request(
    ctx: Arc<HttpListenerContext>,
    req: Request<Incoming>,
    remote: SocketAddr,
) -> Result<Response<Full<Bytes>>, hyper::Error> {
    let request_id = Uuid::new_v4().to_string();
    let method = req.method().to_string();
    let path = req.uri().path().to_string();
    let _span = crate::logging::request_span(&request_id, &ctx.listener_name, &method, &path)
        .entered();

    update_rps(&ctx);

    if ctx.rate_limiter.is_enabled() && !ctx.rate_limiter.check(remote.ip()) {
        tracing::warn!(request_id = %request_id, client = %remote.ip(), "rate limited");
        return Ok(error_response(StatusCode::TOO_MANY_REQUESTS, "rate limit exceeded"));
    }

    let client_ip = remote.ip().to_string();
    let cookie_header = req
        .headers()
        .get(http::header::COOKIE)
        .and_then(|v| v.to_str().ok());
    let sticky_id = if ctx.sticky_sessions {
        extract_sticky_backend(cookie_header, &ctx.sticky_cookie_name)
    } else {
        None
    };

    let is_upgrade = req
        .headers()
        .get(http::header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .map(|u| u.eq_ignore_ascii_case("websocket"))
        .unwrap_or(false);

    let is_sse = req
        .headers()
        .get(http::header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .map(|a| a.contains("text/event-stream"))
        .unwrap_or(false);

    let is_long_poll = path.contains("longpoll") || path.contains("long-poll");

    proxy_with_retry(ctx, req, &client_ip, sticky_id.as_deref(), is_upgrade || is_sse || is_long_poll)
        .await
}

struct BufferedRequest {
    method: http::Method,
    uri: http::Uri,
    headers: http::HeaderMap,
    body: Bytes,
}

async fn buffer_request(req: Request<Incoming>) -> Result<BufferedRequest, String> {
    let (parts, body) = req.into_parts();
    let body_bytes = body.collect().await.map_err(|e| e.to_string())?.to_bytes();
    Ok(BufferedRequest {
        method: parts.method,
        uri: parts.uri,
        headers: parts.headers,
        body: body_bytes,
    })
}

async fn proxy_with_retry(
    ctx: Arc<HttpListenerContext>,
    req: Request<Incoming>,
    client_ip: &str,
    sticky_id: Option<&str>,
    streaming: bool,
) -> Result<Response<Full<Bytes>>, hyper::Error> {
    let buffered = match buffer_request(req).await {
        Ok(b) => b,
        Err(e) => {
            tracing::error!(error = %e, "failed to buffer request");
            return Ok(error_response(StatusCode::BAD_REQUEST, "invalid request body"));
        }
    };

    let max_attempts = ctx.retry_max.max(1);
    let mut last_error = None;

    for attempt in 0..max_attempts {
        if attempt > 0 && !streaming {
            tokio::time::sleep(std::time::Duration::from_millis(ctx.retry_backoff_ms)).await;
        } else if attempt > 0 {
            break;
        }

        let backend = match ctx.pool.select(Some(client_ip), sticky_id) {
            Some(b) => b,
            None => {
                return Ok(error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "no healthy backends available",
                ));
            }
        };

        let start = Instant::now();
        backend.record_request_start();

        match forward_buffered(&ctx.http_client, &backend.address, &buffered).await {
            Ok(mut resp) => {
                let latency = start.elapsed();
                let success = resp.status().is_success() || resp.status().is_redirection();
                backend.record_request_end(success, latency);
                metrics::record_request(&ctx.listener_name, &backend.id, success, latency);
                health::update_metrics_for_pool(&ctx.pool);

                if ctx.sticky_sessions {
                    append_sticky_cookie(resp.headers_mut(), &backend, &ctx.sticky_cookie_name);
                }

                resp.headers_mut().insert(
                    "x-request-id",
                    http::HeaderValue::from_str(&Uuid::new_v4().to_string()).unwrap(),
                );
                resp.headers_mut().insert(
                    "x-backend-id",
                    http::HeaderValue::from_str(&backend.id).unwrap(),
                );

                return Ok(resp);
            }
            Err(e) => {
                backend.record_request_end(false, start.elapsed());
                metrics::record_request(
                    &ctx.listener_name,
                    &backend.id,
                    false,
                    start.elapsed(),
                );
                last_error = Some(e);
                if streaming {
                    break;
                }
                tracing::warn!(
                    backend = %backend.id,
                    attempt = attempt + 1,
                    "proxy attempt failed, retrying"
                );
            }
        }
    }

    tracing::error!(error = ?last_error, "all proxy attempts failed");
    Ok(error_response(
        StatusCode::BAD_GATEWAY,
        "upstream request failed",
    ))
}

async fn forward_buffered(
    client: &reqwest::Client,
    backend_addr: &str,
    req: &BufferedRequest,
) -> Result<Response<Full<Bytes>>, String> {
    let uri = format!(
        "http://{}{}",
        backend_addr,
        req.uri
            .path_and_query()
            .map(|pq| pq.as_str())
            .unwrap_or("/")
    );

    let client = client;
    let mut builder = client.request(
        req.method.as_str().parse().map_err(|e: http::method::InvalidMethod| e.to_string())?,
        &uri,
    );

    for (name, value) in req.headers.iter() {
        if name == http::header::HOST || name == http::header::CONNECTION {
            continue;
        }
        builder = builder.header(name, value);
    }
    builder = builder.header(http::header::HOST, backend_addr);

    let resp = builder
        .body(req.body.clone())
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let mut response = Response::builder().status(status);
    let headers = response.headers_mut().unwrap();

    for (name, value) in resp.headers() {
        if name == http::header::TRANSFER_ENCODING || name == http::header::CONNECTION {
            continue;
        }
        headers.insert(name, value.clone());
    }

    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    response
        .body(Full::new(bytes))
        .map_err(|e| e.to_string())
}

fn error_response(status: StatusCode, message: &str) -> Response<Full<Bytes>> {
    let body = serde_json::json!({ "error": message });
    Response::builder()
        .status(status)
        .header(http::header::CONTENT_TYPE, "application/json")
        .body(Full::new(Bytes::from(body.to_string())))
        .unwrap()
}

fn update_rps(ctx: &HttpListenerContext) {
    let count = ctx.request_counter.fetch_add(1, Ordering::Relaxed) + 1;
    let mut last = ctx.last_rps_check.lock();
    let elapsed = last.elapsed().as_secs_f64();
    if elapsed >= 1.0 {
        let rps = count as f64 / elapsed;
        metrics::requests_per_second()
            .with_label_values(&[&ctx.listener_name])
            .set(rps);
        ctx.request_counter.store(0, Ordering::Relaxed);
        *last = Instant::now();
    }
}

pub fn spawn_listeners(config: &Config, pools: Vec<SharedPool>) -> Vec<tokio::task::JoinHandle<()>> {
    let mut handles = Vec::new();

    for (listener, pool) in config.listeners.iter().zip(pools.iter()) {
        let ctx = Arc::new(HttpListenerContext::from_config(pool.clone(), listener));

        match listener.protocol {
            Protocol::Http => {
                let bind = listener.bind.clone();
                let ctx = ctx.clone();
                handles.push(tokio::spawn(async move {
                    if let Err(e) = serve_http(ctx, &bind).await {
                        tracing::error!(error = %e, "HTTP listener error");
                    }
                }));
            }
            Protocol::Https => {
                let bind = listener.bind.clone();
                let tls = listener.tls.clone().expect("tls config validated");
                let ctx = ctx.clone();
                handles.push(tokio::spawn(async move {
                    if let Err(e) = serve_https(ctx, &bind, &tls).await {
                        tracing::error!(error = %e, "HTTPS listener error");
                    }
                }));
            }
            Protocol::Tcp => {}
        }
    }

    handles
}
