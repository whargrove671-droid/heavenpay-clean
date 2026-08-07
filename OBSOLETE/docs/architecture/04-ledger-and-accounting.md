# Chunk 4 — Ledger and Accounting Engine

Use an append-only double-entry ledger. Entries are never edited or deleted; corrections are reversing entries. Every committed transaction balances, and reported balances are derived from entries, not mutable balance fields.

Accounts cover platform cash and settlement assets; user and pending-settlement liabilities; service-fee revenue; and operating expenses. A transaction records ID, timestamp, status, reference, metadata, and balanced debit/credit entries. Financial requests carry idempotency keys. Lifecycle: requested → validated → posted → committed → audited.

Automated reconciliation compares ledger totals with Lightning/provider records, treasury balances, and settlement accounts. Use transactional posting or explicit compensating entries. Index identifiers, accounts, and timestamps; partition carefully as volume grows. Test posting, reversals, concurrent transactions, recovery, and properties: debits equal credits, duplicate idempotency keys do not duplicate effects, and rebuilt balances match caches.
