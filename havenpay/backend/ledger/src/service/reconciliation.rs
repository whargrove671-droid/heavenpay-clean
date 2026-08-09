//! System-wide reconciliation audit engine.

use serde::{Deserialize, Serialize};
use sqlx::PgPool;

/// Summary report returned by system reconciliation audit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconciliationReport {
    pub total_assets: i64,
    pub total_liabilities: i64,
    pub total_equity: i64,
    pub total_revenue: i64,
    pub total_expenses: i64,
    pub is_balanced: bool,
    pub variance: i64,
}

use sqlx::Row;

pub async fn run_reconciliation(pool: &PgPool) -> Result<ReconciliationReport, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        SELECT
            a.type as account_type,
            COALESCE(SUM(CASE WHEN el.direction = 'debit' THEN el.amount_minor ELSE 0 END), 0) as total_debit,
            COALESCE(SUM(CASE WHEN el.direction = 'credit' THEN el.amount_minor ELSE 0 END), 0) as total_credit
        FROM accounts a
        LEFT JOIN entry_lines el ON a.id = el.account_id
        GROUP BY a.type
        "#,
    )
    .fetch_all(pool)
    .await?;

    let mut assets = 0i64;
    let mut liabilities = 0i64;
    let mut equity = 0i64;
    let mut revenue = 0i64;
    let mut expenses = 0i64;

pub fn calculate_reconciliation(rows: Vec<(&str, i64, i64)>) -> ReconciliationReport {
    let mut assets = 0i64;
    let mut liabilities = 0i64;
    let mut equity = 0i64;
    let mut revenue = 0i64;
    let mut expenses = 0i64;

    for (account_type, debits, credits) in rows {
        match account_type {
            "asset" => assets += debits - credits,
            "liability" => liabilities += credits - debits,
            "equity" => equity += credits - debits,
            "revenue" => revenue += credits - debits,
            "expense" => expenses += debits - credits,
            _ => {}
        }
    }

    let right_side = liabilities + equity + (revenue - expenses);
    let variance = assets - right_side;
    let is_balanced = variance == 0;

    ReconciliationReport {
        total_assets: assets,
        total_liabilities: liabilities,
        total_equity: equity,
        total_revenue: revenue,
        total_expenses: expenses,
        is_balanced,
        variance,
    }
}

pub async fn run_reconciliation(pool: &PgPool) -> Result<ReconciliationReport, sqlx::Error> {
    let db_rows = sqlx::query(
        r#"
        SELECT
            a.type as account_type,
            COALESCE(SUM(CASE WHEN el.direction = 'debit' THEN el.amount_minor ELSE 0 END), 0) as total_debit,
            COALESCE(SUM(CASE WHEN el.direction = 'credit' THEN el.amount_minor ELSE 0 END), 0) as total_credit
        FROM accounts a
        LEFT JOIN entry_lines el ON a.id = el.account_id
        GROUP BY a.type
        "#,
    )
    .fetch_all(pool)
    .await?;

    let mut row_tuples = Vec::new();
    let types: Vec<String> = db_rows.iter().map(|r| r.get("account_type")).collect();
    let debits: Vec<i64> = db_rows.iter().map(|r| r.get("total_debit")).collect();
    let credits: Vec<i64> = db_rows.iter().map(|r| r.get("total_credit")).collect();

    for i in 0..db_rows.len() {
        row_tuples.push((types[i].as_str(), debits[i], credits[i]));
    }

    Ok(calculate_reconciliation(row_tuples))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reconciliation_report_serialization() {
        let report = ReconciliationReport {
            total_assets: 1000,
            total_liabilities: 800,
            total_equity: 200,
            total_revenue: 50,
            total_expenses: 50,
            is_balanced: true,
            variance: 0,
        };

        let json = serde_json::to_string(&report).unwrap();
        assert!(json.contains("\"is_balanced\":true"));
        assert!(json.contains("\"variance\":0"));

        let deserialized: ReconciliationReport = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.total_assets, 1000);
        assert_eq!(deserialized.variance, 0);
    }

    #[test]
    fn test_calculate_reconciliation_balanced() {
        let rows = vec![
            ("asset", 1000, 0),
            ("liability", 0, 700),
            ("equity", 0, 300),
            ("revenue", 0, 100),
            ("expense", 100, 0),
            ("unknown", 50, 50),
        ];

        let report = calculate_reconciliation(rows);
        assert!(report.is_balanced);
        assert_eq!(report.variance, 0);
        assert_eq!(report.total_assets, 1000);
        assert_eq!(report.total_liabilities, 700);
        assert_eq!(report.total_equity, 300);
        assert_eq!(report.total_revenue, 100);
        assert_eq!(report.total_expenses, 100);
    }

    #[test]
    fn test_calculate_reconciliation_unbalanced() {
        let rows = vec![
            ("asset", 1000, 0),
            ("liability", 0, 500),
        ];

        let report = calculate_reconciliation(rows);
        assert!(!report.is_balanced);
        assert_eq!(report.variance, 500);
    }
}


