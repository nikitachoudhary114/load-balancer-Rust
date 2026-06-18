"use client";

import {
  LineChart,
  Line,
  XAxis,
  YAxis,
  CartesianGrid,
  Tooltip,
  ResponsiveContainer,
  Legend,
} from "recharts";

interface DataPoint {
  time: string;
  [key: string]: string | number;
}

interface MetricsChartProps {
  title: string;
  data: DataPoint[];
  lines: { key: string; color: string; name: string }[];
  yLabel?: string;
}

export function MetricsChart({ title, data, lines, yLabel }: MetricsChartProps) {
  return (
    <div className="card chart-card">
      <h3>{title}</h3>
      <ResponsiveContainer width="100%" height={280}>
        <LineChart data={data}>
          <CartesianGrid strokeDasharray="3 3" stroke="#2d3a4f" />
          <XAxis dataKey="time" stroke="#8b9cb3" fontSize={12} />
          <YAxis stroke="#8b9cb3" fontSize={12} label={yLabel ? { value: yLabel, angle: -90, position: "insideLeft", fill: "#8b9cb3" } : undefined} />
          <Tooltip
            contentStyle={{
              background: "#1a2332",
              border: "1px solid #2d3a4f",
              borderRadius: 8,
            }}
          />
          <Legend />
          {lines.map((line) => (
            <Line
              key={line.key}
              type="monotone"
              dataKey={line.key}
              stroke={line.color}
              name={line.name}
              dot={false}
              strokeWidth={2}
            />
          ))}
        </LineChart>
      </ResponsiveContainer>
    </div>
  );
}
