# Weld server image: Rust builder -> slim runtime with git.
FROM rust:1-bookworm AS builder
WORKDIR /src
COPY . .
RUN cargo build --release -p weld -p weld-agent

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /src/target/release/weld /usr/local/bin/weld
COPY --from=builder /src/target/release/weld-agent /usr/local/bin/weld-agent
RUN useradd -m weld
USER weld
ENV WELD_DATA_DIR=/var/lib/weld WELD_BIND=0.0.0.0 WELD_HTTP_PORT=6610
VOLUME ["/var/lib/weld"]
EXPOSE 6610
ENTRYPOINT ["weld"]
