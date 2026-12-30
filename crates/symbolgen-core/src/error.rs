//! Error types for SymbolGen encoding and validation operations.

use thiserror::Error;

/// Structured error returned by symbol encoders and helpers.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EncodeError {
    /// Input payload is empty where content is required.
    #[error("payload must not be empty")]
    EmptyInput,
    /// Input length is outside the range supported by the symbology.
    #[error("{symbology}: invalid input length {length}: {detail}")]
    InvalidLength {
        symbology: String,
        length: usize,
        detail: String,
    },
    /// Input contains characters not permitted by the symbology or mode.
    #[error("{symbology}: invalid character {ch:?} at position {position}: {detail}")]
    InvalidCharacter {
        symbology: String,
        ch: char,
        position: usize,
        detail: String,
    },
    /// A numeric value or parameter is outside the permitted range.
    #[error("invalid parameter {name}: {value} ({detail})")]
    InvalidParameter {
        name: String,
        value: String,
        detail: String,
    },
    /// A check digit supplied by the caller does not match the computed value.
    #[error("{symbology}: incorrect check digit {found}: expected {expected}")]
    BadCheckDigit {
        symbology: String,
        expected: String,
        found: String,
    },
    /// Encoded data exceeds the maximum capacity of the symbology or requested version.
    #[error("{symbology}: payload capacity exceeded ({required} required, {available} available): {detail}")]
    CapacityExceeded {
        symbology: String,
        required: usize,
        available: usize,
        detail: String,
    },
    /// The payload is not formatted according to the required domain syntax.
    #[error("invalid {domain} payload: {message}")]
    InvalidPayload { domain: String, message: String },
}

impl EncodeError {
    /// Convenience constructor for symbology-specific invalid length errors.
    pub fn length(symbology: &str, length: usize, detail: impl Into<String>) -> Self {
        Self::InvalidLength {
            symbology: symbology.to_string(),
            length,
            detail: detail.into(),
        }
    }

    /// Convenience constructor for invalid character errors.
    pub fn character(
        symbology: &str,
        ch: char,
        position: usize,
        detail: impl Into<String>,
    ) -> Self {
        Self::InvalidCharacter {
            symbology: symbology.to_string(),
            ch,
            position,
            detail: detail.into(),
        }
    }

    /// Convenience constructor for invalid parameter errors.
    pub fn param(name: &str, value: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::InvalidParameter {
            name: name.to_string(),
            value: value.into(),
            detail: detail.into(),
        }
    }

    /// Convenience constructor for capacity overflow errors.
    pub fn capacity(
        symbology: &str,
        required: usize,
        available: usize,
        detail: impl Into<String>,
    ) -> Self {
        Self::CapacityExceeded {
            symbology: symbology.to_string(),
            required,
            available,
            detail: detail.into(),
        }
    }

    /// Convenience constructor for invalid structured payload errors.
    pub fn payload(domain: &str, message: impl Into<String>) -> Self {
        Self::InvalidPayload {
            domain: domain.to_string(),
            message: message.into(),
        }
    }
}

/// Result alias used across SymbolGen crates.
pub type EncodeResult<T> = Result<T, EncodeError>;
