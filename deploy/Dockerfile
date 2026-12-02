# Multi-stage build for Panel-Probe (panel-server + monitor-probe/monitor + React UI)
FROM node:22-bookworm-slim AS web-builder
WORKDIR /build/web
RUN npm install -g pnpm
COPY web/package.json web/pnpm-lock.yaml* ./
RUN pnpm install --frozen-lockfile || pnpm install
COPY web/ ./
RUN pnpm build

FROM rust:1.90-bookworm AS rust-builder
ARG BUILD_MONITOR_HUB=1
WORKDIR /build
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates ./crates
COPY deploy/install-agent.sh ./deploy/install-agent.sh
COPY vendor/monitor-agent ./vendor/monitor-agent
RUN cargo build --release -p panel-server -p node-agent

# Optional upstream monitor-probe/monitor build for status page & probe telemetry
COPY vendor/monitor-server ./vendor/monitor-server
RUN mkdir -p /opt/optional-bin && \
    if [ "$BUILD_MONITOR_HUB" = "1" ]; then \
      cd vendor/monitor-server && cargo build --release && \
      cp target/release/monitor-hub /opt/optional-bin/monitor-hub; \
    fi

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/*
WORKDIR /app

COPY --from=rust-builder /build/target/release/panel-server /usr/local/bin/panel-server
COPY --from=rust-builder /build/target/release/node-agent /tmp/node-agent-bin
RUN ARCH=$(uname -m) && mkdir -p /app/agent && mv /tmp/node-agent-bin "/app/agent/node-agent-linux-${ARCH}" && chmod 755 "/app/agent/node-agent-linux-${ARCH}"
COPY --from=rust-builder /opt/optional-bin/ /usr/local/bin/
COPY --from=web-builder /build/web/dist /app/web/dist
COPY deploy/entrypoint.sh /app/entrypoint.sh
RUN chmod +x /app/entrypoint.sh

VOLUME ["/data"]
EXPOSE 8080 8081
ENTRYPOINT ["/app/entrypoint.sh"]
