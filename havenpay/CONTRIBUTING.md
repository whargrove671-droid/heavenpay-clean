# Contributing to HavenPay

Thank you for your interest in contributing to HavenPay! This document outlines the process for contributing to this project.

## Development Workflow

1. **Fork** the repository and create a feature branch from `develop`:
   ```bash
   git checkout develop
   git checkout -b feature/your-feature-name
   ```

2. **Make changes** following the coding standards below.

3. **Write tests** for every new feature or bug fix.

4. **Commit** using [Conventional Commits](https://www.conventionalcommits.org/):
   ```
   feat(api): add user registration endpoint
   fix(ledger): correct rounding in fee calculation
   docs(setup): update Docker prerequisites
   test(auth): add session expiration tests
   ```

5. **Open a Pull Request** against `develop` with:
   - Clear description of the change
   - Link to any related issue
   - Evidence that tests pass

## Coding Standards

### Rust
- Format with `cargo fmt`
- Zero warnings from `cargo clippy -- -D warnings`
- All public items must have doc comments
- Unit tests alongside source; integration tests in `tests/`

### General
- No secrets, credentials, or PII in code or logs
- All API changes must update OpenAPI documentation
- Security-sensitive changes require explicit review

## Branch Strategy

| Branch | Purpose |
|--------|---------|
| `main` | Production-ready releases |
| `develop` | Integration branch |
| `feature/*` | New features |
| `release/*` | Release preparation |
| `hotfix/*` | Urgent production fixes |

## Reporting Issues

- Use GitHub Issues with appropriate labels
- Include reproduction steps, expected behaviour, and environment details
- **Security vulnerabilities**: see [SECURITY.md](docs/SECURITY.md) — do not open public issues

## Code of Conduct

Be respectful, constructive, and inclusive. We are building financial infrastructure that serves vulnerable populations — quality and integrity matter.
