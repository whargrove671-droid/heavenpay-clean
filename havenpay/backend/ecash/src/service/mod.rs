//! Service module for havenpay-ecash.

pub mod mint_service;

pub use mint_service::{MintService, MintServiceError};
