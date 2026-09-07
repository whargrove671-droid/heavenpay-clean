# HavenPay Zero-Capital Bootstrap & Liquidity Guide

This guide explains how to launch and operate HavenPay without locking up capital or maintaining large upfront Lightning Network liquidity balances.

---

## 1. Executive Summary

A common challenge when launching Lightning and Ecash infrastructure is the requirement for **upfront channel liquidity** (holding Bitcoin in on-chain nodes to facilitate inbound/outbound payments). 

HavenPay's architecture eliminates this capital requirement through three core mechanisms:
1. **Full-Reserve Ecash Deposits**: The Chaumian Mint is collateralized by user deposits. Deposit Lightning payments automatically fund the mint's balance before tokens are issued.
2. **Lightning Provider Abstraction (`LightningProvider`)**: Plug-and-play gateway adapters (e.g. Alby Hub, LNBits, Strike, OpenNode) that handle node operations and channel liquidity on day one.
3. **Just-In-Time (JIT) LSP Liquidity**: Lightning Service Providers (LSPs) dynamically open channels on demand as customer payment volume grows.

---

## 2. Ecash Full-Reserve Collateral Model

In `havenpay-ecash`, **user deposits supply 100% of the mint's operating liquidity**. You do not need seed capital to issue ecash tokens.

```text
 ┌────────────────┐       1. Deposit 100k sats via LN       ┌────────────────┐
 │ SENDER (USER)  │────────────────────────────────────────→│ HAVENPAY MINT  │
 └────────────────┘                                         │ (Holds 100k s) │
         │                2. Mint issues 99k sats ecash     └────────────────┘
         │                   (1k fee -> Account 4000)                │
         ▼                                                           │
 ┌────────────────┐       3. Redeem 99k sats ecash via LN    ┌────────▼───────┐
 │ RECEIVER (USER)│────────────────────────────────────────→│ LIGHTNING NODE │
 └────────────────┘       4. Mint pays 99k sats out         └────────────────┘
                             (using Sender's deposit!)
```

### Flow Mechanics:
1. **User A Deposits**: User A pays a 100,000 satoshi Lightning deposit invoice.
2. **Instant Revenue & Reserve**: HavenPay receives 100,000 sats into its Lightning node. The mint issues 99,000 sats in blinded ecash tokens to User A and credits **1,000 sats (1%)** directly to Account `4000` (Fee Revenue).
3. **Collateral Balance**: The mint now holds 100,000 sats of real Bitcoin collateral backing 99,000 sats of outstanding token liabilities (a **101% backing ratio**).
4. **User B Withdrawal (Melt)**: User B redeems 99,000 sats of ecash to pay an external Lightning invoice. The mint uses the 100,000 sats collected from User A to fulfill the payout.

> **Result**: The mint is always over-collateralized by design. Zero personal Bitcoin is needed to back user tokens.

---

## 3. Zero-Liquidity Backend Strategies

`havenpay-payments` relies on the modular `LightningProvider` trait. You can choose from three deployment tiers based on your capital and operational readiness:

### Tier 1: Gateway Provider API (Zero Node Capital — Fast Launch)
Instead of running a dedicated LND or Core Lightning node with manual channel management, configure a hosted or self-hosted gateway API:

* **Alby Hub / Nostr Wallet Connect (NWC)**: Connect your HavenPay API to an Alby Hub instance. Alby handles channel management, routing, and node uptime.
* **LNBits API Adapter**: Connect `havenpay-payments` to an LNBits instance backed by custodial or LSP-managed funding.
* **Strike / OpenNode / ZBD REST API**: Delegate invoice creation and settlement to a regulated payment gateway while collecting your 1% fee on every transaction.

```rust
// havenpay/backend/payments/src/provider.rs
#[async_trait]
pub trait LightningProvider: Send + Sync {
    async fn create_invoice(&self, amount_sats: u64, memo: &str) -> Result<InvoiceResponse, PaymentError>;
    async fn pay_invoice(&self, bolt11: &str) -> Result<PaymentResponse, PaymentError>;
    async fn check_invoice_status(&self, payment_hash: &str) -> Result<InvoiceStatus, PaymentError>;
}
```

### Tier 2: Lightning Service Provider (LSP) + JIT Channels
If running your own LND/CLN node via `infrastructure/docker`, pair it with an **LSP**:

* **Just-In-Time (JIT) Inbound Liquidity**: LSPs (such as Voltage, Breez LSP, or Blockstream Greenlight) automatically open inbound channels to your node the moment a customer attempts to pay a deposit invoice.
* **Zero Capital Lockup**: You do not lock up funds in advance. Channel leased fees are deducted dynamically or passed through seamlessly.

### Tier 3: Autonomous Channel Rebalancing (Scale Stage)
As transaction volume grows, the 1% platform fee accumulated in Account `4000` will fund dedicated node channels, transitioning the platform smoothly to a self-sustaining node architecture.

---

## 4. Operational Checklist for Zero-Capital Launch

- [x] **Open-Source Codebase**: License code under **MIT** to establish open auditability and trust.
- [ ] **Configure Payment Adapter**: Set `LIGHTNING_PROVIDER` in `.env` to your gateway provider or LSP API endpoint.
- [ ] **Deploy Core Backend & Frontend**: Host HavenPay API on low-cost cloud infrastructure (e.g. Docker / Kubernetes).
- [ ] **Test Full Reserve Flow**: Run `./scripts/init-db.sh` and execute `tests/verification/event_replay_verification.rs` to verify that 1% fee accounting posts automatically upon mint quotes.
- [ ] **Launch & Collect Fees**: As users deposit sats to mint Ecash or remit funds, your 1% fee accrues in Account `4000` risk-free.

---

## 5. Security & Risk Controls

* **Zero Fractional Reserve**: The system enforces `Ecash Token Liabilities <= Lightning Liquidity` at all times.
* **Solvency Alerting**: Prometheus alerts (`LedgerUnbalancedCritical`) trigger immediately if token liabilities exceed backing reserves.
* **Atomic Idempotency**: All mint/melt requests use composite SHA-256 request signatures ([ADR 0004](file:///c:/Users/Diamond/.antigravity/havenpay-architecture-package/havenpay/docs/architecture/adr/0004-idempotency-middleware.md)) to prevent double-minting or double-spending.
