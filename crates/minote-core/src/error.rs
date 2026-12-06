use thiserror::Error;

#[derive(Debug, Error)]
pub enum MiNoteError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("PDF error: {0}")]
    Pdf(String),
    #[error("Storage error: {0}")]
    Storage(String),
    #[error("Serialization error: {0}")]
    Serde(String),
    #[error("Platform error: {0}")]
    Platform(String),
    #[error("Invalid operation: {0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, MiNoteError>;
