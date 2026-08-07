# Local Development Setup

## Prerequisites

- [Rust](https://rustup.rs/) (stable, 1.75+)
- [Docker](https://docs.docker.com/get-docker/) and Docker Compose
- [Git](https://git-scm.com/)

## Quick Start

### 1. Clone the repository

```bash
git clone https://github.com/havenpay/havenpay.git
cd havenpay
```

### 2. Configure environment

```bash
cp .env.example .env
# Edit .env if you need to change defaults (ports, passwords, etc.)
```

### 3. Start infrastructure services

```bash
docker compose -f infrastructure/docker/docker-compose.yml up -d
```

This starts:
- **PostgreSQL 15** on port `5432`
- **Redis 7** on port `6379`
- **Prometheus** on port `9090`
- **Grafana** on port `3001` (admin/admin)

### 4. Run database migrations

```bash
# Option A: Use the init script
./scripts/init-db.sh

# Option B: Manual
cd backend
cargo install sqlx-cli --no-default-features --features postgres
sqlx migrate run --source migrations
```

### 5. Start the API server

```bash
cd backend
cargo run -p havenpay-api
```

The API is now available at `http://localhost:3000`.

### 6. Verify

```bash
curl http://localhost:3000/           # Service info
curl http://localhost:3000/health     # Health check (DB status)
curl http://localhost:3000/ready      # Readiness
curl http://localhost:3000/live       # Liveness
curl http://localhost:3000/version    # Build info
```

## Running Tests

```bash
cd backend
cargo test --all-targets
```

## Code Quality

```bash
cd backend
cargo fmt --all -- --check    # Formatting
cargo clippy -- -D warnings   # Linting
cargo audit                   # Security advisory check
cargo deny check              # Licence + advisory check
```

## Maintaining the SQLx Offline Query Cache

The CI pipeline compiles with `SQLX_OFFLINE=true`, which requires the `.sqlx/`
query cache to be up to date. After adding or changing any `sqlx::query!()` or
`sqlx::query_as!()` calls, regenerate the cache:

```bash
cd backend
# Requires a running database (see Step 3 above)
cargo install sqlx-cli --no-default-features --features postgres  # one-time install
cargo sqlx prepare --workspace
```

Commit the resulting `.sqlx/*.json` files to version control.

## Stopping Services

```bash
docker compose -f infrastructure/docker/docker-compose.yml down
# Add -v to also remove data volumes
```

## Troubleshooting

| Problem | Solution |
|---------|----------|
| Port 5432 in use | Change `HAVENPAY__DATABASE__URL` port in `.env` and `docker-compose.yml` |
| Database connection refused | Ensure Docker containers are running: `docker compose ps` |
| Migration errors | Check PostgreSQL logs: `docker logs havenpay-postgres` |
| Build fails on Windows | Ensure OpenSSL is available or use `cargo build` inside WSL/Docker |
