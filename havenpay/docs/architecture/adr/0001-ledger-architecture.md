# ADR 0001: Append-Only Double-Entry Ledger Architecture

## Status
Accepted

## Context
Financial software requires immutable auditability, mathematical correctness, and clear point-in-time balance reconstruction. Standard CRUD balance updates in traditional database schemas risk data corruption, silent balance drifts, lost updates, and incomplete audit trails.

## Decision
We adopt an append-only double-entry accounting engine in `havenpay_ledger`:
1. **Immutable Journal Entries**: All financial movements are recorded as immutable `JournalEntry` records containing balanced `EntryLine` items.
2. **Double-Entry Invariant**: Every `JournalEntry` strictly enforces `SUM(debits) == SUM(credits)` across all participating accounts. Any unbalanced entry is rejected immediately before persistence.
3. **Derived Balances**: Account balances are derived read projections computed from journal entries, guaranteeing zero balance drift.
4. **CQRS Read-Model Projections**: Balance projections (`AccountBalanceProjection`) are maintained in memory (`BalanceProjectionStore`) and can be replayed or restored from snapshots at any sequence $N$.

## Consequences
- **Positive**: Complete auditability, impossibility of silent money creation/destruction, deterministic balance replay.
- **Negative**: Balance queries require projection materialization or database indexing; financial corrections require explicit reversing entries rather than in-place edits.
