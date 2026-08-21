// Copyright (c) 2026 HavenPay Technologies Limited

//! HavenPay double-entry accounting ledger crate.

pub mod domain;
pub mod event_store;
pub mod projections;
pub mod repository;
pub mod service;

pub use domain::{
    account::{Account, AccountId, AccountType},
    entry::{EntryDirection, EntryId, EntryLine, JournalEntry},
    money::{Money, MoneyError},
};
pub use repository::{
    account_repo::{AccountRepository, PgAccountRepository},
    entry_repo::{EntryRepository, PgEntryRepository},
};
pub use service::ledger_service::{LedgerError, LedgerService};
