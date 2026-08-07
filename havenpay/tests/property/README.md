# Property-Based Tests Directory (`tests/property`)

Contains property-based testing suites leveraging `proptest` to test mathematical invariants, ordering independence, and state symmetry across randomized inputs.

## Key Properties Tested
- `SUM(debits) == SUM(credits)` across arbitrary account graphs.
- Rejection of unbalanced or non-positive transactions.
- Equivalence of incremental projection application vs full event replay.
