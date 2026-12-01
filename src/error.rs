/// Errors produced while reading a match document or content data.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("not a valid match-details document: {0}")]
    Json(#[from] serde_json::Error),

    /// A request to Riot's API failed. `status` is the HTTP status, or 0 when
    /// no response came back.
    #[cfg(feature = "riot-api")]
    #[error("Riot API: {message}")]
    Api { status: u16, message: String },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
