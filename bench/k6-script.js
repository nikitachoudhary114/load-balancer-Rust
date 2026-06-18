import http from "k6/http";
import { check, sleep } from "k6";
import { Rate, Trend } from "k6/metrics";

const errorRate = new Rate("errors");
const latency = new Trend("custom_latency");

export const options = {
  stages: [
    { duration: "30s", target: 50 },
    { duration: "1m", target: 100 },
    { duration: "30s", target: 0 },
  ],
  thresholds: {
    http_req_duration: ["p(95)<500"],
    errors: ["rate<0.05"],
  },
};

const TARGET = __ENV.TARGET || "http://localhost:8080";

export default function () {
  const res = http.get(TARGET);
  latency.add(res.timings.duration);
  const ok = check(res, {
    "status is 200": (r) => r.status === 200,
  });
  errorRate.add(!ok);
  sleep(0.1);
}

export function handleSummary(data) {
  const summary = {
    timestamp: new Date().toISOString(),
    target: TARGET,
    metrics: {
      requests: data.metrics.http_reqs?.values?.count ?? 0,
      rps: data.metrics.http_reqs?.values?.rate ?? 0,
      avg_latency_ms: data.metrics.http_req_duration?.values?.avg ?? 0,
      p95_latency_ms: data.metrics.http_req_duration?.values["p(95)"] ?? 0,
      p99_latency_ms: data.metrics.http_req_duration?.values["p(99)"] ?? 0,
      error_rate: data.metrics.errors?.values?.rate ?? 0,
    },
  };

  return {
    stdout: JSON.stringify(summary, null, 2),
    "bench/results/k6-summary.json": JSON.stringify(summary, null, 2),
  };
}
