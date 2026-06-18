# Build stage
FROM rust:1.83-bookworm AS builder

WORKDIR /app
COPY Cargo.toml Cargo.lock* ./
COPY src ./src

RUN cargo build --release

# Runtime stage
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /app/target/release/load-balancer /usr/local/bin/load-balancer
COPY config /app/config

EXPOSE 8080 8081 8443 9000 9090

ENTRYPOINT ["load-balancer"]
CMD ["/app/config/docker.toml"]
