//! HavenPay double-entry accounting ledger crate.

pub mod domain;

pub use domain::{
    account::{Account, AccountId, AccountType},
    entry::{EntryDirection, EntryId, EntryLine, JournalEntry},
    money::Money,
};
