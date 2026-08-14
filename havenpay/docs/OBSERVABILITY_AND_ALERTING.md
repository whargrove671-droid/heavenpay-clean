# HavenPay Production Observability, Metrics & Alerting Framework

**Version:** 1.0.0  
**Status:** Canonical SRE Standard  
**Target Audience:** Site Reliability Engineers (SRE), Platform Operations, Security Operations Center (SOC)

---

## 1. Observability Architecture Overview

HavenPay implements comprehensive, multi-layered telemetry based on the **OpenTelemetry standard** to provide instant visibility into financial integrity, payment state machines, infrastructure health, and security boundaries.

```
       ┌─────────────────────────────────────────────────────────────┐
       │                 HavenPay Production Telemetry               │
       ├─────────────────┬───────────────────┬───────────────────────┤
       │ Metrics         │ Structured Logs   │ Distributed Traces    │
       │ (Prometheus)    │ (JSON / Stdout)   │ (OpenTelemetry / OTLP)│
       └────────┬────────┴─────────┬─────────┴───────────┬───────────┘
                │                  │                     │
                ▼                  ▼                     ▼
       ┌─────────────────┐┌─────────────────┐┌───────────────────────┐
       │ Grafana / Alert ││ Datadog / Vector││ Jaeger / Tempo        │
       │ Manager         ││ Log Ingestion   ││ Distributed Tracing   │
       └─────────────────┘└─────────────────┘└───────────────────────┘
```

---

## 2. Service Level Indicators (SLIs) & Key Prometheus Metrics

### 2.1 Financial & Invariant Metrics

| Metric Name | Type | Description | Target / Normal Range |
|-------------|------|-------------|-----------------------|
| `havenpay_ledger_variance_sats` | `Gauge` | Double-entry accounting variance ($\text{Assets} - (\text{Liabilities} + \text{Reserved} + \text{Revenue})$) | **Strictly 0** |
| `havenpay_ledger_journal_entries_total` | `Counter` | Total atomic double-entry journal entries posted | Monotonically increasing |
| `havenpay_payments_stuck_pending` | `Gauge` | Number of outbound payments remaining in Pending state $> 10\text{ minutes}$ | `0` |
| `havenpay_dead_letter_queue_size` | `Gauge` | Unprocessed webhook payloads in dead-letter table | `0` |
| `havenpay_outbox_publisher_lag_seconds` | `Gauge` | Latency between journal entry commit and event outbox publication | $< 0.1\text{ s}$ ($p_{95}$) |

### 2.2 Security Boundary & Webhook Metrics

| Metric Name | Type | Description | Alert Condition |
|-------------|------|-------------|-----------------|
| `havenpay_webhook_signature_failures_total` | `Counter` | Inbound webhooks with invalid HMAC-SHA256 signatures | $> 5\text{ / min}$ |
| `havenpay_webhook_timestamp_rejections_total` | `Counter` | Webhooks outside $\pm 300\text{s}$ tolerance window | $> 2\text{ / min}$ |
| `havenpay_webhook_unmapped_hash_total` | `Counter` | Webhook attempting to settle unregistered invoice hash | $> 0\text{ / min}$ |
| `havenpay_rate_limit_rejections_total` | `Counter` | HTTP requests rejected with `429 Too Many Requests` | Spikes $> 50\text{ / min}$ |

---

## 3. Production Alerting Matrix (P1 & P2 Rules)

```
┌───────────────────────────────────────────────────────────────────────────────────────────┐
│                               Production Alerting Rules                                   │
├─────────┬──────────────────────────────────┬───────────────────────┬──────────────────────┤
│ Severity│ Alert Rule                       │ Trigger Condition     │ Response Action      │
├─────────┼──────────────────────────────────┼───────────────────────┼──────────────────────┤
│ **P1**  │ `LedgerSolvencyVarianceDetected` │ `variance != 0`       │ Page SRE + Freeze Out│
│ **P1**  │ `DeadLetterQueueNotEmpty`        │ `dlq_size > 0`        │ Page SRE + Investigate│
│ **P1**  │ `DatabasePoolExhaustion`         │ `active_conns == max` │ Page SRE + Scale Pool│
│ **P2**  │ `PaymentStuckInPending`          │ `stuck_pending > 0`   │ Notify Support/LSP   │
│ **P2**  │ `WebhookSecurityAttackSpike`     │ `sig_failures > 5/min`│ Notify SOC / IP Block│
│ **P2**  │ `APIHighErrorRate5xx`            │ `5xx_rate > 1%`       │ SRE Slack Alert      │
└─────────┴──────────────────────────────────┴───────────────────────┴──────────────────────┘
```

### 3.1 Prometheus Alert Rule Definition Example

```yaml
groups:
  - name: havenpay_financial_integrity
    rules:
      - alert: LedgerSolvencyVarianceDetected
        expr: havenpay_ledger_variance_sats != 0
        for: 0m
        labels:
          severity: critical
          priority: P1
        annotations:
          summary: "CRITICAL: Double-entry ledger solvency variance detected!"
          description: "Ledger variance is {{ $value }} sats. Immediate financial investigation required."

      - alert: DeadLetterQueueNotEmpty
        expr: havenpay_dead_letter_queue_size > 0
        for: 1m
        labels:
          severity: critical
          priority: P1
        annotations:
          summary: "Unprocessed financial events detected in Dead-Letter Queue"
          description: "{{ $value }} webhook payloads failed processing and require manual review."
```

---

## 4. Structured Log Telemetry Schema

All backend components emit structured JSON logs with correlation IDs:

```json
{
  "timestamp": "2026-08-14T16:00:00.123Z",
  "level": "INFO",
  "target": "havenpay_payments::service::payment_service",
  "message": "payment_settled",
  "trace_id": "4bf92f3577b34da6a3ce929d0e0e4736",
  "span_id": "00f067aa0ba902b7",
  "user_id": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
  "payment_id": "550e8400-e29b-41d4-a716-446655440000",
  "amount_sat": 100000,
  "fee_sat": 1000,
  "duration_ms": 14.2
}
```

### Data Sanitization Invariant
Sensitive fields are **strictly prohibited** from logs and traces:
- Plaintext Passkey credentials and WebAuthn challenges.
- Database passwords and internal connection strings.
- Bearer session token strings (only SHA-256 token hashes are permitted).
