//! Repository interfaces and implementations for mint and melt quotes.

use async_trait::async_trait;
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::Mutex;
use thiserror::Error;
use uuid::Uuid;

use crate::domain::{MeltQuote, MeltQuoteState, MintQuote, MintQuoteState};

#[derive(Debug, Error)]
pub enum QuoteRepositoryError {
    #[error("quote not found: {0}")]
    NotFound(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

#[async_trait]
pub trait MintQuoteRepository: Send + Sync {
    async fn save(&self, quote: &MintQuote) -> Result<(), QuoteRepositoryError>;
    async fn find_by_id(&self, id: Uuid) -> Result<Option<MintQuote>, QuoteRepositoryError>;
    async fn find_by_payment_hash(
        &self,
        payment_hash: &str,
    ) -> Result<Option<MintQuote>, QuoteRepositoryError>;
    async fn update_state(
        &self,
        id: Uuid,
        state: MintQuoteState,
    ) -> Result<(), QuoteRepositoryError>;
}

#[async_trait]
pub trait MeltQuoteRepository: Send + Sync {
    async fn save(&self, quote: &MeltQuote) -> Result<(), QuoteRepositoryError>;
    async fn find_by_id(&self, id: Uuid) -> Result<Option<MeltQuote>, QuoteRepositoryError>;
    async fn update_state(
        &self,
        id: Uuid,
        state: MeltQuoteState,
        preimage: Option<String>,
    ) -> Result<(), QuoteRepositoryError>;
}

/// PostgreSQL implementation of quote repositories.
pub struct PgQuoteRepository {
    pool: PgPool,
}

impl PgQuoteRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct MintQuoteRow {
    id: Uuid,
    amount_sats: i64,
    fee_sats: i64,
    net_sats: i64,
    payment_hash: String,
    bolt11: String,
    state: String,
    created_at: chrono::DateTime<chrono::Utc>,
    expires_at: chrono::DateTime<chrono::Utc>,
}

#[derive(sqlx::FromRow)]
struct MeltQuoteRow {
    id: Uuid,
    amount_sats: i64,
    fee_reserve_sats: i64,
    bolt11: String,
    state: String,
    payment_preimage: Option<String>,
    created_at: chrono::DateTime<chrono::Utc>,
    expires_at: chrono::DateTime<chrono::Utc>,
}

#[async_trait]
impl MintQuoteRepository for PgQuoteRepository {
    async fn save(&self, quote: &MintQuote) -> Result<(), QuoteRepositoryError> {
        let state_str = quote.state.to_string();
        sqlx::query(
            r#"
            INSERT INTO ecash_mint_quotes
                (id, amount_sats, fee_sats, net_sats, payment_hash, bolt11, state, created_at, expires_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            ON CONFLICT (id) DO UPDATE SET
                state = EXCLUDED.state
            "#,
        )
        .bind(quote.id)
        .bind(quote.amount_sats as i64)
        .bind(quote.fee_sats as i64)
        .bind(quote.net_sats as i64)
        .bind(&quote.payment_hash)
        .bind(&quote.bolt11)
        .bind(state_str)
        .bind(quote.created_at)
        .bind(quote.expires_at)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<MintQuote>, QuoteRepositoryError> {
        let rec = sqlx::query_as::<_, MintQuoteRow>(
            r#"
            SELECT id, amount_sats, fee_sats, net_sats, payment_hash, bolt11, state, created_at, expires_at
            FROM ecash_mint_quotes WHERE id = $1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(rec.map(|r| MintQuote {
            id: r.id,
            amount_sats: r.amount_sats as u64,
            fee_sats: r.fee_sats as u64,
            net_sats: r.net_sats as u64,
            payment_hash: r.payment_hash,
            bolt11: r.bolt11,
            state: r.state.parse().unwrap_or(MintQuoteState::Pending),
            created_at: r.created_at,
            expires_at: r.expires_at,
        }))
    }

    async fn find_by_payment_hash(
        &self,
        payment_hash: &str,
    ) -> Result<Option<MintQuote>, QuoteRepositoryError> {
        let rec = sqlx::query_as::<_, MintQuoteRow>(
            r#"
            SELECT id, amount_sats, fee_sats, net_sats, payment_hash, bolt11, state, created_at, expires_at
            FROM ecash_mint_quotes WHERE payment_hash = $1
            "#,
        )
        .bind(payment_hash)
        .fetch_optional(&self.pool)
        .await?;

        Ok(rec.map(|r| MintQuote {
            id: r.id,
            amount_sats: r.amount_sats as u64,
            fee_sats: r.fee_sats as u64,
            net_sats: r.net_sats as u64,
            payment_hash: r.payment_hash,
            bolt11: r.bolt11,
            state: r.state.parse().unwrap_or(MintQuoteState::Pending),
            created_at: r.created_at,
            expires_at: r.expires_at,
        }))
    }

    async fn update_state(
        &self,
        id: Uuid,
        state: MintQuoteState,
    ) -> Result<(), QuoteRepositoryError> {
        let state_str = state.to_string();
        sqlx::query(r#"UPDATE ecash_mint_quotes SET state = $2 WHERE id = $1"#)
            .bind(id)
            .bind(state_str)
            .execute(&self.pool)
            .await?;

        Ok(())
    }
}

#[async_trait]
impl MeltQuoteRepository for PgQuoteRepository {
    async fn save(&self, quote: &MeltQuote) -> Result<(), QuoteRepositoryError> {
        let state_str = quote.state.to_string();
        sqlx::query(
            r#"
            INSERT INTO ecash_melt_quotes
                (id, amount_sats, fee_reserve_sats, bolt11, state, payment_preimage, created_at, expires_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            ON CONFLICT (id) DO UPDATE SET
                state = EXCLUDED.state,
                payment_preimage = EXCLUDED.payment_preimage
            "#,
        )
        .bind(quote.id)
        .bind(quote.amount_sats as i64)
        .bind(quote.fee_reserve_sats as i64)
        .bind(&quote.bolt11)
        .bind(state_str)
        .bind(&quote.payment_preimage)
        .bind(quote.created_at)
        .bind(quote.expires_at)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<MeltQuote>, QuoteRepositoryError> {
        let rec = sqlx::query_as::<_, MeltQuoteRow>(
            r#"
            SELECT id, amount_sats, fee_reserve_sats, bolt11, state, payment_preimage, created_at, expires_at
            FROM ecash_melt_quotes WHERE id = $1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(rec.map(|r| MeltQuote {
            id: r.id,
            amount_sats: r.amount_sats as u64,
            fee_reserve_sats: r.fee_reserve_sats as u64,
            bolt11: r.bolt11,
            state: r.state.parse().unwrap_or(MeltQuoteState::Pending),
            payment_preimage: r.payment_preimage,
            created_at: r.created_at,
            expires_at: r.expires_at,
        }))
    }

    async fn update_state(
        &self,
        id: Uuid,
        state: MeltQuoteState,
        preimage: Option<String>,
    ) -> Result<(), QuoteRepositoryError> {
        let state_str = state.to_string();
        sqlx::query(
            r#"UPDATE ecash_melt_quotes SET state = $2, payment_preimage = $3 WHERE id = $1"#,
        )
        .bind(id)
        .bind(state_str)
        .bind(preimage)
        .execute(&self.pool)
        .await?;

        Ok(())
    }
}

/// In-memory mock quote repository for testing.
pub struct MockQuoteRepository {
    mint_quotes: Mutex<HashMap<Uuid, MintQuote>>,
    melt_quotes: Mutex<HashMap<Uuid, MeltQuote>>,
}

impl MockQuoteRepository {
    pub fn new() -> Self {
        Self {
            mint_quotes: Mutex::new(HashMap::new()),
            melt_quotes: Mutex::new(HashMap::new()),
        }
    }
}

impl Default for MockQuoteRepository {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl MintQuoteRepository for MockQuoteRepository {
    async fn save(&self, quote: &MintQuote) -> Result<(), QuoteRepositoryError> {
        let mut guard = self.mint_quotes.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(quote.id, quote.clone());
        Ok(())
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<MintQuote>, QuoteRepositoryError> {
        let guard = self.mint_quotes.lock().unwrap_or_else(|e| e.into_inner());
        Ok(guard.get(&id).cloned())
    }

    async fn find_by_payment_hash(
        &self,
        payment_hash: &str,
    ) -> Result<Option<MintQuote>, QuoteRepositoryError> {
        let guard = self.mint_quotes.lock().unwrap_or_else(|e| e.into_inner());
        Ok(guard
            .values()
            .find(|q| q.payment_hash == payment_hash)
            .cloned())
    }

    async fn update_state(
        &self,
        id: Uuid,
        state: MintQuoteState,
    ) -> Result<(), QuoteRepositoryError> {
        let mut guard = self.mint_quotes.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(q) = guard.get_mut(&id) {
            q.state = state;
        }
        Ok(())
    }
}

#[async_trait]
impl MeltQuoteRepository for MockQuoteRepository {
    async fn save(&self, quote: &MeltQuote) -> Result<(), QuoteRepositoryError> {
        let mut guard = self.melt_quotes.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(quote.id, quote.clone());
        Ok(())
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<MeltQuote>, QuoteRepositoryError> {
        let guard = self.melt_quotes.lock().unwrap_or_else(|e| e.into_inner());
        Ok(guard.get(&id).cloned())
    }

    async fn update_state(
        &self,
        id: Uuid,
        state: MeltQuoteState,
        preimage: Option<String>,
    ) -> Result<(), QuoteRepositoryError> {
        let mut guard = self.melt_quotes.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(q) = guard.get_mut(&id) {
            q.state = state;
            q.payment_preimage = preimage;
        }
        Ok(())
    }
}
