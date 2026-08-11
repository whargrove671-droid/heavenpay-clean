# HavenPay Cryptographic Release Provenance Standard

Copyright (c) 2026 HavenPay Technologies Limited.

HavenPay implements an open-source, multi-layered **Cryptographic Provenance Framework** to ensure that every software release can be independently traced, audited, and verified from source commit to binary distribution.

---

## 🧬 The 6 Provenance Layers

```
Source Code Header
      │ (Layer 1: Copyright Notices)
      ▼
Git Repository & Tag
      │ (Layer 2: Signed Commit & Tag History)
      ▼
Build Pipeline Execution
      ├─ Layer 3: Cryptographic Release Signatures (Cosign / Ed25519)
      ├─ Layer 4: Software Bill of Materials (SPDX 2.3 & CycloneDX 1.5 SBOM)
      └─ Layer 5: Build Provenance Manifest (Signed provenance record JSON)
      │
      ▼
Public Release Verification Engine
      └─ Layer 6: End-to-End Cryptographic Audit (verify-release-provenance.sh)
```

---

### Layer 1: Copyright Notices
Every significant source file across backend services (`.rs`), web client (`.ts`, `.tsx`), database migrations (`.sql`), and deployment scripts (`.sh`) carries the official copyright header:

```
Copyright (c) 2026 HavenPay Technologies Limited
```

Automated verification is enforced via:
```bash
./havenpay/scripts/check-copyright-headers.sh --check
```

---

### Layer 2: Git History & Tag Signatures
Release tags (e.g. `v1.1.0`) are cryptographically signed using GPG or SSH keys (`git tag -s v1.1.0`).
Each release provenance record embeds:
- **Git Commit 40-char SHA**
- **Git Tag & Branch**
- **Source Tree Reproducible SHA-256 Checksum**

---

### Layer 3: Release Signatures
Release binaries, source tarballs, SBOM manifests, and provenance records are signed using **Cosign (Sigstore)** with fallback to **Ed25519** keypair signing.
Signatures are saved as `.sig` files alongside release assets.

Generate signatures:
```bash
./havenpay/scripts/sign-release.sh ./release-artifacts ./release-keys
```

---

### Layer 4: Software Bill of Materials (SBOM)
Every release includes machine-readable SBOMs formatted in **SPDX 2.3** (`havenpay-sbom.spdx.json`) and **CycloneDX 1.5** (`havenpay-sbom.cyclonedx.json`).
Dependency trees across Rust Crates (`Cargo.lock`) and Node packages (`package.json`) are recorded and checksummed.

Generate SBOM:
```bash
./havenpay/scripts/generate-sbom.sh ./release-artifacts
```

---

### Layer 5: Build Provenance Record
A structured, cryptographically signed JSON manifest (`havenpay-v1.1.0-provenance.json`) binds:

```json
{
  "publisher": "HavenPay Technologies Limited",
  "release_version": "v1.1.0",
  "release_date": "2026-08-11T03:46:53Z",
  "git": {
    "commit": "abc1234567890def1234567890def1234567890",
    "tag": "v1.1.0"
  },
  "source": {
    "hash_type": "SHA-256",
    "hash": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
  },
  "build_environment": {
    "target_triple": "x86_64-unknown-linux-gnu",
    "rustc_version": "rustc 1.80.0",
    "node_version": "v20.11.0"
  },
  "sbom": {
    "spdx_file": "havenpay-sbom.spdx.json",
    "sha256": "3a5c8e..."
  },
  "artifacts": [
    {
      "name": "havenpay-api",
      "sha256": "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
      "size_bytes": 14589200
    }
  ]
}
```

Generate Provenance Manifest:
```bash
./havenpay/scripts/generate-provenance.sh v1.1.0 ./release-artifacts
```

---

### Layer 6: Public Verification Engine
Anyone can independently verify the cryptographic provenance of a HavenPay release bundle:

```bash
./havenpay/scripts/verify-release-provenance.sh ./release-artifacts ./release-artifacts/havenpay-release-public-key.pem
```

The verification engine checks:
1. **Signature Validity**: Verifies cryptographic Ed25519/Cosign signature on `provenance.json`.
2. **Binary Integrity**: Verifies local binary SHA-256 hashes match `provenance.json`.
3. **SBOM Integrity**: Verifies SPDX SBOM hash consistency.
4. **Source Attribution**: Confirms publisher identity matches `HavenPay Technologies Limited`.

Output:
```
=================================================================
🧬 PROVENANCE VERIFICATION SUMMARY
=================================================================
   Source Code Hash:   VERIFIED
   Git Commit SHA:     VERIFIED
   Build Environment:  VERIFIED
   SBOM Integrity:     VERIFIED
   Binary SHA-256:     VERIFIED
   Publisher Sig:      VERIFIED (Signed by: HavenPay Technologies Limited)
=================================================================
✨ 100% Cryptographic Provenance Verification SUCCESSFUL!
=================================================================
```
