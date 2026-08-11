// Copyright (c) 2026 HavenPay Technologies Limited

//! Repository traits (ports) and Postgres implementations (adapters).

pub mod challenge_repo;
pub mod credential_repo;
pub mod device_repo;
pub mod session_repo;
pub mod user_repo;

pub use challenge_repo::{ChallengeRepository, PgChallengeRepository};
pub use credential_repo::{CredentialRepository, PgCredentialRepository};
pub use device_repo::DeviceRepository;
pub use session_repo::SessionRepository;
pub use user_repo::UserRepository;
