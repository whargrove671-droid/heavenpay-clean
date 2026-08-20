#!/usr/bin/env bash
# =============================================================================
# Copyright (c) 2026 HavenPay Technologies Limited
# HavenPay Source Copyright Header Verification & Enforcement Utility
# =============================================================================

set -euo pipefail

MODE="check"
case "${1:-}" in
    --apply) MODE="apply" ;;
    --check|"") MODE="check" ;;
    *)
        echo "Usage: $0 [--check|--apply]"
        exit 1
        ;;
esac

COPYRIGHT_MATCH="HavenPay Technologies Limited"
COPYRIGHT_RUST="// Copyright (c) 2026 HavenPay Technologies Limited"
COPYRIGHT_SHELL="# Copyright (c) 2026 HavenPay Technologies Limited"
COPYRIGHT_SQL="-- Copyright (c) 2026 HavenPay Technologies Limited"

MISSING_COUNT=0
PROCESSED_COUNT=0

echo "================================================================="
echo "🛡️  HavenPay Source Copyright Header Utility (Mode: ${MODE})"
echo "================================================================="

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

find_files() {
    find "$ROOT_DIR/backend" "$ROOT_DIR/frontend" "$ROOT_DIR/scripts" "$ROOT_DIR/infrastructure" \
        -type f \( -name "*.rs" -o -name "*.ts" -o -name "*.tsx" -o -name "*.sh" -o -name "*.sql" \) \
        ! -path "*/target/*" ! -path "*/node_modules/*" ! -path "*/dist/*" ! -path "*/.sqlx/*" 2>/dev/null || true
}

for file in $(find_files); do
    PROCESSED_COUNT=$((PROCESSED_COUNT + 1))
    
    if ! grep -q "$COPYRIGHT_MATCH" "$file"; then
        MISSING_COUNT=$((MISSING_COUNT + 1))
        echo "❌ [MISSING] $file"
        
        if [[ "$MODE" == "apply" ]]; then
            HEADER="$COPYRIGHT_RUST"
            ext="${file##*.}"
            case "$ext" in
                sh)
                    HEADER="$COPYRIGHT_SHELL"
                    ;;
                sql)
                    HEADER="$COPYRIGHT_SQL"
                    ;;
                *)
                    HEADER="$COPYRIGHT_RUST"
                    ;;
            esac
            
            # Check for shebang
            if head -n 1 "$file" | grep -q "^#!"; then
                SHEBANG=$(head -n 1 "$file")
                REST=$(tail -n +2 "$file")
                printf "%s\n%s\n%s\n" "$SHEBANG" "$HEADER" "$REST" > "$file"
            else
                CONTENT=$(cat "$file")
                printf "%s\n\n%s" "$HEADER" "$CONTENT" > "$file"
            fi
            echo "   ↳ ✅ Applied copyright header"
        fi
    fi
done

echo ""
echo "================================================================="
echo "📊 Checked: ${PROCESSED_COUNT} files | Missing: ${MISSING_COUNT} files"
echo "================================================================="

if [[ "$MODE" == "check" && "$MISSING_COUNT" -gt 0 ]]; then
    echo "❌ Error: Copyright headers missing in ${MISSING_COUNT} source files."
    echo "   Run './havenpay/scripts/check-copyright-headers.sh --apply' to add them automatically."
    exit 1
fi

echo "✅ All source files satisfy Layer 1 Copyright Provenance standards."
exit 0
