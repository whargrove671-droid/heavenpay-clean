// Copyright (c) 2026 HavenPay Technologies Limited

use havenpay_payments::{
    domain::{invoice::Invoice, payment::Payment},
    provider::MockLightningProvider,
    repository::{invoice_repo::InvoiceRepository, payment_repo::PaymentRepository},
    PaymentService,
};
use std::sync::Arc;
use uuid::Uuid;

// Mock memory repositories for testing
#[derive(Default)]
struct MemoryInvoiceRepo {
    invoices: std::sync::Mutex<Vec<Invoice>>,
}

#[async_trait::async_trait]
impl InvoiceRepository for MemoryInvoiceRepo {
    async fn create(
        &self,
        invoice: &Invoice,
    ) -> Result<(), havenpay_payments::repository::invoice_repo::PaymentRepositoryError> {
        self.invoices.lock().unwrap().push(invoice.clone());
        Ok(())
    }

    async fn find_by_hash(
        &self,
        payment_hash: &str,
    ) -> Result<Invoice, havenpay_payments::repository::invoice_repo::PaymentRepositoryError> {
        let list = self.invoices.lock().unwrap();
        list.iter()
            .find(|i| i.payment_hash == payment_hash)
            .cloned()
            .ok_or(havenpay_payments::repository::invoice_repo::PaymentRepositoryError::NotFound)
    }

    async fn mark_settled(
        &self,
        payment_hash: &str,
    ) -> Result<Invoice, havenpay_payments::repository::invoice_repo::PaymentRepositoryError> {
        let mut list = self.invoices.lock().unwrap();
        if let Some(inv) = list.iter_mut().find(|i| i.payment_hash == payment_hash) {
            inv.status = havenpay_payments::InvoiceStatus::Settled;
            inv.settled_at = Some(chrono::Utc::now());
            Ok(inv.clone())
        } else {
            Err(havenpay_payments::repository::invoice_repo::PaymentRepositoryError::NotFound)
        }
    }

