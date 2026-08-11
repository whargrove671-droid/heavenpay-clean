// Copyright (c) 2026 HavenPay Technologies Limited

//! Invoice repository — port (trait) and Postgres adapter.

use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::invoice::{Invoice, InvoiceId, InvoiceStatus};

#[derive(Debug, thiserror::Error)]
pub enum PaymentRepositoryError {
    #[error("not found")]
    NotFound,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

/// Port: invoice persistence operations.
#[async_trait]
pub trait InvoiceRepository: Send + Sync {
    async fn create(&self, invoice: &Invoice) -> Result<(), PaymentRepositoryError>;
    async fn find_by_hash(&self, payment_hash: &str) -> Result<Invoice, PaymentRepositoryError>;
    async fn mark_settled(&self, payment_hash: &str) -> Result<Invoice, PaymentRepositoryError>;
    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<Invoice>, PaymentRepositoryError>;
}

pub struct PgInvoiceRepository {
    pool: PgPool,
}

impl PgInvoiceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct InvoiceRow {
    id: Uuid,
    user_id: Uuid,
    payment_hash: String,
    bolt11: String,
    amount_msat: i64,
    status: String,
    description: String,
    expires_at: chrono::DateTime<chrono::Utc>,
    created_at: chrono::DateTime<chrono::Utc>,
    settled_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl TryFrom<InvoiceRow> for Invoice {
    type Error = PaymentRepositoryError;

    fn try_from(row: InvoiceRow) -> Result<Self, Self::Error> {
        let status = match row.status.as_str() {
            "pending" => InvoiceStatus::Pending,
            "settled" => InvoiceStatus::Settled,
            "expired" => InvoiceStatus::Expired,
            "cancelled" => InvoiceStatus::Cancelled,
            other => {
                return Err(PaymentRepositoryError::Database(sqlx::Error::Decode(
                    format!("unknown invoice status: {other}").into(),
                )))
            }
        };

        Ok(Invoice {
            id: InvoiceId(row.id),
            user_id: row.user_id,
            payment_hash: row.payment_hash,
            bolt11: row.bolt11,
            amount_msat: row.amount_msat as u64,
            status,
            description: row.description,
            expires_at: row.expires_at,
            created_at: row.created_at,
            settled_at: row.settled_at,
        })
    }
}

#[async_trait]
impl InvoiceRepository for PgInvoiceRepository {
    async fn create(&self, invoice: &Invoice) -> Result<(), PaymentRepositoryError> {
        sqlx::query(
            r#"
            INSERT INTO invoices (id, user_id, payment_hash, bolt11, amount_msat, status, description, expires_at, created_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            "#,
        )
        .bind(invoice.id.0)
        .bind(invoice.user_id)
        .bind(&invoice.payment_hash)
        .bind(&invoice.bolt11)
        .bind(invoice.amount_msat as i64)
        .bind(invoice.status.as_str())
        .bind(&invoice.description)
        .bind(invoice.expires_at)
        .bind(invoice.created_at)
        .execute(&self.pool)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref db_err) if db_err.is_unique_violation() => {
                PaymentRepositoryError::Conflict(format!("payment_hash '{}' already exists", invoice.payment_hash))
            }
            other => PaymentRepositoryError::Database(other),
        })?;

        Ok(())
    }

    async fn find_by_hash(&self, payment_hash: &str) -> Result<Invoice, PaymentRepositoryError> {
        let row = sqlx::query_as::<_, InvoiceRow>(
            r#"
            SELECT id, user_id, payment_hash, bolt11, amount_msat, status, description, expires_at, created_at, settled_at
            FROM invoices
            WHERE payment_hash = $1
            "#,
        )
        .bind(payment_hash)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(PaymentRepositoryError::NotFound)?;

        row.try_into()
    }

    async fn mark_settled(&self, payment_hash: &str) -> Result<Invoice, PaymentRepositoryError> {
        let row = sqlx::query_as::<_, InvoiceRow>(
            r#"
            UPDATE invoices
            SET status = 'settled', settled_at = now()
            WHERE payment_hash = $1 AND status = 'pending'
            RETURNING id, user_id, payment_hash, bolt11, amount_msat, status, description, expires_at, created_at, settled_at
            "#,
        )
        .bind(payment_hash)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(PaymentRepositoryError::NotFound)?;

        row.try_into()
    }

    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<Invoice>, PaymentRepositoryError> {
        let rows = sqlx::query_as::<_, InvoiceRow>(
            r#"
            SELECT id, user_id, payment_hash, bolt11, amount_msat, status, description, expires_at, created_at, settled_at
            FROM invoices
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
