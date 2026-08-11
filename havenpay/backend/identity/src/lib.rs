// Copyright (c) 2026 HavenPay Technologies Limited

//! # HavenPay Identity
//!
//! Domain crate for identity management: users, devices, sessions,
//! WebAuthn passkey ceremonies, and role-based access control.
//!
//! ## Architecture
//!
//! This crate follows a hexagonal (ports-and-adapters) design:
//!
//! ```text
//!  ┌──────────────────────────────────────────┐
//!  │              domain/                     │
//!  │  User, Device, Session, Role — pure Rust │
//!  │  No DB, no HTTP, no external crates      │
//!  └──────────┬───────────────────────────────┘
//!             │ traits (ports)
//!  ┌──────────▼───────────────────────────────┐
//!  │           repository/                    │
//!  │  UserRepository, DeviceRepository, …     │
//!  │  Postgres implementations via sqlx       │
//!  └──────────┬───────────────────────────────┘
//!             │
//!  ┌──────────▼───────────────────────────────┐
//!  │           service/                       │
//!  │  IdentityService — orchestrates domain   │
//!  │  rules, repos, and WebAuthn ceremonies   │
//!  └──────────────────────────────────────────┘
//! ```
//!
//! The HTTP layer (`havenpay-api`) depends on this crate only through
//! `IdentityService` and the domain types it exposes.

pub mod audit;
pub mod domain;
pub mod repository;
pub mod service;
pub mod webauthn;

// Re-export the primary entry points for consuming crates.
pub use audit::{AuditEventKind, AuditRecord, AuditRepository, PgAuditRepository};
pub use domain::{
    device::{Device, DeviceStatus},
    role::Role,
    session::Session,
    user::{User, UserStatus},
};
pub use service::IdentityService;
