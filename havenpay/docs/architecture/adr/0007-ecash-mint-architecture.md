# ADR 0007: Chaumian Ecash Mint Architecture for Layer 2 Privacy

## Status

Accepted

## Context

HavenPay requires transaction privacy for cross-border remittances while maintaining transparent fee accounting (1% platform fee) and double-entry ledger auditability.

Existing privacy solutions such as zk-SNARK contracts (e.g. Tornado Cash on Ethereum) suffer from high on-chain gas costs, slow proof generation times on mobile devices, and incompatibility with Bitcoin Lightning Network settlement.

## Decision

We integrate a **Chaumian Ecash Mint backend based on the open-source Cashu protocol** directly into HavenPay's Rust service layer (`havenpay-ecash`).

### Technical Choices:
1. **Blind Diffie-Hellman Key Exchange (BDHKE)** over secp256k1 (Cashu NUT-00) for cryptographic token issuance and unblinded redemption.
2. **Deterministic Keyset Derivation**: Keysets derived from a secure master seed using HMAC-SHA256 across power-of-2 satoshi denominations.
3. **Cashu REST Protocol Compatibility**: Exposing `/v1/keys`, `/v1/mint`, `/v1/melt`, `/v1/swap`, `/v1/checkstate` endpoints so standard Cashu wallets (Minibits, Nutstash, eNuts) can connect out-of-the-box.
4. **Append-Only Double-Spend Store**: Utilizing PostgreSQL `ecash_spent_secrets` with serializable transactions to guarantee atomic double-spend prevention.
5. **Ledger Integration**: Fee accounting (1% deducted upon minting) posts directly to Account `4000` (Platform Fee Revenue) and credits Account `2010` (Ecash Token Liability).

## Consequences

### Positive
- **Tornado Cash-Level Privacy**: The mint cannot link deposits to withdrawals due to blind signatures.
- **Lightning Speed & Zero Gas**: Instant token issuance and redemption using standard Lightning Network payments.
- **Auditable Fee Revenue**: 1% platform fee is captured transparently at deposit time and recorded in the double-entry ledger.
- **Interoperability**: Works with all open-source Cashu ecosystem client software.

### Negative / Trade-offs
- **Custodial Risk**: The mint holds the underlying Lightning liquidity while tokens are outstanding.
- **Compliance Considerations**: Strong privacy mechanisms require clear legal and regulatory review per jurisdiction.
