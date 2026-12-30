//! Error types shared by the core engine and the UI.

use std::path::PathBuf;

/// Everything that can go wrong inside AppImage Appstore.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Could not read or write JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Invalid repository URL: {0}")]
    InvalidSource(String),

    #[error("Invalid input: {0}")]
    Validation(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Already exists: {0}")]
    AlreadyExists(String),

    #[error("Network error: {0}")]
    Network(String),

    #[error("Package error: {0}")]
    Package(String),

    #[error("Unsupported operation: {0}")]
    Unsupported(String),

    #[error("Could not launch {path}: {source}")]
    Launch {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub type Result<T> = std::result::Result<T, AppError>;
