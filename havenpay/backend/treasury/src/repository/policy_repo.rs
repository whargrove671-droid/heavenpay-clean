// Copyright (c) 2026 HavenPay Technologies Limited

//! Policy repository — port (trait) and Postgres adapter.

use async_trait::async_trait;
use sqlx::PgPool;

use crate::domain::policy::{PolicyRule, PolicyRuleId};

#[derive(Debug, thiserror::Error)]
pub enum TreasuryRepositoryError {
    #[error("not found")]
    NotFound,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

/// Port: policy rules persistence operations.
#[async_trait]
pub trait PolicyRepository: Send + Sync {
    async fn create(&self, rule: &PolicyRule) -> Result<(), TreasuryRepositoryError>;
    async fn list_all(&self) -> Result<Vec<PolicyRule>, TreasuryRepositoryError>;
    async fn evaluate_for_amount(
        &self,
        amount_msat: u64,
    ) -> Result<Option<PolicyRule>, TreasuryRepositoryError>;
}

pub struct PgPolicyRepository {
    pool: PgPool,
}

impl PgPolicyRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct PolicyRuleRow {
    id: uuid::Uuid,
    rule_name: String,
    min_amount_msat: i64,
    max_amount_msat: Option<i64>,
    fee_basis_points: i32,
    requires_approval: bool,
    created_at: chrono::DateTime<chrono::Utc>,
}

impl From<PolicyRuleRow> for PolicyRule {
    fn from(row: PolicyRuleRow) -> Self {
        Self {
            id: PolicyRuleId(row.id),
            rule_name: row.rule_name,
            min_amount_msat: row.min_amount_msat as u64,
            max_amount_msat: row.max_amount_msat.map(|v| v as u64),
            fee_basis_points: row.fee_basis_points as u32,
            requires_approval: row.requires_approval,
            created_at: row.created_at,
        }
    }
}

#[async_trait]
impl PolicyRepository for PgPolicyRepository {
    async fn create(&self, rule: &PolicyRule) -> Result<(), TreasuryRepositoryError> {
        sqlx::query(
            r#"
            INSERT INTO policy_rules (id, rule_name, min_amount_msat, max_amount_msat, fee_basis_points, requires_approval, created_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#,
        )
        .bind(rule.id.0)
        .bind(&rule.rule_name)
        .bind(rule.min_amount_msat as i64)
        .bind(rule.max_amount_msat.map(|v| v as i64))
        .bind(rule.fee_basis_points as i32)
        .bind(rule.requires_approval)
        .bind(rule.created_at)
        .execute(&self.pool)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref db_err) if db_err.is_unique_violation() => {
                TreasuryRepositoryError::Conflict(format!("rule_name '{}' already exists", rule.rule_name))
            }
            other => TreasuryRepositoryError::Database(other),
        })?;

        Ok(())
    }

    async fn list_all(&self) -> Result<Vec<PolicyRule>, TreasuryRepositoryError> {
        let rows = sqlx::query_as::<_, PolicyRuleRow>(
            r#"
            SELECT id, rule_name, min_amount_msat, max_amount_msat, fee_basis_points, requires_approval, created_at
            FROM policy_rules
            ORDER BY min_amount_msat ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn evaluate_for_amount(
        &self,
        amount_msat: u64,
    ) -> Result<Option<PolicyRule>, TreasuryRepositoryError> {
        let rules = self.list_all().await?;
        Ok(rules.into_iter().find(|r| r.matches(amount_msat)))
    }
}
