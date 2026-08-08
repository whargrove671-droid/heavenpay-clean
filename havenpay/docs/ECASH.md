# Chaumian Ecash Mint (Cashu Protocol)

HavenPay includes a Chaumian Ecash Mint built on the open-source [Cashu protocol](https://github.com/cashubtc/nuts). This subsystem provides Tornado Cash-level transaction privacy on Layer 2 while maintaining HavenPay's transparent 1% fee model and auditability.

## Architectural Overview

```text
 Client (Cashu Wallet)                HavenPay Mint                Lightning Network
        │                                   │                              │
        │─── 1. POST /v1/mint/quote ───────→│                              │
        │    { amount: 100,000 sats }       │─── create_invoice() ────────→│
        │←── bolt11 invoice (100k sats) ────│                              │
        │                                   │                              │
        │─── [User pays invoice via LN] ───→│                              │
        │                                   │←── invoice settled ──────────│
        │                                   │                              │
        │─── 2. POST /v1/mint/bolt11 ──────→│                              │
        │    { blinded_messages[...] }      │─── post ledger entry ───────→│ Ledger:
        │                                   │    DR 1000 Liquidity 100k    │   1% Fee (1000 sats) -> Account 4000
        │                                   │    CR 2010 Ecash Liab 99k    │   Net Ecash (99k sats) -> Account 2010
        │                                   │    CR 4000 Fee Rev    1k     │
        │←── 3. blind_signatures[...] ──────│                              │
        │                                   │                              │
        │    [User unblinds locally]        │                              │
        │    (holds 99,000 sats ecash)      │                              │
```

## Cryptographic Privacy Model

### Blind Diffie-Hellman Key Exchange (BDHKE)

1. **Hash to Curve**: The client creates a secret string $x$ and computes $Y = \text{HashToCurve}(x)$ on secp256k1.
2. **Blinding**: Client picks a random scalar $r$ and blinds $Y$:
   $$B' = Y + r \cdot G$$
3. **Blind Signing**: The mint signs $B'$ with key $k$ corresponding to the denomination:
   $$C' = k \cdot B'$$
4. **Unblinding**: The client removes the blinding factor $r$ using mint public key $K = k \cdot G$:
   $$C = C' - r \cdot K = k \cdot (Y + r \cdot G) - r \cdot (k \cdot G) = k \cdot Y$$
5. **Redemption**: When spending, the client reveals $(x, C)$. The mint verifies $k \cdot \text{HashToCurve}(x) == C$.

Because $B'$ is cryptographically blinded when the mint signs it, **the mint mathematically cannot link the token $(x, C)$ presented during redemption back to the user who deposited the funds.**

## Cashu Protocol Support (NUTs)

HavenPay implements the following standard Cashu specifications:
- **NUT-00**: Cryptographic primitives (BDHKE over secp256k1)
- **NUT-01**: Mint public keys
- **NUT-02**: Keyset selection & rotation
- **NUT-03**: Token swap (split / combine denominations)
- **NUT-04**: Minting tokens via Lightning deposit
- **NUT-05**: Melting tokens via Lightning payout
- **NUT-06**: Mint information metadata
- **NUT-07**: Token state verification

## Double-Spend Prevention

The mint maintains an append-only `ecash_spent_secrets` database table. Whenever a proof $(x, C)$ is redeemed (during a melt or swap operation), its secret string $x$ is atomically checked and marked as spent within a database transaction. Attempting to spend the same secret twice results in an immediate `409 Conflict / DoubleSpend` error.

## Accounting Integration

Ecash token issuance and redemption are fully reconciled in HavenPay's double-entry ledger:
- **Minting (Deposit)**:
  - Debit `1000` (Lightning Liquidity) for gross deposit
  - Credit `2010` (Ecash Token Liability) for net issued tokens (99%)
  - Credit `4000` (Platform Fee Revenue) for 1% platform fee
- **Melting (Withdrawal)**:
  - Debit `2010` (Ecash Token Liability) for burned tokens
  - Credit `1000` (Lightning Liquidity) for payout amount

## Keyset Management

Keysets are derived deterministically using `HMAC-SHA256(master_seed, "cashu_keyset_v1_denom_" || denomination)`.
Standard power-of-2 satoshi denominations are used: `1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096`.
