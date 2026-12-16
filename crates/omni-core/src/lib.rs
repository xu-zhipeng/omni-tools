pub mod clipboard;
pub mod errors;
pub mod hash;
pub mod models;
pub mod ranking;
pub mod validation;

pub const APP_NAME: &str = "Omni Tools";

pub use errors::{AppError, AppResult};
pub use hash::{hash_bytes, hash_sha256};
pub use models::*;
