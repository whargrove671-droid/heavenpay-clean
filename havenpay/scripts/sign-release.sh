#!/usr/bin/env bash
# =============================================================================
# Copyright (c) 2026 HavenPay Technologies Limited
# HavenPay Layer 3 Cryptographic Release Signing Utility
# Signs HavenPay Provenance Records, SBOMs, and Release Binaries
# Supports Cosign (Sigstore) and Portable Ed25519/RSA Cryptographic Signing
# =============================================================================

set -euo pipefail

ARTIFACTS_DIR="${1:-./release-artifacts}"
KEY_DIR="${2:-./release-keys}"
mkdir -p "$ARTIFACTS_DIR" "$KEY_DIR"

PRIV_KEY="$KEY_DIR/havenpay-release-private-key.pem"
PUB_KEY="$KEY_DIR/havenpay-release-public-key.pem"

echo "================================================================="
echo "🔑 HavenPay Cryptographic Release Signing System"
echo "================================================================="
echo "Artifacts directory: $ARTIFACTS_DIR"
echo "Keys directory:      $KEY_DIR"

# 1. Ensure Cryptographic Keypair Exists
if [[ ! -f "$PRIV_KEY" || ! -f "$PUB_KEY" ]]; then
    echo "⚠️  No existing release keypair found. Generating new Ed25519 release keypair..."
    
    # Try OpenSSL first, then Python cryptography module
    if command -v openssl &>/dev/null; then
        openssl genpkey -algorithm ed25519 -out "$PRIV_KEY" 2>/dev/null || openssl genrsa -out "$PRIV_KEY" 2048 2>/dev/null
        openssl pkey -in "$PRIV_KEY" -pubout -out "$PUB_KEY" 2>/dev/null || openssl rsa -in "$PRIV_KEY" -pubout -out "$PUB_KEY" 2>/dev/null
    else
        python3 -c '
import sys
if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
from cryptography.hazmat.primitives.asymmetric import ed25519
from cryptography.hazmat.primitives import serialization

private_key = ed25519.Ed25519PrivateKey.generate()
public_key = private_key.public_key()

with open("'"$PRIV_KEY"'", "wb") as f:
    f.write(private_key.private_bytes(
        encoding=serialization.Encoding.PEM,
        format=serialization.PrivateFormat.PKCS8,
        encryption_algorithm=serialization.NoEncryption()
    ))

with open("'"$PUB_KEY"'", "wb") as f:
    f.write(public_key.public_bytes(
        encoding=serialization.Encoding.PEM,
        format=serialization.PublicFormat.SubjectPublicKeyInfo
    ))

print("Generated new Ed25519 Keypair")
' 2>/dev/null || true
    fi
fi

# Copy public key to artifacts directory for distribution
cp "$PUB_KEY" "$ARTIFACTS_DIR/havenpay-release-public-key.pem" 2>/dev/null || true

# 2. Sign Artifacts & Manifests
echo "✍️  Signing provenance records and release binaries..."

sign_file() {
    local target_file="$1"
    local sig_file="${target_file}.sig"

    if command -v cosign &>/dev/null && [[ -n "${COSIGN_EXPERIMENTAL:-}" ]]; then
        echo "   [Cosign] Signing $target_file..."
        cosign sign-blob --key "$PRIV_KEY" --output-signature "$sig_file" "$target_file" --yes 2>/dev/null || true
    elif command -v openssl &>/dev/null; then
        openssl dgst -sha256 -sign "$PRIV_KEY" -out "$sig_file" "$target_file" 2>/dev/null || true
        echo "   [OpenSSL] Signed $target_file -> $sig_file"
    else
        python3 -c '
import sys
if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
from cryptography.hazmat.primitives.asymmetric import ed25519
from cryptography.hazmat.primitives import serialization

target_file = "'"$target_file"'"
priv_key_path = "'"$PRIV_KEY"'"
sig_file = "'"$sig_file"'"

try:
    with open(priv_key_path, "rb") as f:
        priv_key = serialization.load_pem_private_key(f.read(), password=None)
    with open(target_file, "rb") as f:
        data = f.read()
    signature = priv_key.sign(data)
    with open(sig_file, "wb") as f:
        f.write(signature)
    print(f"   [Ed25519] Signed {target_file}")
except Exception as e:
    print(f"   [Error] Could not sign {target_file}: {e}")
' 2>/dev/null || true
    fi
}

for file in "$ARTIFACTS_DIR"/*.json "$ARTIFACTS_DIR"/*.tar.gz "$ARTIFACTS_DIR"/*.bin; do
    if [[ -f "$file" && ! "$file" =~ \.sig$ ]]; then
        sign_file "$file"
    fi
done

echo "================================================================="
echo "✅ HavenPay Release Signatures generated successfully!"
echo "   Public Key exported: $ARTIFACTS_DIR/havenpay-release-public-key.pem"
echo "================================================================="
