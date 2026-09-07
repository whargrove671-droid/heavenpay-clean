# Security Policy

HavenPay is committed to ensuring the security, integrity, and privacy of our humanitarian remittance platform, our financial ledger, and our users. We take all security vulnerabilities seriously and appreciate the efforts of the security research community to responsibly disclose findings.

---

## Supported Versions

Only the latest active development versions and tagged releases receive security updates.

| Version | Supported          | Security Maintenance Status |
| ------- | ------------------ | --------------------------- |
| 0.1.x   | :white_check_mark: | Current active release line |
| `main`  | :white_check_mark: | Continuous integration / pre-release |
| < 0.1.0 | :x:                | Unsupported / Deprecated    |

If you are running an unsupported version, we strongly advise upgrading to the latest release before reporting security issues.

---

## Reporting a Vulnerability

**DO NOT open a public GitHub issue, pull request, or discussion to report security vulnerabilities.** Publicly disclosing a vulnerability can put users and funds at risk before a fix is available.

### Preferred Method: GitHub Private Vulnerability Reporting

HavenPay leverages GitHub's native **Private Vulnerability Reporting (PVR)** system:

1. Navigate to the repository on GitHub.
2. Click on the [**Security**](https://github.com/havenpay/havenpay/security) tab.
3. Click [**Advisories**](https://github.com/havenpay/havenpay/security/advisories) in the left sidebar.
4. Click **"Report a vulnerability"** to open a private disclosure draft.
5. Provide the details outlined below and submit.

This creates a confidential workspace where maintainers and the reporter can collaborate on triage, analysis, and fix development prior to coordinated public disclosure.

### Alternative Method: Dedicated Security Contact

If you cannot use GitHub Private Vulnerability Reporting, email our security team:

- **Email**: `security@havenpay.org` (or `security@havenpay.example.com`)
- **Subject Line**: `[SECURITY] Potential Vulnerability in <Component Name>`
- **PGP/GPG Encryption**: For sensitive reports or credentials, request or use the maintainer's public PGP key before sending exploit payloads or sensitive telemetry.

---

## What to Include in a Report

To help us triage and resolve your report as quickly as possible, please provide:

1. **Summary**: A concise description of the vulnerability, potential attack scenario, and affected component(s) (e.g., `havenpay-identity`, `havenpay-payments`, `havenpay-ledger`, `havenpay-api`, or Web client).
2. **Severity Assessment**: Suggested CVSS v3.1 / v4.0 vector or severity rating (Critical, High, Medium, Low) with rationale.
3. **Reproduction Steps**: Step-by-step instructions to reproduce the issue from a clean environment or fresh build.
4. **Proof of Concept (PoC)**: Minimal working code, HTTP request/response transcripts, cURL commands, or test scripts illustrating the flaw without causing denial-of-service or permanent data corruption.
5. **Impact**: What an attacker could achieve (e.g., unauthorized funds transfer, ledger balance divergence, privilege escalation, authentication bypass, data exfiltration).
6. **Suggested Remediation**: Potential fixes or mitigations, if known.

---

## Response Timeline & SLAs

HavenPay adheres to the following response targets:

| Stage | Target Response Time | Description |
| :--- | :--- | :--- |
| **Acknowledgement** | Within 24 hours | Confirmation of receipt by a security maintainer. |
| **Triage & Assessment** | Within 72 hours | Verification of vulnerability validity and initial CVSS severity assignment. |
| **Remediation Plan** | Within 7 business days | Proposed architectural or code fix shared with the reporter for review. |
| **Patch & Deployment** | Dependent on severity | Critical/High: 1–7 days<br>Medium: 14–30 days<br>Low: Next scheduled release |
| **Public Disclosure** | 90 days or upon patch | Coordinated disclosure via GitHub Security Advisory (GHSA) and CVE issuance. |

We keep reporters updated on progress throughout the triage and patch process.

---

## Scope & Vulnerability Classification

### In Scope

We are especially interested in reports regarding:

- **Authentication & Identity**: WebAuthn passkey bypass, session fixation, token tampering, and RBAC privilege escalation (e.g., bypassing `RequireAdmin`).
- **Lightning & Payment Lifecycle**: Preimage leakage, invoice manipulation, payment spoofing, double-spend vulnerabilities, and payment race conditions.
- **Double-Entry Ledger Integrity**: Invariant violations, balance calculation divergence, unauthorized journal injection, and reconciliation tampering.
- **Idempotency & Replay**: Cross-user idempotency key hijacking, hash collisions, and payment replay attacks.
- **Treasury Operations**: Bypass of 1% platform fee calculation or multi-admin approval workflows.
- **API & Infrastructure**: Server-Side Request Forgery (SSRF), Remote Code Execution (RCE), SQL/database injection, insecure deserialization, and HTTP header security bypasses.
- **Tamper-Evident Audit Logging**: Circumvention or silent suppression of structured security audit logs.

### Out of Scope

The following are considered out of scope:

- Distributed Denial of Service (DDoS) attacks against public-facing network infrastructure.
- Social engineering, phishing, or physical attacks targeting HavenPay staff, contributors, or users.
- Vulnerabilities requiring physical access to an unlocked or compromised user terminal/device.
- Theoretical issues without a demonstration of practical exploitability or impact.
- Vulnerabilities in upstream Bitcoin base layer or Lightning peer nodes outside HavenPay's codebase.
- Missing HTTP security headers on non-sensitive static assets without demonstrated risk.
- Self-XSS or reports of scanner output without manual verification.

---

## Safe Harbor & Responsible Disclosure

HavenPay considers security research conducted in accordance with this policy to be **authorized**. We commit to:

- **No Legal Action**: We will not pursue legal action or report researchers to law enforcement for accidental or good-faith violations occurred during adherence to this policy.
- **Collaboration**: Maintain active, respectful communication and work with you to understand and resolve the issue.
- **Credit & Recognition**: Publicly acknowledge your contribution in our GitHub Security Advisory and release notes (unless you prefer anonymity).

We request that researchers:
- Make every effort to avoid privacy violations, degradation of user experience, and destruction of user data or financial transactions.
- Never access, modify, or retain customer data or humanitarian funds.
- Do not exploit a detected vulnerability beyond the minimum required to prove its existence.
- Provide us a reasonable amount of time to remediate the vulnerability before publishing details publicly.

---

## Security Architecture & Best Practices

HavenPay enforces defense-in-depth across our codebase and operational footprint:

- **Memory Safety**: Backend services are implemented in safe Rust, minimizing memory-safety vulnerabilities.
- **Automated CI Gates**: Every pull request must pass `cargo audit`, `cargo deny`, `clippy`, and unit/integration verification tests.
- **Secrets Management**: Secrets and API tokens are never checked into version control and are strictly managed via environment variables and secret stores.
- **Zero-Trust Passkey Authentication**: Elimination of traditional passwords in favor of FIDO2/WebAuthn public-key credentials.
- **Immutable Financial Records**: Financial ledger operations adhere strictly to append-only double-entry bookkeeping with balance verification tests.
