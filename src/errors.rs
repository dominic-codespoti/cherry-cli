use thiserror::Error;

#[derive(Error, Debug)]
pub enum PackageError {
    #[error("Failed to load local packages: {0}")]
    LocalLoadError(String),

    #[error("Failed to fetch AUR metadata: {0}")]
    AurError(String),

    #[error("Failed to fetch repo metadata: {0}")]
    RepoError(String),

    #[error("Cache error: {0}")]
    CacheError(String),

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    JsonError(#[from] serde_json::error::Error),

    #[error("Database error: {0}")]
    DatabaseError(String),

    #[error("Command execution error: {0}")]
    CommandError(String),
}

pub type Result<T> = std::result::Result<T, PackageError>;
