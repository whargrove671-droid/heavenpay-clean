# HavenPay Property-Based Testing Suite (`tests/property`)

Comprehensive property-based testing suites powered by [`proptest`](https://crates.io/crates/proptest) (executing $\ge 1000$ randomized fuzz permutations per property test case) to prove system invariants across core domains.

---

## Workspace Property Test Coverage Matrix

| Domain / Crate | Test Suite File | Properties Verified |
| :--- | :--- | :--- |
| **`havenpay-ledger` (Stateful)** | [`stateful_model_tests.rs`](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/backend/ledger/tests/stateful_model_tests.rs) | • **Flagship Invariant**: HavenPay financial state $==$ Independent Reference Model Oracle state across randomized multi-step sequences (`Account` $\to$ `Deposit` $\to$ `Reserve` $\to$ `Complete` $\to$ `Fail` $\to$ `Reverse` $\to$ `Replay`)<br>• Concurrent / Interleaved payment reservation & resolution race invariance<br>• Crash & Replay observational equivalence ($\text{State}_{\text{recovered}} == \text{State}_{\text{live}}$)<br>• Intermediate global zero-sum double entry conservation ($\sum \text{debits} == \sum \text{credits}$) |
| **`havenpay-ledger` (Fault Injection)** | [`fault_injection_tests.rs`](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/backend/ledger/tests/fault_injection_tests.rs) | • **Flagship Invariant**: $\text{Ledger}_{\text{before}} + \sum \text{Legitimate Ops} = \text{Ledger}_{\text{after}}$ across DB rollbacks, provider timeouts, & mid-flight SIGKILL crashes<br>• Network partition & ambiguous provider timeout idempotent retry<br>• Cascading database transaction rollback consistency across cold rebuild |
| **`havenpay-api` (Protocol Fuzzing)** | [`hostile_protocol_fuzzing_tests.rs`](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/backend/api/tests/hostile_protocol_fuzzing_tests.rs) | • Temporal & session attack rejection (expired/revoked session $\implies \Delta\text{Ledger} = 0$)<br>• Malformed / deeply nested JSON payload stress fuzzing & safe rejection<br>• Provider webhook signature forgery & unmapped event binding protection<br>• Rate-limit burst flood resilience (hostile traffic flood cannot block legitimate payments) |
| **`havenpay-payments` (Hostile Boundary)** | [`hostile_identity_confusion_tests.rs`](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/backend/payments/tests/hostile_identity_confusion_tests.rs) | • **Flagship Invariant**: Cross-account attacks (User A $\to$ User B resource) produce $\Delta\text{Ledger}(B) = 0$, $\Delta\text{Ledger}(A) = 0$, authorization rejection & security audit log emission<br>• Idempotency key cross-account hijack prevention<br>• Invoice settlement isolation (no cross-account credit diversion)<br>• Malicious numerical abuse & zero mutation guarantee ($\Delta = 0$) |
| **`havenpay-payments`** | [`payment_property_tests.rs`](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/backend/payments/tests/payment_property_tests.rs) | • Lightning millisatoshi-to-satoshi unit decomposition $((\text{msat}/1000)\times 1000 + (\text{msat}\% 1000) == \text{msat})$<br>• Round-trip monetary conservation ($\text{msat} \to \text{sat} \to \text{msat}$ preserves exact value or strictly documented remainder)<br>• Boundary value monetary transitions ($0, 1, 999, 1000, 1001, \text{MAX}$)<br>• Integer-limit fee arithmetic & overflow protection<br>• Outgoing settlement additive cost consistency<br>• Invoice & Outbound payment initial state invariants<br>• InvoiceStatus string serialization bijective roundtrip |
| **`havenpay-identity`** | [`identity_property_tests.rs`](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/backend/identity/tests/identity_property_tests.rs) | • Role::Admin permission subsumption ($P(\text{Admin}) \supseteq P(\text{User})$)<br>• RBAC permission lattice monotonicity ($P(A) \subseteq P(A \cup B)$)<br>• Authorization monotonicity does NOT imply transaction authority (Role $\to$ Permission $\to$ Resource Auth $\to$ Policy $\to$ Approval)<br>• RBAC permission idempotency ($P(\{r, r\}) == P(\{r\})$)<br>• Empty role zero-privilege principle ($P(\emptyset) == \emptyset$)<br>• User lifecycle state transitions (`Pending` $\to$ `Active`, single activation guarantee)<br>• Session validity threshold & revocation boundary invariants |
| **`havenpay-common`** | [`common_property_tests.rs`](file:///c:/Users/Diamond/.antigravity/heavenpay-clean/havenpay/backend/common/tests/common_property_tests.rs) | • API ErrorCode HTTP status bounds ($400 \le \text{status} \le 599$)<br>• ErrorCode serde bijective serialization roundtrip<br>• Domain Event metadata lineage & causation preservation<br>• IdempotencyRecord payload & cache header integrity preservation |

---

## Running Property Tests

To execute all property test suites across the workspace:

```bash
cd havenpay/backend
cargo test --test "*property_tests"
```
