//! Repository traits (ports) and Postgres implementations (adapters).

pub mod device_repo;
pub mod session_repo;
pub mod user_repo;

pub use device_repo::DeviceRepository;
pub use session_repo::SessionRepository;
pub use user_repo::UserRepository;
