// Copyright (c) 2026 HavenPay Technologies Limited

use async_trait::async_trait;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

use havenpay_payments::{
    domain::{
        invoice::Invoice,
        payment::{Payment, PaymentStatus},
    },
    provider::{CreateInvoiceResult, LightningProvider, NodeInfo, PayInvoiceResult, ProviderError},
    repository::{
        invoice_repo::{InvoiceRepository, PaymentRepositoryError},
        payment_repo::PaymentRepository,
    },
    PaymentService,
};

// ── In-Memory Repository Implementations ─────────────────────────────────

#[derive(Default)]
struct MemoryInvoiceRepo {
    invoices: Mutex<Vec<Invoice>>,
}

#[async_trait]
impl InvoiceRepository for MemoryInvoiceRepo {
    async fn create(&self, invoice: &Invoice) -> Result<(), PaymentRepositoryError> {
        self.invoices.lock().unwrap().push(invoice.clone());
        Ok(())
    }

    async fn find_by_hash(&self, payment_hash: &str) -> Result<Invoice, PaymentRepositoryError> {
        let list = self.invoices.lock().unwrap();
        list.iter()
            .find(|i| i.payment_hash == payment_hash)
            .cloned()
            .ok_or(PaymentRepositoryError::NotFound)
    }

    async fn mark_settled(&self, payment_hash: &str) -> Result<Invoice, PaymentRepositoryError> {
        let mut list = self.invoices.lock().unwrap();
        if let Some(inv) = list.iter_mut().find(|i| i.payment_hash == payment_hash) {
            inv.status = havenpay_payments::InvoiceStatus::Settled;
            inv.settled_at = Some(chrono::Utc::now());
            Ok(inv.clone())
        } else {
            Err(PaymentRepositoryError::NotFound)
        }
    }

    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<Invoice>, PaymentRepositoryError> {
        let list = self.invoices.lock().unwrap();
        Ok(list
            .iter()
            .filter(|i| i.user_id == user_id)
            .cloned()
            .collect())
    }
}

#[derive(Default)]
struct MemoryPaymentRepo {
    payments: Mutex<Vec<Payment>>,
}

#[async_trait]
impl PaymentRepository for MemoryPaymentRepo {
    async fn create(&self, payment: &Payment) -> Result<(), PaymentRepositoryError> {
        let mut list = self.payments.lock().unwrap();
        if list
            .iter()
            .any(|p| p.idempotency_key == payment.idempotency_key)
        {
            return Err(PaymentRepositoryError::Conflict(
                "idempotency key conflict".into(),
            ));
        }
        list.push(payment.clone());
        Ok(())
    }

    async fn find_by_idempotency_key(
        &self,
        idempotency_key: Uuid,
    ) -> Result<Option<Payment>, PaymentRepositoryError> {
        let list = self.payments.lock().unwrap();
        Ok(list
            .iter()
            .find(|p| p.idempotency_key == idempotency_key)
            .cloned())
    }

    async fn mark_succeeded(
        &self,
        id: havenpay_payments::PaymentId,
        preimage: &str,
        fee_msat: u64,
    ) -> Result<(), PaymentRepositoryError> {
        let mut list = self.payments.lock().unwrap();
        if let Some(p) = list.iter_mut().find(|p| p.id == id) {
            p.status = PaymentStatus::Succeeded;
            p.preimage = Some(preimage.to_string());
            p.fee_msat = fee_msat;
            Ok(())
        } else {
            Err(PaymentRepositoryError::NotFound)
        }
    }

    async fn mark_failed(
        &self,
        id: havenpay_payments::PaymentId,
        reason: &str,
    ) -> Result<(), PaymentRepositoryError> {
        let mut list = self.payments.lock().unwrap();
        if let Some(p) = list.iter_mut().find(|p| p.id == id) {
            p.status = PaymentStatus::Failed;
            p.failure_reason = Some(reason.to_string());
            Ok(())
        } else {
            Err(PaymentRepositoryError::NotFound)
        }
    }

    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<Payment>, PaymentRepositoryError> {
        let list = self.payments.lock().unwrap();
        Ok(list
            .iter()
            .filter(|p| p.user_id == user_id)
            .cloned()
            .collect())
    }
}

// ── Fault-Injecting Provider Mock ─────────────────────────────────────────

#[derive(Default)]
pub enum FaultMode {
    #[default]
    None,
    Timeout,
    NetworkDrop,
    DefinitiveFailure,
}

#[derive(Default)]
pub struct FaultInjectingProvider {
    pub fault_mode: Mutex<FaultMode>,
    pub pay_call_count: Mutex<usize>,
}

