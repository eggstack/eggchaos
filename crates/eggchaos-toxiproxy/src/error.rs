use thiserror::Error;

/// Compatibility error with the oracle's text/plain JSON body.
#[derive(Debug, Error, Clone)]
#[error("{message}")]
pub struct CompatError {
    /// HTTP status code.
    pub status: u16,
    /// Oracle-shaped error message.
    pub message: String,
}

impl CompatError {
    pub(crate) fn new(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    /// Unknown proxy, oracle message verbatim.
    pub fn proxy_not_found() -> Self {
        Self::new(404, "proxy not found")
    }

    /// Unknown toxic, oracle message verbatim.
    pub fn toxic_not_found() -> Self {
        Self::new(404, "toxic not found")
    }

    /// Duplicate proxy name, oracle message verbatim.
    pub fn proxy_exists() -> Self {
        Self::new(409, "proxy already exists")
    }

    /// Duplicate toxic name within a proxy, oracle message verbatim.
    pub fn toxic_exists() -> Self {
        Self::new(409, "toxic already exists")
    }

    /// Invalid toxic type, oracle message verbatim.
    pub fn invalid_type() -> Self {
        Self::new(400, "invalid toxic type")
    }

    /// Invalid stream, oracle message verbatim.
    pub fn invalid_stream() -> Self {
        Self::new(
            400,
            "stream was invalid, can be either upstream or downstream",
        )
    }

    /// Malformed JSON body. The prefix mirrors the oracle; the suffix is the
    /// local parse error because Go parse text is unreproducible.
    pub fn bad_body(error: impl std::fmt::Display) -> Self {
        Self::new(400, format!("bad request body: {error}"))
    }
}

/// Compatibility translation failures.
#[derive(Debug, Error)]
pub enum CompatibilityError {
    /// Toxic value is invalid.
    #[error("invalid toxic: {0}")]
    Invalid(String),
    /// Unsupported toxic type.
    #[error("unsupported v2.12 toxic: {0}")]
    Unsupported(String),
    /// Address is not a fixed TCP socket address.
    #[error("invalid fixed target address: {0}")]
    Address(String),
}

impl From<CompatibilityError> for CompatError {
    fn from(error: CompatibilityError) -> Self {
        match error {
            CompatibilityError::Invalid(message) | CompatibilityError::Address(message) => {
                CompatError::new(400, message)
            }
            CompatibilityError::Unsupported(_) => CompatError::invalid_type(),
        }
    }
}
