# Security Policy

## Reporting Vulnerabilities

If you discover a security vulnerability in HavenPay, please report it responsibly.

**DO NOT** open a public GitHub issue for security vulnerabilities. Please refer to our canonical GitHub Security Policy in [`.github/SECURITY.md`](../../.github/SECURITY.md) or use [GitHub Private Vulnerability Reporting](https://github.com/havenpay/havenpay/security/advisories).

### Contact

<!-- TODO: Replace with actual security contact before deployment -->
- **Email**: security@havenpay.example.com
- **PGP Key**: <!-- publish a PGP key for encrypted reports -->

### What to Include

- Description of the vulnerability
- Steps to reproduce
- Potential impact assessment
- Suggested remediation (if any)

### Response Timeline

| Stage | Target |
|-------|--------|
| Acknowledgement | 24 hours |
| Initial assessment | 72 hours |
| Remediation plan | 7 days |
| Fix deployed | Depends on severity |

## Scope

The following are in scope for security reports:

- Authentication and session management
- Authorisation and access controls
- Data exposure or leakage
- Injection vulnerabilities
- Cryptographic weaknesses
- Infrastructure misconfigurations

## Security Practices

- All dependencies are audited via `cargo audit`
- Code is reviewed before merge to `main`
- Secrets are managed via environment variables and secrets managers — never committed
- Structured logs exclude credentials and PII
- TLS is required for all external communication

## Security Review Findings Resolution

| Finding ID | Severity | Finding Description | Remediation Implemented | Status |
|------------|----------|---------------------|-------------------------|--------|
| **SEC-HIGH-05** | High | User-Scoped Idempotency Key Validation (H5) | Enforced user ownership verification on idempotency keys across middleware, payment service, and repository layers to block cross-user key reuse, race hijacking, and information leakage | ✅ RESOLVED |
| **SEC-MED-01** | Medium | Production `.unwrap()` call in `ApiError::into_response` | Replaced with `.unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)` fallback | ✅ RESOLVED |
| **SEC-MED-02** | Medium | Mutex poisoning handling in state stores | Enforced `unwrap_or_else(|e| e.into_inner())` across all state locks | ✅ RESOLVED |
| **SEC-MED-03** | Medium | Event replay resource exhaustion vector | Added configurable batch limits (`batch_size`), sequence cutoff bounds, and replay quota monitoring | ✅ RESOLVED |
| **SEC-LOW-01** | Low | Security Headers Middleware | Implemented `security_headers_middleware` setting HSTS, CSP, `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, Referrer-Policy, and Permissions-Policy | ✅ RESOLVED |
| **SEC-LOW-02** | Low | Idempotency Key Expiration | Periodic database deletion task (`cleanup_expired`) purges expired idempotency records | ✅ RESOLVED |

---

## Pre-Beta Security Checklist

Before entering invite-only beta or public deployment, the following security checks are required:
- [x] Run `cargo audit` and `cargo deny` in CI quality gates.
- [x] Enforce automated container image scanning.
- [x] Apply production HTTP Security Headers middleware.
- [ ] Perform authenticated web application testing with OWASP ZAP against staging environment.
- [ ] Conduct load and endurance testing using realistic transaction traffic.
- [ ] Commission an independent third-party penetration test.

## Compliance

> **This project requires jurisdiction-specific legal, regulatory, AML/CFT, sanctions, consumer-protection, licensing, and data-protection review before any production deployment. The existence of security controls in code does not constitute compliance.**

