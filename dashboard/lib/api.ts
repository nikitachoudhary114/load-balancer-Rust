export interface BackendSnapshot {
  id: string;
  address: string;
  weight: number;
  enabled: boolean;
  healthy: boolean;
  active_connections: number;
  total_requests: number;
  error_count: number;
  avg_latency_ms: number;
  circuit_state: string;
  passive_failures: number;
}

export interface ListenerStatus {
  name: string;
  backends: BackendSnapshot[];
}

export interface StatusResponse {
  listeners: ListenerStatus[];
  uptime_secs: number;
}

export interface BackendMetrics {
  id: string;
  avg_latency_ms: number;
  error_rate: number;
  circuit_state: string;
}

export interface ListenerMetrics {
  name: string;
  requests_per_second: number;
  error_rate: number;
  backends: BackendMetrics[];
}

export interface MetricsSummary {
  listeners: ListenerMetrics[];
}

const API_URL = process.env.NEXT_PUBLIC_ADMIN_API_URL || "http://localhost:8081";

export async function fetchStatus(): Promise<StatusResponse> {
  const res = await fetch(`${API_URL}/api/status`, { cache: "no-store" });
  if (!res.ok) throw new Error(`Status API error: ${res.status}`);
  return res.json();
}

export async function fetchMetrics(): Promise<MetricsSummary> {
  const res = await fetch(`${API_URL}/api/metrics/summary`, { cache: "no-store" });
  if (!res.ok) throw new Error(`Metrics API error: ${res.status}`);
  return res.json();
}

export async function toggleBackend(
  listener: string,
  backendId: string,
  enabled: boolean
): Promise<void> {
  const res = await fetch(
    `${API_URL}/api/listeners/${listener}/backends/${backendId}`,
    {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ enabled }),
    }
  );
  if (!res.ok) throw new Error(`Toggle failed: ${res.status}`);
}