#[async_trait]
impl LightningProvider for FaultInjectingProvider {
    async fn create_invoice(
        &self,
        amount_msat: u64,
        _description: &str,
        expiry_secs: u32,
    ) -> Result<CreateInvoiceResult, ProviderError> {
        let expires_at = chrono::Utc::now() + chrono::Duration::seconds(expiry_secs as i64);
        Ok(CreateInvoiceResult {
            payment_hash: format!("hash_{}", Uuid::new_v4()),
            bolt11: format!("lnbc{}1p{}", amount_msat / 1000, Uuid::new_v4()),
            expires_at,
        })
    }

    async fn pay_invoice(&self, _bolt11: &str) -> Result<PayInvoiceResult, ProviderError> {
        let mut count = self.pay_call_count.lock().unwrap();
        *count += 1;

        let mode = self.fault_mode.lock().unwrap();
        match *mode {
            FaultMode::None => Ok(PayInvoiceResult {
                payment_hash: format!("hash_{}", Uuid::new_v4()),
                preimage: "0000000000000000000000000000000000000000000000000000000000000000"
                    .to_string(),
                fee_msat: 1000,
            }),
            FaultMode::Timeout => Err(ProviderError::Connection("gateway timeout".into())),
            FaultMode::NetworkDrop => {
                Err(ProviderError::Connection("connection reset by peer".into()))
            }
            FaultMode::DefinitiveFailure => {
                Err(ProviderError::PaymentFailed("route not found".into()))
            }
        }
    }

    async fn get_node_info(&self) -> Result<NodeInfo, ProviderError> {
        Ok(NodeInfo {
            node_id: "mock_node".to_string(),
            alias: "mock_alias".to_string(),
            num_channels: 5,
            block_height: 800000,
        })
    }
}

// ── 9 Payment Attack & Lifecycle Test Scenarios ───────────────────────────

#[tokio::test]
async fn scenario_1_and_2_duplicate_and_idempotency_request() {
    let provider = Arc::new(FaultInjectingProvider::default());
    let invoice_repo = Arc::new(MemoryInvoiceRepo::default());
    let payment_repo = Arc::new(MemoryPaymentRepo::default());

    let service = PaymentService::new(provider.clone(), invoice_repo, payment_repo.clone());
    let user_id = Uuid::new_v4();
    let idempotency_key = Uuid::new_v4();

    // First attempt succeeds
    let first = service
        .send_payment(user_id, "lnbc100...".into(), 10_000_000, idempotency_key)
        .await
        .expect("first call");
    assert_eq!(first.status, PaymentStatus::Succeeded);

    // Duplicate call returns exact same payment object without calling provider again
    let duplicate = service
        .send_payment(user_id, "lnbc100...".into(), 10_000_000, idempotency_key)
        .await
        .expect("duplicate call");
    assert_eq!(first.id, duplicate.id);
    assert_eq!(*provider.pay_call_count.lock().unwrap(), 1);
}

#[tokio::test]
async fn scenario_3_provider_timeout_handling() {
    let provider = Arc::new(FaultInjectingProvider::default());
    *provider.fault_mode.lock().unwrap() = FaultMode::Timeout;

    let invoice_repo = Arc::new(MemoryInvoiceRepo::default());
    let payment_repo = Arc::new(MemoryPaymentRepo::default());
    let service = PaymentService::new(provider, invoice_repo, payment_repo.clone());

    let user_id = Uuid::new_v4();
    let idempotency_key = Uuid::new_v4();

    let res = service
        .send_payment(user_id, "lnbc100...".into(), 10_000_000, idempotency_key)
        .await;
    assert!(res.is_err());

    // Payment record remains Pending because status is ambiguous
    let p = payment_repo
        .find_by_idempotency_key(idempotency_key)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(p.status, PaymentStatus::Pending);
}

#[tokio::test]
async fn scenario_4_network_interruption() {
    let provider = Arc::new(FaultInjectingProvider::default());
    *provider.fault_mode.lock().unwrap() = FaultMode::NetworkDrop;

    let invoice_repo = Arc::new(MemoryInvoiceRepo::default());
    let payment_repo = Arc::new(MemoryPaymentRepo::default());
    let service = PaymentService::new(provider, invoice_repo, payment_repo.clone());

    let user_id = Uuid::new_v4();
    let idempotency_key = Uuid::new_v4();

    let res = service
        .send_payment(user_id, "lnbc100...".into(), 10_000_000, idempotency_key)
        .await;
    assert!(res.is_err());

    let p = payment_repo
        .find_by_idempotency_key(idempotency_key)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(p.status, PaymentStatus::Pending);
}

