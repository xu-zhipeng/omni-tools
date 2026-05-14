pub mod errors;
pub mod models;
pub mod validation;

pub const APP_NAME: &str = "Omni Tools";

pub use errors::{AppError, AppResult};
pub use models::*;
