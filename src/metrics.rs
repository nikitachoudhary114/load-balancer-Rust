use prometheus::{
    register_counter_vec, register_gauge_vec, register_histogram_vec, CounterVec, Encoder,
    GaugeVec, HistogramOpts, HistogramVec, Opts, TextEncoder,
};
use std::sync::OnceLock;

static REQUESTS_TOTAL: OnceLock<CounterVec> = OnceLock::new();
static REQUEST_DURATION: OnceLock<HistogramVec> = OnceLock::new();
static ACTIVE_CONNECTIONS: OnceLock<GaugeVec> = OnceLock::new();
static ERROR_RATE: OnceLock<GaugeVec> = OnceLock::new();
static REQUESTS_PER_SECOND: OnceLock<GaugeVec> = OnceLock::new();

fn requests_total() -> &'static CounterVec {
    REQUESTS_TOTAL.get_or_init(|| {
        register_counter_vec!(
            Opts::new("lb_requests_total", "Total proxied requests"),
            &["listener", "backend", "status"]
        )
        .expect("metric registration")
    })
}

fn request_duration() -> &'static HistogramVec {
    REQUEST_DURATION.get_or_init(|| {
        register_histogram_vec!(
            HistogramOpts::new("lb_request_duration_seconds", "Request latency in seconds")
                .buckets(vec![0.001, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0]),
            &["listener", "backend"]
        )
        .expect("metric registration")
    })
}

fn active_connections() -> &'static GaugeVec {
    ACTIVE_CONNECTIONS.get_or_init(|| {
        register_gauge_vec!(
            Opts::new("lb_active_connections", "Active connections per backend"),
            &["listener", "backend"]
        )
        .expect("metric registration")
    })
}

fn error_rate() -> &'static GaugeVec {
    ERROR_RATE.get_or_init(|| {
        register_gauge_vec!(
            Opts::new("lb_error_rate", "Error rate (errors / total requests)"),
            &["listener", "backend"]
        )
        .expect("metric registration")
    })
}

pub fn requests_per_second() -> &'static GaugeVec {
    REQUESTS_PER_SECOND.get_or_init(|| {
        register_gauge_vec!(
            Opts::new("lb_requests_per_second", "Requests per second (rolling)"),
            &["listener"]
        )
        .expect("metric registration")
    })
}

pub fn record_request(listener: &str, backend: &str, success: bool, duration: std::time::Duration) {
    let status = if success { "success" } else { "error" };
    requests_total()
        .with_label_values(&[listener, backend, status])
        .inc();
    request_duration()
        .with_label_values(&[listener, backend])
        .observe(duration.as_secs_f64());
}

pub fn set_active_connections(listener: &str, backend: &str, count: f64) {
    active_connections()
        .with_label_values(&[listener, backend])
        .set(count);
}

pub fn update_error_rates(listener: &str, backend: &str, errors: u64, total: u64) {
    let rate = if total > 0 {
        errors as f64 / total as f64
    } else {
        0.0
    };
    error_rate()
        .with_label_values(&[listener, backend])
        .set(rate);
}

pub fn gather_metrics() -> Vec<u8> {
    let encoder = TextEncoder::new();
    let metric_families = prometheus::gather();
    let mut buffer = Vec::new();
    encoder.encode(&metric_families, &mut buffer).ok();
    buffer
}