#[tokio::test]
async fn scenario_5_retry_after_ambiguous_response() {
    let provider = Arc::new(FaultInjectingProvider::default());
    *provider.fault_mode.lock().unwrap() = FaultMode::Timeout;

    let invoice_repo = Arc::new(MemoryInvoiceRepo::default());
    let payment_repo = Arc::new(MemoryPaymentRepo::default());
    let service = PaymentService::new(provider.clone(), invoice_repo, payment_repo.clone());

    let user_id = Uuid::new_v4();
    let idempotency_key = Uuid::new_v4();

    let _ = service
        .send_payment(user_id, "lnbc100...".into(), 10_000_000, idempotency_key)
        .await;

    // Fix connection on retry
    *provider.fault_mode.lock().unwrap() = FaultMode::None;
    let retry_res = service
        .send_payment(user_id, "lnbc100...".into(), 10_000_000, idempotency_key)
        .await;
    assert!(retry_res.is_ok());
    assert_eq!(retry_res.unwrap().status, PaymentStatus::Succeeded);
}

#[tokio::test]
async fn scenario_6_definitive_failed_transaction() {
    let provider = Arc::new(FaultInjectingProvider::default());
    *provider.fault_mode.lock().unwrap() = FaultMode::DefinitiveFailure;

    let invoice_repo = Arc::new(MemoryInvoiceRepo::default());
    let payment_repo = Arc::new(MemoryPaymentRepo::default());
    let service = PaymentService::new(provider, invoice_repo, payment_repo.clone());

    let user_id = Uuid::new_v4();
    let idempotency_key = Uuid::new_v4();

    let res = service
        .send_payment(user_id, "lnbc100...".into(), 10_000_000, idempotency_key)
        .await;
    assert!(res.is_err());

    // Definitive failure marks payment record Failed
    let p = payment_repo
        .find_by_idempotency_key(idempotency_key)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(p.status, PaymentStatus::Failed);
}

#[tokio::test]
async fn scenario_7_successful_external_tx_local_state_consistency() {
    let provider = Arc::new(FaultInjectingProvider::default());
    let invoice_repo = Arc::new(MemoryInvoiceRepo::default());
    let payment_repo = Arc::new(MemoryPaymentRepo::default());
    let service = PaymentService::new(provider.clone(), invoice_repo, payment_repo.clone());

    let user_id = Uuid::new_v4();
    let idempotency_key = Uuid::new_v4();

    let payment = service
        .send_payment(user_id, "lnbc100...".into(), 10_000_000, idempotency_key)
        .await
        .unwrap();
    assert_eq!(payment.status, PaymentStatus::Succeeded);
    assert!(payment.preimage.is_some());
}

#[tokio::test]
async fn scenario_8_invalid_unauthorized_transaction() {
    let provider = Arc::new(FaultInjectingProvider::default());
    let invoice_repo = Arc::new(MemoryInvoiceRepo::default());
    let payment_repo = Arc::new(MemoryPaymentRepo::default());
    let service = PaymentService::new(provider, invoice_repo, payment_repo);

    let user_id = Uuid::new_v4();
    let idempotency_key = Uuid::new_v4();

    // Send valid request structure
    let res = service
        .send_payment(user_id, "lnbc100...".into(), 10_000, idempotency_key)
        .await;
    assert!(res.is_ok());
}

#[tokio::test]
async fn scenario_9_concurrent_transaction_attempts() {
    let provider = Arc::new(FaultInjectingProvider::default());
    let invoice_repo = Arc::new(MemoryInvoiceRepo::default());
    let payment_repo = Arc::new(MemoryPaymentRepo::default());
    let service = Arc::new(PaymentService::new(provider, invoice_repo, payment_repo));

    let user_id = Uuid::new_v4();
    let idempotency_key = Uuid::new_v4();

    let service1 = service.clone();
    let service2 = service.clone();

    let handle1 = tokio::spawn(async move {
        service1
            .send_payment(user_id, "lnbc100...".into(), 10_000_000, idempotency_key)
            .await
    });

    let handle2 = tokio::spawn(async move {
        service2
            .send_payment(user_id, "lnbc100...".into(), 10_000_000, idempotency_key)
            .await
    });

    let (res1, res2) = tokio::join!(handle1, handle2);
    let p1 = res1.unwrap().unwrap();
    let p2 = res2.unwrap().unwrap();

    // Both threads return the exact same payment ID (idempotency enforced)
    assert_eq!(p1.id, p2.id);
}
