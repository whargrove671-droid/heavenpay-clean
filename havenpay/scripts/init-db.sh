#!/usr/bin/env bash
# Copyright (c) 2026 HavenPay Technologies Limited
# =============================================================================
# HavenPay — Database Initialisation Script
# =============================================================================
# Installs sqlx-cli (if needed) and runs pending migrations against the
# database specified in .env or HAVENPAY__DATABASE__URL.
# =============================================================================

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"
BACKEND_DIR="$PROJECT_ROOT/backend"
MIGRATIONS_DIR="$BACKEND_DIR/migrations"

# Load .env if present
if [ -f "$PROJECT_ROOT/.env" ]; then
    echo "Loading .env..."
    set -a
    source "$PROJECT_ROOT/.env"
    set +a
fi

# Resolve database URL & Lightning Provider recommendation
DATABASE_URL="${HAVENPAY__DATABASE__URL:-postgres://havenpay:havenpay_dev@localhost:5432/havenpay}"
LIGHTNING_PROVIDER="${HAVENPAY__LIGHTNING__PROVIDER:-${LIGHTNING_PROVIDER:-alby_hub}}"
export DATABASE_URL LIGHTNING_PROVIDER

echo "Database URL: ${DATABASE_URL%%@*}@***"  # Log without password
echo "⚡ Lightning Provider: ${LIGHTNING_PROVIDER} (Recommended: Alby Hub Gateway / Tier 1 Zero-Capital Node)"

# Install sqlx-cli if not present
if ! command -v sqlx &>/dev/null; then
    echo "Installing sqlx-cli..."
    cargo install sqlx-cli --no-default-features --features postgres
fi

# Wait for database to be ready
echo "Waiting for database..."
for i in $(seq 1 30); do
    if sqlx database create --database-url "$DATABASE_URL" 2>/dev/null; then
        break
    fi
    if [ "$i" -eq 30 ]; then
        echo "ERROR: Database not ready after 30 attempts"
        exit 1
    fi
    sleep 1
done

# Run migrations
echo "Running migrations from $MIGRATIONS_DIR..."
sqlx migrate run --source "$MIGRATIONS_DIR" --database-url "$DATABASE_URL"

echo "Database initialisation complete."
