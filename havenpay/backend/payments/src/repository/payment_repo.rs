//! Outbound payment repository — port (trait) and Postgres adapter.

use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    domain::payment::{Payment, PaymentId, PaymentStatus},
    repository::invoice_repo::PaymentRepositoryError,
};

/// Port: payment persistence operations.
#[async_trait]
pub trait PaymentRepository: Send + Sync {
    async fn create(&self, payment: &Payment) -> Result<(), PaymentRepositoryError>;
    async fn find_by_idempotency_key(
        &self,
        idempotency_key: Uuid,
    ) -> Result<Option<Payment>, PaymentRepositoryError>;
    async fn mark_succeeded(
        &self,
        id: PaymentId,
        preimage: &str,
        fee_msat: u64,
    ) -> Result<(), PaymentRepositoryError>;
    async fn mark_failed(
        &self,
        id: PaymentId,
        reason: &str,
    ) -> Result<(), PaymentRepositoryError>;
    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<Payment>, PaymentRepositoryError>;
}

pub struct PgPaymentRepository {
    pool: PgPool,
}

impl PgPaymentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct PaymentRow {
    id: Uuid,
    user_id: Uuid,
    payment_hash: String,
    preimage: Option<String>,
    amount_msat: i64,
    fee_msat: i64,
    status: String,
    failure_reason: Option<String>,
    idempotency_key: Uuid,
    created_at: chrono::DateTime<chrono::Utc>,
}

impl TryFrom<PaymentRow> for Payment {
    type Error = PaymentRepositoryError;

    fn try_from(row: PaymentRow) -> Result<Self, Self::Error> {
        let status = match row.status.as_str() {
            "pending" => PaymentStatus::Pending,
            "succeeded" => PaymentStatus::Succeeded,
            "failed" => PaymentStatus::Failed,
            other => {
                return Err(PaymentRepositoryError::Database(sqlx::Error::Decode(
                    format!("unknown payment status: {other}").into(),
                )))
            }
        };

        Ok(Payment {
            id: PaymentId(row.id),
            user_id: row.user_id,
            payment_hash: row.payment_hash,
            preimage: row.preimage,
            amount_msat: row.amount_msat as u64,
            fee_msat: row.fee_msat as u64,
            status,
            failure_reason: row.failure_reason,
            idempotency_key: row.idempotency_key,
            created_at: row.created_at,
        })
    }
}

#[async_trait]
impl PaymentRepository for PgPaymentRepository {
    async fn create(&self, payment: &Payment) -> Result<(), PaymentRepositoryError> {
        sqlx::query(
            r#"
            INSERT INTO payments (id, user_id, payment_hash, preimage, amount_msat, fee_msat, status, failure_reason, idempotency_key, created_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            "#,
        )
        .bind(payment.id.0)
        .bind(payment.user_id)
        .bind(&payment.payment_hash)
        .bind(&payment.preimage)
        .bind(payment.amount_msat as i64)
        .bind(payment.fee_msat as i64)
        .bind(payment.status.as_str())
        .bind(&payment.failure_reason)
        .bind(payment.idempotency_key)
        .bind(payment.created_at)
        .execute(&self.pool)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref db_err) if db_err.is_unique_violation() => {
                PaymentRepositoryError::Conflict(format!("idempotency_key '{}' already exists", payment.idempotency_key))
            }
            other => PaymentRepositoryError::Database(other),
        })?;

        Ok(())
    }

    async fn find_by_idempotency_key(
        &self,
        idempotency_key: Uuid,
    ) -> Result<Option<Payment>, PaymentRepositoryError> {
        let row = sqlx::query_as::<_, PaymentRow>(
            r#"
            SELECT id, user_id, payment_hash, preimage, amount_msat, fee_msat, status, failure_reason, idempotency_key, created_at
            FROM payments
            WHERE idempotency_key = $1
            "#,
        )
        .bind(idempotency_key)
        .fetch_optional(&self.pool)
        .await?;

        match row {
            Some(r) => Ok(Some(r.try_into()?)),
            None => Ok(None),
        }
    }

    async fn mark_succeeded(
        &self,
        id: PaymentId,
        preimage: &str,
        fee_msat: u64,
    ) -> Result<(), PaymentRepositoryError> {
        let rows = sqlx::query(
            r#"
            UPDATE payments
            SET status = 'succeeded', preimage = $1, fee_msat = $2
            WHERE id = $3 AND status = 'pending'
            "#,
        )
        .bind(preimage)
        .bind(fee_msat as i64)
        .bind(id.0)
        .execute(&self.pool)
        .await?
        .rows_affected();

        if rows == 0 {
            return Err(PaymentRepositoryError::NotFound);
        }

        Ok(())
    }

    async fn mark_failed(
        &self,
        id: PaymentId,
        reason: &str,
    ) -> Result<(), PaymentRepositoryError> {
        let rows = sqlx::query(
            r#"
            UPDATE payments
            SET status = 'failed', failure_reason = $1
            WHERE id = $2 AND status = 'pending'
            "#,
        )
        .bind(reason)
        .bind(id.0)
        .execute(&self.pool)
        .await?
        .rows_affected();

        if rows == 0 {
            return Err(PaymentRepositoryError::NotFound);
        }

        Ok(())
    }

    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<Payment>, PaymentRepositoryError> {
        let rows = sqlx::query_as::<_, PaymentRow>(
            r#"
            SELECT id, user_id, payment_hash, preimage, amount_msat, fee_msat, status, failure_reason, idempotency_key, created_at
            FROM payments
            WHERE user_id = $1
            ORDER BY created_at DESC
            "#,
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(|r| r.try_into()).collect()
    }
}
