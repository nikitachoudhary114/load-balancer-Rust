#!/usr/bin/env bash
# Run comparative benchmarks against Load Balancer, NGINX, and HAProxy
# Usage: ./run-benchmarks.sh

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
RESULTS_DIR="${SCRIPT_DIR}/results"
DURATION="${DURATION:-30s}"
THREADS="${THREADS:-4}"
CONNECTIONS="${CONNECTIONS:-100}"
TIMESTAMP=$(date +%Y%m%d-%H%M%S)
MARKDOWN="${RESULTS_DIR}/benchmark-${TIMESTAMP}.md"

mkdir -p "$RESULTS_DIR"

LB_URL="${LB_URL:-http://localhost:8080}"
NGINX_URL="${NGINX_URL:-http://localhost:8888}"
HAPROXY_URL="${HAPROXY_URL:-http://localhost:8889}"

run_wrk() {
    local name="$1"
    local url="$2"
    local outfile="${RESULTS_DIR}/${name}-${TIMESTAMP}.txt"

    echo "Benchmarking $name at $url ..."
    if wrk -t"$THREADS" -c"$CONNECTIONS" -d"$DURATION" --latency "$url" > "$outfile" 2>&1; then
        echo "$outfile"
    else
        echo "SKIP"
    fi
}

parse_wrk() {
    local file="$1"
    if [[ ! -f "$file" || "$file" == "SKIP" ]]; then
        echo "N/A|N/A|N/A|N/A|N/A"
        return
    fi
    local rps=$(grep "Requests/sec" "$file" | awk '{print $2}')
    local avg=$(grep "Latency" "$file" | head -1 | awk '{print $2}')
    local p50=$(grep "50%" "$file" | awk '{print $2}')
    local p99=$(grep "99%" "$file" | awk '{print $2}')
    local transfer=$(grep "Transfer/sec" "$file" | awk '{print $2}')
    echo "${rps}|${avg}|${p50}|${p99}|${transfer}"
}

echo "Starting comparative benchmarks..."
echo "Duration: $DURATION, Threads: $THREADS, Connections: $CONNECTIONS"

LB_RESULT=$(run_wrk "load-balancer" "$LB_URL")
NGINX_RESULT=$(run_wrk "nginx" "$NGINX_URL")
HAPROXY_RESULT=$(run_wrk "haproxy" "$HAPROXY_URL")

IFS='|' read -r LB_RPS LB_AVG LB_P50 LB_P99 LB_XFER <<< "$(parse_wrk "$LB_RESULT")"
IFS='|' read -r NGINX_RPS NGINX_AVG NGINX_P50 NGINX_P99 NGINX_XFER <<< "$(parse_wrk "$NGINX_RESULT")"
IFS='|' read -r HA_RPS HA_AVG HA_P50 HA_P99 HA_XFER <<< "$(parse_wrk "$HAPROXY_RESULT")"

cat > "$MARKDOWN" << EOF
# Load Balancer Benchmark Results

**Date:** $(date -u +"%Y-%m-%d %H:%M:%S UTC")
**Duration:** $DURATION | **Threads:** $THREADS | **Connections:** $CONNECTIONS

## wrk Results

| Proxy | Requests/sec | Avg Latency | p50 | p99 | Transfer/sec |
|-------|-------------|-------------|-----|-----|--------------|
| Rust LB ($LB_URL) | $LB_RPS | $LB_AVG | $LB_P50 | $LB_P99 | $LB_XFER |
| NGINX ($NGINX_URL) | $NGINX_RPS | $NGINX_AVG | $NGINX_P50 | $NGINX_P99 | $NGINX_XFER |
| HAProxy ($HAPROXY_URL) | $HA_RPS | $HA_AVG | $HA_P50 | $HA_P99 | $HA_XFER |

## k6 Results

Run separately:

\`\`\`bash
k6 run bench/k6-script.js -e TARGET=$LB_URL
\`\`\`

## Notes

- Ensure all three proxies are running with identical backend pools before comparing.
- Use \`infra/docker-compose.bench.yml\` to spin up NGINX and HAProxy alongside the Rust LB.
- Results vary by hardware, OS, and backend response time.
EOF

echo ""
echo "Benchmark complete. Results written to: $MARKDOWN"
cat "$MARKDOWN"
