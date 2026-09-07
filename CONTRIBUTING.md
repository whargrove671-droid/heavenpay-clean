# Contributing to HavenPay

## Change workflow

All changes to `main` should be proposed through a short-lived branch and pull request.

1. Create a branch from the current `main` branch, for example `feat/payment-retry` or `fix/session-expiry`.
2. Open a draft pull request early, using the pull-request template to record the change and its validation.
3. Before merging, ensure the **Quality Gates** GitHub Actions check passes:
   - `cargo fmt --all -- --check`
   - `cargo clippy --all-targets --all-features -- -D warnings`
   - `cargo build --all-targets`
   - `cargo test --all-targets`
   - dependency and licence checks
4. Update the branch with `main` if required, then squash-merge the pull request.
5. Create release tags only from `main`.

The branch-protection rule for `main` is intended to require this pull-request and CI workflow. Direct pushes should be reserved for emergency recovery and documented in the relevant issue or pull request.
