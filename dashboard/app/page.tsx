"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import {
  fetchStatus,
  fetchMetrics,
  StatusResponse,
  MetricsSummary,
} from "@/lib/api";
import { BackendsTable } from "@/components/BackendsTable";
import { MetricsChart } from "@/components/MetricsChart";

const POLL_INTERVAL_MS = 3000;
const MAX_HISTORY = 30;

const COLORS = ["#3b82f6", "#22c55e", "#f59e0b", "#ef4444", "#a855f7", "#06b6d4"];

interface HistoryPoint {
  time: string;
  [key: string]: string | number;
}

export default function Dashboard() {
  const [status, setStatus] = useState<StatusResponse | null>(null);
  const [metrics, setMetrics] = useState<MetricsSummary | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [rpsHistory, setRpsHistory] = useState<HistoryPoint[]>([]);
  const [latencyHistory, setLatencyHistory] = useState<HistoryPoint[]>([]);
  const [errorHistory, setErrorHistory] = useState<HistoryPoint[]>([]);
  const tick = useRef(0);

  const refresh = useCallback(async () => {
    try {
      const [s, m] = await Promise.all([fetchStatus(), fetchMetrics()]);
      setStatus(s);
      setMetrics(m);
      setError(null);

      const now = new Date().toLocaleTimeString();
      tick.current += 1;

      const rpsPoint: HistoryPoint = { time: now };
      const latPoint: HistoryPoint = { time: now };
      const errPoint: HistoryPoint = { time: now };

      for (const l of m.listeners) {
        rpsPoint[l.name] = Number(l.requests_per_second.toFixed(2));
        errPoint[l.name] = Number((l.error_rate * 100).toFixed(2));
        const avgLat =
          l.backends.reduce((sum, b) => sum + b.avg_latency_ms, 0) /
          Math.max(l.backends.length, 1);
        latPoint[l.name] = Number(avgLat.toFixed(2));
      }

      setRpsHistory((prev) => [...prev, rpsPoint].slice(-MAX_HISTORY));
      setLatencyHistory((prev) => [...prev, latPoint].slice(-MAX_HISTORY));
      setErrorHistory((prev) => [...prev, errPoint].slice(-MAX_HISTORY));
    } catch (e) {
      setError(e instanceof Error ? e.message : "Failed to fetch data");
    }
  }, []);

  useEffect(() => {
    refresh();
    const id = setInterval(refresh, POLL_INTERVAL_MS);
    return () => clearInterval(id);
  }, [refresh]);

  const totalBackends =
    status?.listeners.reduce((n, l) => n + l.backends.length, 0) ?? 0;
  const healthyBackends =
    status?.listeners.reduce(
      (n, l) => n + l.backends.filter((b) => b.healthy && b.enabled).length,
      0
    ) ?? 0;
  const totalRps =
    metrics?.listeners.reduce((n, l) => n + l.requests_per_second, 0) ?? 0;
  const avgErrorRate =
    metrics && metrics.listeners.length > 0
      ? (metrics.listeners.reduce((n, l) => n + l.error_rate, 0) /
          metrics.listeners.length) *
        100
      : 0;

  const listenerNames = metrics?.listeners.map((l) => l.name) ?? [];

  return (
    <div className="dashboard">
      <header className="header">
        <div>
          <h1>Load Balancer Dashboard</h1>
          <p style={{ color: "var(--text-muted)", marginTop: 4 }}>
            Real-time monitoring via Admin REST API
          </p>
        </div>
        <div className="header-meta">
          <span>
            <span className={`status-dot ${error ? "error" : "ok"}`} />
            {error ? "Disconnected" : "Connected"}
          </span>
          {status && (
            <span>Uptime: {formatUptime(status.uptime_secs)}</span>
          )}
          <span>Polling every {POLL_INTERVAL_MS / 1000}s</span>
        </div>
      </header>

      {error && <div className="error-banner">{error}</div>}

      <div className="grid">
        <div className="card">
          <h2>Requests / sec</h2>
          <div className="metric-value">{totalRps.toFixed(1)}</div>
          <div className="metric-label">Across all listeners</div>
        </div>
        <div className="card">
          <h2>Error Rate</h2>
          <div className="metric-value">{avgErrorRate.toFixed(2)}%</div>
          <div className="metric-label">Average across listeners</div>
        </div>
        <div className="card">
          <h2>Healthy Backends</h2>
          <div className="metric-value">
            {healthyBackends}/{totalBackends}
          </div>
          <div className="metric-label">Enabled and passing health checks</div>
        </div>
      </div>

      {listenerNames.length > 0 && (
        <>
          <MetricsChart
            title="Requests per Second"
            data={rpsHistory}
            lines={listenerNames.map((name, i) => ({
              key: name,
              color: COLORS[i % COLORS.length],
              name,
            }))}
            yLabel="req/s"
          />
          <MetricsChart
            title="Error Rate (%)"
            data={errorHistory}
            lines={listenerNames.map((name, i) => ({
              key: name,
              color: COLORS[i % COLORS.length],
              name,
            }))}
            yLabel="%"
          />
          <MetricsChart
            title="Average Latency (ms)"
            data={latencyHistory}
            lines={listenerNames.map((name, i) => ({
              key: name,
              color: COLORS[i % COLORS.length],
              name,
            }))}
            yLabel="ms"
          />
        </>
      )}

      {status?.listeners.map((listener) => {
        const listenerMetrics = metrics?.listeners.find(
          (l) => l.name === listener.name
        );
        return (
          <section key={listener.name} className="listener-section">
            <h2>
              {listener.name}
              <span className="badge">
                {listener.backends.length} backends
              </span>
              {listenerMetrics && (
                <span className="badge">
                  {listenerMetrics.requests_per_second.toFixed(1)} req/s
                </span>
              )}
            </h2>
            <div className="card" style={{ padding: 0, overflow: "hidden" }}>
              <BackendsTable
                listener={listener.name}
                backends={listener.backends}
                onToggle={refresh}
              />
            </div>
          </section>
        );
      })}
    </div>
  );
}

function formatUptime(secs: number): string {
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = secs % 60;
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m ${s}s`;
  return `${s}s`;
}
