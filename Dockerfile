# ==============================================================================
# Stage 1: Build embedded Web Console & Mobile Download SPA
# ==============================================================================
FROM node:22-alpine AS web-builder
RUN corepack enable && corepack prepare pnpm@10.34.5 --activate
WORKDIR /app/web
COPY web/package.json web/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY web/ ./
RUN pnpm run build

# ==============================================================================
# Stage 2: Build single static-linked Rust binary (embedding web/dist)
# ==============================================================================
FROM rust:1-slim-bookworm AS rust-builder
WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY crates/ ./crates/
COPY --from=web-builder /app/web/dist ./web/dist
RUN cargo build --release --locked -p stribe-server --bin stribe

# ==============================================================================
# Stage 3: Minimal production runtime (~25 MB)
# ==============================================================================
FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates tzdata && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home stribe \
    && mkdir -p /data/storage && chown -R stribe:stribe /data

COPY --from=rust-builder /app/target/release/stribe /usr/local/bin/stribe

USER stribe
WORKDIR /data
ENV STRIBE_BIND_ADDR=0.0.0.0:8080 \
    STRIBE_DATABASE_URL=sqlite:///data/stribe.db?mode=rwc \
    STRIBE_LOCAL_STORAGE_DIR=/data/storage \
    RUST_LOG=info,stribe_server=info,stribe_core=info

EXPOSE 8080
VOLUME ["/data"]

HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
  CMD ["/usr/local/bin/stribe", "healthcheck"]

ENTRYPOINT ["/usr/local/bin/stribe"]
CMD ["serve"]
