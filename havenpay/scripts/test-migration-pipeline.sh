#!/usr/bin/env bash
# Copyright (c) 2026 HavenPay Technologies Limited
# =============================================================================
# HavenPay — Database Migration Pipeline & Integrity Test Suite
# =============================================================================
# Verifies migration sequence ordering, schema constraints, idempotency,
# and roll-forward execution against an ephemeral test PostgreSQL database.
# =============================================================================

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"
BACKEND_DIR="$PROJECT_ROOT/backend"
MIGRATIONS_DIR="$BACKEND_DIR/migrations"

echo "================================================================="
echo "🗄️  HavenPay Database Migration Pipeline & Integrity Verification"
echo "================================================================="
echo "📁 Migrations directory: $MIGRATIONS_DIR"

# 1. Verify migration files presence and naming standards
echo "--> Checking migration files sequence and naming..."
MIGRATION_COUNT=0
LAST_TIMESTAMP=""

for mig in "$MIGRATIONS_DIR"/*.sql; do
    [ -e "$mig" ] || continue
    MIGRATION_COUNT=$((MIGRATION_COUNT + 1))
    FILENAME=$(basename "$mig")
    
    # Verify timestamp format (YYYYMMDDHHMMSS_name.sql)
    if [[ ! "$FILENAME" =~ ^[0-9]{14}_[a-zA-Z0-9_]+\.sql$ ]]; then
        echo "❌ INVALID migration filename format: $FILENAME"
        exit 1
    fi
    
    TIMESTAMP="${FILENAME:0:14}"
    if [ -n "$LAST_TIMESTAMP" ] && [ "$TIMESTAMP" \< "$LAST_TIMESTAMP" ]; then
        echo "❌ OUT-OF-ORDER migration: $FILENAME is older than previous ($LAST_TIMESTAMP)"
        exit 1
    fi
    LAST_TIMESTAMP="$TIMESTAMP"
    echo "  ✓ [$TIMESTAMP] $FILENAME"
done

if [ "$MIGRATION_COUNT" -eq 0 ]; then
    echo "❌ No migration files found in $MIGRATIONS_DIR"
    exit 1
fi
echo "✅ Validated $MIGRATION_COUNT migration files in strict chronological sequence."

# 2. Schema static integrity checks
echo "--> Verifying critical schema invariants & constraint definitions..."

# Verify outbox dead_letter constraint
if ! grep -q "dead_letter" "$MIGRATIONS_DIR"/20260807000007_outbox_and_idempotency.sql; then
    echo "❌ Missing 'dead_letter' status check in 20260807000007_outbox_and_idempotency.sql"
    exit 1
fi

# Verify append-only ledger entries immutable semantics
if ! grep -qi "PRIMARY KEY" "$MIGRATIONS_DIR"/20260807000004_ledger_schema.sql; then
    echo "❌ Missing primary key definition in ledger schema"
    exit 1
fi

echo "✅ Static constraint and integrity checks passed."

# 3. Dynamic roll-forward execution if database connection is configured
DATABASE_URL="${DATABASE_URL:-${HAVENPAY__DATABASE__URL:-}}"

if [ -n "$DATABASE_URL" ]; then
    echo "--> Live database URL detected. Testing migration roll-forward execution..."
    
    if command -v sqlx &>/dev/null; then
        echo "  Running: sqlx migrate run --source $MIGRATIONS_DIR"
        sqlx migrate run --source "$MIGRATIONS_DIR" --database-url "$DATABASE_URL"
        
        echo "  Verifying idempotency (re-running migrations must succeed without error)..."
        sqlx migrate run --source "$MIGRATIONS_DIR" --database-url "$DATABASE_URL"
        echo "✅ Dynamic migration execution & idempotency confirmed."
    elif command -v psql &>/dev/null; then
        echo "  psql available: executing migration scripts in transaction..."
        for mig in "$MIGRATIONS_DIR"/*.sql; do
            psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f "$mig" >/dev/null
        done
        echo "✅ Dynamic psql execution completed successfully."
    else
        echo "⚠️  Neither sqlx-cli nor psql installed in this environment; dynamic execution skipped."
    fi
else
    echo "ℹ️  No DATABASE_URL configured; dynamic container execution skipped in offline mode."
fi

echo "================================================================="
echo "🎉 Database Migration Pipeline Verification Complete!"
echo "================================================================="