    async fn list_for_user(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<Invoice>, havenpay_payments::repository::invoice_repo::PaymentRepositoryError>
    {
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
    payments: std::sync::Mutex<Vec<Payment>>,
}

#[async_trait::async_trait]
impl PaymentRepository for MemoryPaymentRepo {
    async fn create(
        &self,
        payment: &Payment,
    ) -> Result<(), havenpay_payments::repository::invoice_repo::PaymentRepositoryError> {
        self.payments.lock().unwrap().push(payment.clone());
        Ok(())
    }

    async fn find_by_idempotency_key(
        &self,
        idempotency_key: Uuid,
    ) -> Result<Option<Payment>, havenpay_payments::repository::invoice_repo::PaymentRepositoryError>
    {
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
    ) -> Result<(), havenpay_payments::repository::invoice_repo::PaymentRepositoryError> {
        let mut list = self.payments.lock().unwrap();
        if let Some(p) = list.iter_mut().find(|p| p.id == id) {
            p.status = havenpay_payments::PaymentStatus::Succeeded;
            p.preimage = Some(preimage.to_string());
            p.fee_msat = fee_msat;
            Ok(())
        } else {
            Err(havenpay_payments::repository::invoice_repo::PaymentRepositoryError::NotFound)
        }
    }

    async fn mark_failed(
        &self,
        id: havenpay_payments::PaymentId,
        reason: &str,
    ) -> Result<(), havenpay_payments::repository::invoice_repo::PaymentRepositoryError> {
        let mut list = self.payments.lock().unwrap();
        if let Some(p) = list.iter_mut().find(|p| p.id == id) {
            p.status = havenpay_payments::PaymentStatus::Failed;
            p.failure_reason = Some(reason.to_string());
            Ok(())
        } else {
            Err(havenpay_payments::repository::invoice_repo::PaymentRepositoryError::NotFound)
        }
    }

    async fn list_for_user(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<Payment>, havenpay_payments::repository::invoice_repo::PaymentRepositoryError>
    {
        let list = self.payments.lock().unwrap();
        Ok(list
            .iter()
            .filter(|p| p.user_id == user_id)
            .cloned()
            .collect())
    }
}

#[tokio::test]
async fn test_create_and_settle_invoice() {
    let provider = Arc::new(MockLightningProvider::new());
    let invoice_repo = Arc::new(MemoryInvoiceRepo::default());
    let payment_repo = Arc::new(MemoryPaymentRepo::default());

    let service = PaymentService::new(provider, invoice_repo.clone(), payment_repo);

    let user_id = Uuid::new_v4();
    let invoice = service
        .create_deposit_invoice(user_id, 100_000_000, "100k sat deposit".to_string(), 3600)
        .await
        .expect("create invoice failed");

    assert_eq!(invoice.amount_msat, 100_000_000);
    assert_eq!(invoice.status, havenpay_payments::InvoiceStatus::Pending);

    // Process settlement
    service
        .process_settlement(&invoice.payment_hash)
        .await
        .expect("settlement failed");

    let settled = service
        .get_invoice(&invoice.payment_hash)
        .await
        .expect("get invoice failed");
    assert_eq!(settled.status, havenpay_payments::InvoiceStatus::Settled);
}

#[tokio::test]
async fn test_send_outbound_payment() {
    let provider = Arc::new(MockLightningProvider::new());
    let invoice_repo = Arc::new(MemoryInvoiceRepo::default());
    let payment_repo = Arc::new(MemoryPaymentRepo::default());

    let service = PaymentService::new(provider, invoice_repo, payment_repo);

    let user_id = Uuid::new_v4();
    let idempotency_key = Uuid::new_v4();

    let payment = service
        .send_payment(
            user_id,
            "lnbc100u1p123456".to_string(),
            10_000_000,
            idempotency_key,
        )
        .await
        .expect("send payment failed");

    assert_eq!(payment.status, havenpay_payments::PaymentStatus::Succeeded);
    assert!(payment.preimage.is_some());

    // Idempotent replay returns same payment
    let replayed = service
        .send_payment(
            user_id,
            "lnbc100u1p123456".to_string(),
            10_000_000,
            idempotency_key,
        )
        .await
        .expect("replay payment failed");

    assert_eq!(payment.id, replayed.id);
}

#[tokio::test]
async fn test_outbound_payment_idempotency_cross_user_rejection() {
    let provider = Arc::new(MockLightningProvider::new());
    let invoice_repo = Arc::new(MemoryInvoiceRepo::default());
    let payment_repo = Arc::new(MemoryPaymentRepo::default());

    let service = PaymentService::new(provider, invoice_repo, payment_repo);

    let user_1 = Uuid::new_v4();
    let user_2 = Uuid::new_v4();
    let idempotency_key = Uuid::new_v4();

    // 1. User 1 initiates outbound payment successfully
    let payment_1 = service
        .send_payment(
            user_1,
            "lnbc100u1p123456".to_string(),
            10_000_000,
            idempotency_key,
        )
        .await
        .expect("user 1 send payment should succeed");

    assert_eq!(payment_1.status, havenpay_payments::PaymentStatus::Succeeded);

    // 2. User 2 attempts to reuse user 1's idempotency key
    let result_2 = service
        .send_payment(
            user_2,
            "lnbc100u1p123456".to_string(),
            10_000_000,
            idempotency_key,
        )
        .await;

    match result_2 {
        Err(havenpay_payments::service::payment_service::PaymentServiceError::Conflict(msg)) => {
            assert!(
                msg.contains("belongs to a different user"),
                "Expected conflict message to state key belongs to a different user, got: {}",
                msg
            );
        }
        other => panic!("Expected PaymentServiceError::Conflict, got: {:?}", other),
    }
}

#[tokio::test]
async fn test_micropayment_sub_100_sats_settlement_succeeds() {
    let provider = Arc::new(MockLightningProvider::new());
    let invoice_repo = Arc::new(MemoryInvoiceRepo::default());
    let payment_repo = Arc::new(MemoryPaymentRepo::default());

    let service = PaymentService::new(provider, invoice_repo.clone(), payment_repo);

    let user_id = Uuid::new_v4();
    // 50 satoshis = 50,000 msat (fee is 0 sats since 50 / 100 == 0)
    let invoice = service
        .create_deposit_invoice(user_id, 50_000, "50 sat micropayment".to_string(), 3600)
        .await
        .expect("create invoice failed");

    assert_eq!(invoice.amount_msat, 50_000);
    assert_eq!(invoice.status, havenpay_payments::InvoiceStatus::Pending);

    // Process settlement should succeed smoothly without zero-value fee error
    service
        .process_settlement(&invoice.payment_hash)
        .await
        .expect("micropayment settlement must succeed");

    let settled = service
        .get_invoice(&invoice.payment_hash)
        .await
        .expect("get invoice failed");
    assert_eq!(settled.status, havenpay_payments::InvoiceStatus::Settled);
}

#[tokio::test]
async fn test_reject_invalid_monetary_bounds() {
    let provider = Arc::new(MockLightningProvider::new());
    let invoice_repo = Arc::new(MemoryInvoiceRepo::default());
    let payment_repo = Arc::new(MemoryPaymentRepo::default());

    let service = PaymentService::new(provider, invoice_repo, payment_repo);
    let user_id = Uuid::new_v4();

    // Less than 1000 msat (0 satoshis) must be rejected
    let res_inv = service
        .create_deposit_invoice(user_id, 500, "zero sat invoice".to_string(), 3600)
        .await;
    assert!(res_inv.is_err(), "invoice < 1000 msat must be rejected");

    let res_pay = service
        .send_payment(
            user_id,
            "lnbc100u1p123456".to_string(),
            500,
            Uuid::new_v4(),
        )
        .await;
    assert!(res_pay.is_err(), "payment < 1000 msat must be rejected");
}
