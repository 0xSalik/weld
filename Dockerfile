# Weld server image: UI builder + Rust builder -> slim runtime with git.
FROM node:22-bookworm-slim AS ui-builder
RUN npm install -g bun
WORKDIR /src/ui
COPY ui/package.json ui/bun.lock ./
RUN bun install
COPY ui/ ./
RUN bun run build

FROM rust:1-bookworm AS builder
WORKDIR /src
COPY . .
COPY --from=ui-builder /src/ui/build ./ui/build
RUN cargo build --release -p weld -p weld-agent

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /src/target/release/weld /usr/local/bin/weld
COPY --from=builder /src/target/release/weld-agent /usr/local/bin/weld-agent
RUN useradd -m weld && mkdir -p /var/lib/weld && chown weld:weld /var/lib/weld
USER weld
ENV WELD_DATA_DIR=/var/lib/weld WELD_BIND=0.0.0.0 WELD_HTTP_PORT=6610 WELD_SSH_PORT=6611
VOLUME ["/var/lib/weld"]
EXPOSE 6610 6611
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fs http://127.0.0.1:6610/healthz || exit 1
ENTRYPOINT ["weld"]
