"use client";

import { BackendSnapshot } from "@/lib/api";
import { toggleBackend } from "@/lib/api";
import { useState } from "react";

interface BackendsTableProps {
  listener: string;
  backends: BackendSnapshot[];
  onToggle: () => void;
}

export function BackendsTable({ listener, backends, onToggle }: BackendsTableProps) {
  const [loading, setLoading] = useState<string | null>(null);

  async function handleToggle(backendId: string, enabled: boolean) {
    setLoading(backendId);
    try {
      await toggleBackend(listener, backendId, enabled);
      onToggle();
    } catch (e) {
      console.error(e);
    } finally {
      setLoading(null);
    }
  }

  return (
    <table className="backends-table">
      <thead>
        <tr>
          <th>Backend</th>
          <th>Address</th>
          <th>Health</th>
          <th>Circuit</th>
          <th>Connections</th>
          <th>Requests</th>
          <th>Errors</th>
          <th>Latency</th>
          <th>Actions</th>
        </tr>
      </thead>
      <tbody>
        {backends.map((b) => (
          <tr key={b.id}>
            <td>
              <strong>{b.id}</strong>
              {!b.enabled && (
                <span className="badge" style={{ marginLeft: 8 }}>
                  disabled
                </span>
              )}
            </td>
            <td>{b.address}</td>
            <td className={b.healthy ? "health-healthy" : "health-unhealthy"}>
              {b.healthy ? "Healthy" : "Unhealthy"}
            </td>
            <td className={`circuit-${b.circuit_state}`}>{b.circuit_state}</td>
            <td>{b.active_connections}</td>
            <td>{b.total_requests.toLocaleString()}</td>
            <td>{b.error_count.toLocaleString()}</td>
            <td>{b.avg_latency_ms.toFixed(2)} ms</td>
            <td>
              {b.enabled ? (
                <button
                  className="btn btn-danger"
                  disabled={loading === b.id}
                  onClick={() => handleToggle(b.id, false)}
                >
                  Disable
                </button>
              ) : (
                <button
                  className="btn btn-success"
                  disabled={loading === b.id}
                  onClick={() => handleToggle(b.id, true)}
                >
                  Enable
                </button>
              )}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
