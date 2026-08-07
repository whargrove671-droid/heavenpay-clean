# =============================================================================
# HavenPay — Multi-stage Dockerfile
# =============================================================================
# Stage 1: Build the Rust binary
# Stage 2: Minimal runtime image (non-root, read-only compatible)
# =============================================================================

# ---------- Build stage ----------
FROM rust:1.80-bookworm AS builder

WORKDIR /build

# Cache dependency compilation by copying manifests first
COPY backend/Cargo.toml backend/Cargo.toml
COPY backend/api/Cargo.toml backend/api/Cargo.toml
COPY backend/common/Cargo.toml backend/common/Cargo.toml

# Create stub source files so cargo can resolve the workspace
RUN mkdir -p backend/api/src && echo "fn main() {}" > backend/api/src/main.rs
RUN mkdir -p backend/common/src && echo "" > backend/common/src/lib.rs

WORKDIR /build/backend
RUN cargo build --release 2>/dev/null || true

# Copy actual source code
WORKDIR /build
COPY backend/ backend/

# Copy migrations
COPY backend/migrations/ backend/migrations/

# Build the real binary
WORKDIR /build/backend
RUN cargo build --release --bin havenpay-api

# ---------- Runtime stage ----------
FROM debian:bookworm-slim AS runtime

# Install runtime dependencies (TLS, DNS, PostgreSQL client libs)
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    libssl3 \
    && rm -rf /var/lib/apt/lists/*

# Create non-root user
RUN groupadd -r havenpay && useradd -r -g havenpay -s /usr/sbin/nologin havenpay

# Copy binary from builder
COPY --from=builder /build/backend/target/release/havenpay-api /usr/local/bin/havenpay-api

# Copy migrations for runtime execution
COPY --from=builder /build/backend/migrations /app/migrations

WORKDIR /app
USER havenpay

EXPOSE 3000

HEALTHCHECK --interval=15s --timeout=5s --start-period=10s --retries=3 \
    CMD ["havenpay-api", "--health-check"] || exit 1

ENTRYPOINT ["havenpay-api"]
