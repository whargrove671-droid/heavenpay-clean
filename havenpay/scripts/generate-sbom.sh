#!/usr/bin/env bash
# =============================================================================
# Copyright (c) 2026 HavenPay Technologies Limited
# HavenPay Layer 4 Software Bill of Materials (SBOM) Generator Utility
# Generates SPDX 2.3 & CycloneDX 1.5 JSON SBOMs for Backend & Frontend
# =============================================================================

set -euo pipefail

OUTPUT_DIR="${1:-./release-artifacts}"
mkdir -p "$OUTPUT_DIR"

TIMESTAMP=$(date -u +"%Y-%m-%dT%H:%M:%SZ")
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

SPDX_FILE="$OUTPUT_DIR/havenpay-sbom.spdx.json"
CYCLONEDX_FILE="$OUTPUT_DIR/havenpay-sbom.cyclonedx.json"
TMP_BACKEND="$OUTPUT_DIR/tmp_backend_deps.json"
TMP_FRONTEND="$OUTPUT_DIR/tmp_frontend_deps.json"

echo "================================================================="
echo "📋 HavenPay Software Bill of Materials (SBOM) Generator"
echo "================================================================="
echo "Outputs directory: $OUTPUT_DIR"
echo "Timestamp: $TIMESTAMP"

# Extract Cargo dependencies
CARGO_LOCK="$ROOT_DIR/backend/Cargo.lock"

if [[ -f "$CARGO_LOCK" ]]; then
    echo "🔍 Parsing Rust workspace dependencies from Cargo.lock..."
    python3 -c '
import json

lock_file = "'"$CARGO_LOCK"'"
pkgs = []
try:
    with open(lock_file, "r", encoding="utf-8") as f:
        curr = {}
        for line in f:
            line = line.strip()
            if line == "[[package]]":
                if curr.get("name") and curr.get("version"):
                    pkgs.append({"name": curr["name"], "version": curr["version"], "ecosystem": "cargo", "supplier": "HavenPay / Crates.io"})
                curr = {}
            elif line.startswith("name = "):
                curr["name"] = line.split("=")[1].strip().strip("\"")
            elif line.startswith("version = "):
                curr["version"] = line.split("=")[1].strip().strip("\"")
        if curr.get("name") and curr.get("version"):
            pkgs.append({"name": curr["name"], "version": curr["version"], "ecosystem": "cargo", "supplier": "HavenPay / Crates.io"})
except Exception as e:
    pass

with open("'"$TMP_BACKEND"'", "w", encoding="utf-8") as f:
    json.dump(pkgs, f)
'
else
    echo "[]" > "$TMP_BACKEND"
fi

# Extract Frontend dependencies
PACKAGE_JSON="$ROOT_DIR/frontend/web/package.json"
if [[ -f "$PACKAGE_JSON" ]]; then
    echo "🔍 Parsing React client dependencies from package.json..."
    python3 -c '
import json

pkg_json = "'"$PACKAGE_JSON"'"
try:
    with open(pkg_json, "r", encoding="utf-8") as f:
        data = json.load(f)
    deps = data.get("dependencies", {})
    dev_deps = data.get("devDependencies", {})
    merged = {**deps, **dev_deps}
    pkgs = [{"name": k, "version": v.replace("^", "").replace("~", ""), "ecosystem": "npm", "supplier": "HavenPay / npm"} for k, v in merged.items()]
except Exception as e:
    pkgs = []

with open("'"$TMP_FRONTEND"'", "w", encoding="utf-8") as f:
    json.dump(pkgs, f)
'
else
    echo "[]" > "$TMP_FRONTEND"
fi

echo "⚙️  Generating SPDX 2.3 JSON SBOM at ${SPDX_FILE}..."

python3 -c '
import json

with open("'"$TMP_BACKEND"'", "r", encoding="utf-8") as f:
    backend_pkgs = json.load(f)

with open("'"$TMP_FRONTEND"'", "r", encoding="utf-8") as f:
    frontend_pkgs = json.load(f)

all_pkgs = backend_pkgs + frontend_pkgs

spdx_doc = {
    "spdxVersion": "SPDX-2.3",
    "dataLicense": "CC0-1.0",
    "SPDXID": "SPDXRef-DOCUMENT",
    "name": "HavenPay Release SBOM",
    "documentNamespace": "https://havenpay.org/spdx/havenpay-v1.1.0",
    "creationInfo": {
        "creators": [
            "Organization: HavenPay Technologies Limited",
            "Tool: HavenPay Provenance Generator v1.0.0"
        ],
        "created": "'"$TIMESTAMP"'"
    },
    "packages": [
        {
            "name": "HavenPay Engine Workspace",
            "SPDXID": "SPDXRef-Package-HavenPay",
            "versionInfo": "1.1.0",
            "downloadLocation": "git+https://github.com/havenpay/havenpay.git",
            "filesAnalyzed": False,
            "supplier": "Organization: HavenPay Technologies Limited",
            "licenseConcluded": "AGPL-3.0-only",
            "copyrightText": "Copyright (c) 2026 HavenPay Technologies Limited"
        }
    ]
}

for i, pkg in enumerate(all_pkgs):
    pname = pkg["name"]
    pver = pkg["version"]
    psupplier = pkg.get("supplier", "Third Party")
    spdx_doc["packages"].append({
        "name": pname,
        "SPDXID": f"SPDXRef-Package-Dep-{i}-{pname}",
        "versionInfo": pver,
        "downloadLocation": "NOASSERTION",
        "filesAnalyzed": False,
        "supplier": f"Organization: {psupplier}",
        "licenseConcluded": "NOASSERTION",
        "copyrightText": "NOASSERTION"
    })

with open("'"$SPDX_FILE"'", "w", encoding="utf-8") as f:
    json.dump(spdx_doc, f, indent=2)

cyclonedx_components = []
for p in all_pkgs:
    pname = p["name"]
    pver = p["version"]
    peco = p.get("ecosystem", "generic")
    cyclonedx_components.append({
        "type": "library",
        "name": pname,
        "version": pver,
        "purl": f"pkg:{peco}/{pname}@{pver}"
    })

cyclonedx_doc = {
    "bomFormat": "CycloneDX",
    "specVersion": "1.5",
    "serialNumber": "urn:uuid:havenpay-release-v1.1.0-sbom",
    "version": 1,
    "metadata": {
        "timestamp": "'"$TIMESTAMP"'",
        "authors": [
            {
                "name": "HavenPay Security & Engineering Team",
                "email": "security@havenpay.org"
            }
        ],
        "component": {
            "type": "application",
            "name": "HavenPay Release Suite",
            "version": "1.1.0",
            "supplier": {
                "name": "HavenPay Technologies Limited",
                "url": ["https://havenpay.org"]
            }
        }
    },
    "components": cyclonedx_components
}

with open("'"$CYCLONEDX_FILE"'", "w", encoding="utf-8") as f:
    json.dump(cyclonedx_doc, f, indent=2)
'

rm -f "$TMP_BACKEND" "$TMP_FRONTEND"

echo "✅ SPDX 2.3 SBOM created: ${SPDX_FILE}"
echo "✅ CycloneDX 1.5 SBOM created: ${CYCLONEDX_FILE}"
echo "================================================================="
