# Chunk 1 — Monorepo and Engineering Standards

Use a monorepo to version backend services, web and mobile clients, shared contracts, infrastructure, documentation, and tests together.

```text
havenpay/
├── backend/{api,auth,ledger,payments,treasury,notifications,common}/
├── frontend/{web,admin}/
├── mobile/
├── shared/{protobuf,sdk,crypto}/
├── infrastructure/{docker,kubernetes,terraform,monitoring}/
├── docs/  tests/  scripts/  .github/
└── README.md  CONTRIBUTING.md  SECURITY.md  ARCHITECTURE.md  API.md
```

Keep module boundaries narrow and explicit. Use `main`, `develop`, `feature/*`, `release/*`, and `hotfix/*` branches; require reviewed pull requests and passing automated checks before merge. Enforce Rust formatting and Clippy, strict compiler warnings, conventional commits, unit/integration/end-to-end/load tests, and documented public APIs.

Load configuration from defaults, configuration files, environment variables, and deployment secrets; never hard-code secrets. Use structured JSON logs with timestamp, service, request ID, appropriate user reference, level, and message. Do not log credentials or unnecessary personal data. Standardise API errors, for example `INVALID_REQUEST`, and maintain clear setup, contribution, security, architecture, API, and change-log documentation.
