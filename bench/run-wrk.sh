#!/usr/bin/env bash
# Benchmark the load balancer with wrk
# Usage: ./run-wrk.sh [target_url] [duration] [threads] [connections]

set -euo pipefail

TARGET="${1:-http://localhost:8080}"
DURATION="${2:-30s}"
THREADS="${3:-4}"
CONNECTIONS="${4:-100}"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
RESULTS_FILE="${SCRIPT_DIR}/results/wrk-$(date +%Y%m%d-%H%M%S).txt"

mkdir -p "${SCRIPT_DIR}/results"

echo "=== wrk benchmark ===" | tee "$RESULTS_FILE"
echo "Target:      $TARGET" | tee -a "$RESULTS_FILE"
echo "Duration:    $DURATION" | tee -a "$RESULTS_FILE"
echo "Threads:     $THREADS" | tee -a "$RESULTS_FILE"
echo "Connections: $CONNECTIONS" | tee -a "$RESULTS_FILE"
echo "" | tee -a "$RESULTS_FILE"

if ! command -v wrk &> /dev/null; then
    echo "ERROR: wrk is not installed. Install from https://github.com/wg/wrk" | tee -a "$RESULTS_FILE"
    exit 1
fi

wrk -t"$THREADS" -c"$CONNECTIONS" -d"$DURATION" --latency "$TARGET" 2>&1 | tee -a "$RESULTS_FILE"

echo "" | tee -a "$RESULTS_FILE"
echo "Results saved to $RESULTS_FILE"
