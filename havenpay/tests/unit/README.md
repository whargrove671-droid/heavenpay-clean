# Unit Tests Directory (`tests/unit`)

Contains fast, isolated unit tests for individual functions, pure domain logic, and isolated helpers across HavenPay crates.

## Guidelines
- Must execute in milliseconds without external network or database dependencies.
- Use mocks or in-memory implementations for trait interfaces.
