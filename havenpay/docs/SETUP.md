# Local Development Setup Guide

This step-by-step guide walks you through setting up and running the HavenPay backend API, database services, React frontend client, and platform verification suite.

---

## Prerequisites

Ensure you have the following installed on your machine:
- **[Rust](https://rustup.rs/)**: Stable release (`1.75+` or `1.94+`)
- **[Node.js](https://nodejs.org/)**: `v18+` or `v20+` and `npm`
- **[Docker & Docker Compose](https://docs.docker.com/get-docker/)**: For running local database, cache, and monitoring services
- **[Git](https://git-scm.com/)**: Version control

---

## Step-by-Step Initial Setup

### Step 1: Clone the Repository & Navigate to Workspace

```bash
git clone https://github.com/havenpay/havenpay.git
cd havenpay/havenpay
```

---

### Step 2: Configure Environment Variables

Copy the example environment file into `.env`:

```bash
cp .env.example .env
```

> **Note**: The default values in `.env.example` are pre-configured for local Docker development:
> - Server: `http://localhost:3000`
> - PostgreSQL: `postgres://havenpay:havenpay_dev@localhost:5432/havenpay`
> - Redis: `redis://localhost:6379`
> - WebAuthn Relying Party ID: `localhost`
> - Ecash Mint Fee: `1%`
> - Lightning Provider: `alby_hub` (Recommended Tier 1 Gateway for Zero-Capital Node Management; use `mock` for local dev/testing)

---

### Step 3: Start Local Infrastructure (PostgreSQL, Redis, Prometheus, Grafana)

Launch the containerized infrastructure stack using Docker Compose:

```bash
docker compose -f infrastructure/docker/docker-compose.yml up -d
```

Verify that all containers are healthy:
```bash
docker compose -f infrastructure/docker/docker-compose.yml ps
```

**Services Running:**
- **PostgreSQL 15**: `localhost:5432`
- **Redis 7**: `localhost:6379`
- **Prometheus**: `http://localhost:9090`
- **Grafana**: `http://localhost:3001` (login: `admin` / `admin`)

---

### Step 4: Run Database Migrations & Initialise Ledger Seed Accounts

Initialise the database schema (users, passkeys, sessions, audit logs, double-entry ledger, payments, treasury policies, and ecash tables):

```bash
# Option A: Execute automated shell script
./scripts/init-db.sh

# Option B: Run manually via cargo sqlx
cd backend
cargo install sqlx-cli --no-default-features --features postgres
sqlx migrate run --source migrations
```

---

### Step 5: Build and Start the Rust API Server

From the `havenpay/havenpay/backend` directory:

```bash
cd backend
cargo run -p havenpay-api
```

The Axum backend API server will start on `http://localhost:3000`.

---

### Step 6: Verify API Endpoints & Interactive OpenAPI Docs

Open a new terminal window to test server health and view auto-generated Swagger UI documentation:

```bash
# 1. Health & System Status Check
curl http://localhost:3000/health
curl http://localhost:3000/ready
curl http://localhost:3000/version

# 2. Interactive Swagger UI / OpenAPI Documentation
# Open in your browser: http://localhost:3000/api-docs
```

---

### Step 7: Launch the React Web Client

Open a new terminal, navigate to the web client directory, install dependencies, and start the development server:

```bash
cd havenpay/frontend/web
npm install
npm run dev
```

Access the React Web Application in your browser at `http://localhost:5173`.

---

## Running Verification & Quality Checks

### Run Unit, Integration & Verification Test Suites

```bash
cd backend

# 1. Run all unit and integration tests
cargo test --workspace

# 2. Run Financial & Event Stream Platform Verification Suites
cargo test --test event_replay_verification
cargo test --test ledger_consistency_verification
cargo test --test projection_rebuild_verification
cargo test --test outbox_recovery_verification
```

### Code Formatting & Security Lints

```bash
cd backend
cargo fmt --all -- --check    # Check code formatting
cargo clippy -- -D warnings   # Run linter
cargo deny check              # Verify open source dependencies & security advisories
```

---

## Stopping Local Services

To gracefully stop all running Docker containers:

```bash
docker compose -f infrastructure/docker/docker-compose.yml down
# Note: Add -v to reset database state: docker compose down -v
```

---

## Troubleshooting Guide

| Issue | Cause | Solution |
| :--- | :--- | :--- |
| **Port `5432` already in use** | Local PostgreSQL instance running | Stop local Postgres or update port in `.env` and `docker-compose.yml` |
| **Database Connection Refused** | Container not ready yet | Run `docker logs havenpay-postgres` to verify initialization |
| **WebAuthn Passkey Error** | Non-secure origin | Ensure testing on `http://localhost:3000` or `http://localhost:5173` |
| **SQLx Cache Mismatch in CI** | Changed SQL queries | Run `cargo sqlx prepare --workspace` in `backend` and commit `.sqlx/` |

