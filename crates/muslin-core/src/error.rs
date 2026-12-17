//! Error types shared by the Muslin core.

use thiserror::Error;

/// Errors returned by Muslin core operations.
#[derive(Debug, Error)]
pub enum MuslinError {
    /// Filesystem error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// JSON parse or serialise error.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// A pattern file failed validation.
    #[error("invalid pattern: {0}")]
    InvalidPattern(String),
    /// Meshing failed.
    #[error("mesh error: {0}")]
    Mesh(String),
    /// Simulation configuration or result failed validation.
    #[error("simulation error: {0}")]
    Simulation(String),
    /// Export failed.
    #[error("export error: {0}")]
    Export(String),
}

/// Convenience result type for Muslin core.
pub type Result<T> = std::result::Result<T, MuslinError>;
