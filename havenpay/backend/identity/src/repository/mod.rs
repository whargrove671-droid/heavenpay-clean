//! Repository traits (ports) and Postgres implementations (adapters).

pub mod credential_repo;
pub mod device_repo;
pub mod session_repo;
pub mod user_repo;

pub use credential_repo::{CredentialRepository, PgCredentialRepository};
pub use device_repo::DeviceRepository;
pub use session_repo::SessionRepository;
pub use user_repo::UserRepository;

