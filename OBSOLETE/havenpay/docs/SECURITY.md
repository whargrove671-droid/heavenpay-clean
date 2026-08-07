# Security Policy

## Reporting Vulnerabilities

If you discover a security vulnerability in HavenPay, please report it responsibly.

**DO NOT** open a public GitHub issue for security vulnerabilities.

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

## Compliance

> **This project requires jurisdiction-specific legal, regulatory, AML/CFT, sanctions, consumer-protection, licensing, and data-protection review before any production deployment. The existence of security controls in code does not constitute compliance.**
