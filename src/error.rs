//! Error types returned by the Tinify client.

use serde::Deserialize;
use serde::Serialize;
use thiserror::Error;

/// Convenience `Result` alias using [`TinifyError`].
pub type Result<T> = std::result::Result<T, TinifyError>;

/// Structured error body returned by the Tinify API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpstreamError {
  /// Short error identifier from the API (for example `"Unauthorized"`).
  pub error: String,
  /// Human-readable description of the error.
  pub message: String,
}

/// Errors produced by `tinify-rs` when interacting with the Tinify API.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum TinifyError {
  /// Account or authentication problem (HTTP `401` or `429`).
  ///
  /// Check your API key, monthly compression quota, or rate limiting.
  #[error("Tinify account error (HTTP {status} / {}): {}", upstream.error, upstream.message)]
  AccountError {
    /// HTTP status code returned by the API.
    status: u16,
    /// Structured error payload from the API.
    upstream: UpstreamError,
  },

  /// Client request error (other HTTP `4xx` responses).
  ///
  /// Indicates a problem with the image data or request options. Do not retry
  /// without changing the request.
  #[error("Tinify client error (HTTP {status} / {}): {}", upstream.error, upstream.message)]
  ClientError {
    /// HTTP status code returned by the API.
    status: u16,
    /// Structured error payload from the API.
    upstream: UpstreamError,
  },

  /// Temporary server-side error (HTTP `5xx` or unexpected status codes).
  ///
  /// It is generally safe to retry the request after a short delay.
  #[error("Tinify server error (HTTP {status} / {}): {}", upstream.error, upstream.message)]
  ServerError {
    /// HTTP status code returned by the API.
    status: u16,
    /// Structured error payload from the API.
    upstream: UpstreamError,
  },

  /// Network, DNS, TLS, timeout, or response-transfer error.
  ///
  /// It is generally safe to retry the request.
  #[error("Tinify connection error: {0}")]
  ConnectionError(#[source] reqwest::Error),

  /// Local filesystem or I/O error.
  #[error("I/O error: {0}")]
  Io(#[from] std::io::Error),

  /// Invalid client configuration (such as an empty API key or bad URL).
  #[error("Configuration error: {0}")]
  Config(String),

  /// JSON serialization error.
  #[error("JSON error: {0}")]
  Json(#[from] serde_json::Error),
}

impl TinifyError {
  /// Returns the HTTP status code associated with this error, if any.
  pub fn status(&self) -> Option<u16> {
    match self {
      Self::AccountError { status, .. }
      | Self::ClientError { status, .. }
      | Self::ServerError { status, .. } => Some(*status),
      _ => None,
    }
  }

  /// Returns `true` if the error is transient and safe to retry.
  pub fn is_retryable(&self) -> bool {
    matches!(self, Self::ServerError { .. } | Self::ConnectionError(_))
  }

  /// Returns `true` if the error was caused by HTTP `429` (quota or rate limit).
  pub fn is_rate_limited(&self) -> bool {
    matches!(self, Self::AccountError { status: 429, .. })
  }
}
