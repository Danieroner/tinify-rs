#![cfg(any(feature = "async", feature = "blocking"))]

use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use reqwest::StatusCode;
use reqwest::header::CONTENT_LENGTH;
use reqwest::header::CONTENT_TYPE;
use reqwest::header::HeaderMap;
use reqwest::header::LOCATION;
use serde_json::Value;
use serde_json::json;
use url::Url;

use crate::error::Result;
use crate::error::TinifyError;
use crate::error::UpstreamError;
use crate::result::ResultMeta;
use crate::result::ShrinkInfo;

const COMPRESSION_COUNT_HEADER: &str = "compression-count";
const IMAGE_WIDTH_HEADER: &str = "image-width";
const IMAGE_HEIGHT_HEADER: &str = "image-height";
const UNSET_COUNT: u64 = u64::MAX;

#[derive(Debug)]
pub(crate) struct CompressionCounter(AtomicU64);

impl Default for CompressionCounter {
  fn default() -> Self {
    Self(AtomicU64::new(UNSET_COUNT))
  }
}

impl CompressionCounter {
  pub(crate) fn update(&self, count: u64) {
    self.0.store(count, Ordering::Relaxed);
  }

  pub(crate) fn get(&self) -> Option<u64> {
    let value = self.0.load(Ordering::Relaxed);
    (value != UNSET_COUNT).then_some(value)
  }
}

pub(crate) fn shrink_url(endpoint: &Url) -> Result<Url> {
  endpoint
    .join("/shrink")
    .map_err(|err| TinifyError::Config(format!("invalid shrink URL: {err}")))
}

pub(crate) fn resolve_location(endpoint: &Url, location: &str) -> Result<Url> {
  endpoint
    .join(location)
    .map_err(|err| TinifyError::Config(format!("invalid location URL: {err}")))
}

pub(crate) fn shrink_url_payload(url: String) -> Value {
  json!({ "source": { "url": url } })
}

pub(crate) fn parse_compression_count(headers: &HeaderMap) -> Option<u64> {
  parse_header_u64(headers, COMPRESSION_COUNT_HEADER)
}

pub(crate) fn parse_result_meta(headers: &HeaderMap) -> ResultMeta {
  let media_type = headers
    .get(CONTENT_TYPE)
    .and_then(|v| v.to_str().ok())
    .map(|v| v.split(';').next().unwrap_or(v).trim().to_ascii_lowercase())
    .filter(|v| !v.is_empty());

  let location = headers
    .get(LOCATION)
    .and_then(|v| v.to_str().ok())
    .map(str::to_string);

  ResultMeta {
    width: parse_header_u64(headers, IMAGE_WIDTH_HEADER)
      .and_then(|v| u32::try_from(v).ok()),
    height: parse_header_u64(headers, IMAGE_HEIGHT_HEADER)
      .and_then(|v| u32::try_from(v).ok()),
    size: headers
      .get(CONTENT_LENGTH)
      .and_then(|v| v.to_str().ok())
      .and_then(|v| v.trim().parse::<u64>().ok()),
    media_type,
    location,
    compression_count: parse_compression_count(headers),
  }
}

pub(crate) fn parse_shrink_location(
  headers: &HeaderMap,
  endpoint: &Url,
) -> Result<String> {
  let raw = headers
    .get(LOCATION)
    .and_then(|v| v.to_str().ok())
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .ok_or_else(|| TinifyError::ServerError {
      status: StatusCode::CREATED.as_u16(),
      upstream: UpstreamError {
        error: "MissingLocation".to_string(),
        message: "The Location header of the compressed image is missing."
          .to_string(),
      },
    })?;

  resolve_location(endpoint, raw).map(|u| u.to_string())
}

pub(crate) fn parse_shrink_info(body: &[u8]) -> Option<ShrinkInfo> {
  serde_json::from_slice(body).ok()
}

pub(crate) fn error_from_response(
  status: StatusCode,
  body: &str,
) -> TinifyError {
  let upstream =
    serde_json::from_str::<UpstreamError>(body).unwrap_or_else(|_| {
      let trimmed = body.trim();
      let message = if trimmed.is_empty() {
        format!("HTTP {status} response with empty body")
      } else {
        let snippet: String = trimmed.chars().take(200).collect();
        format!("Error while parsing response: {snippet}")
      };
      UpstreamError {
        error: "ParseError".to_string(),
        message,
      }
    });

  let code = status.as_u16();
  if code == 401 || code == 429 {
    TinifyError::AccountError {
      status: code,
      upstream,
    }
  } else if (400..=499).contains(&code) {
    TinifyError::ClientError {
      status: code,
      upstream,
    }
  } else {
    TinifyError::ServerError {
      status: code,
      upstream,
    }
  }
}

pub(crate) fn map_validate_result(result: Result<()>) -> Result<()> {
  match result {
    Ok(()) => Ok(()),
    Err(TinifyError::ClientError { .. }) => Ok(()),
    Err(TinifyError::AccountError { status: 429, .. }) => Ok(()),
    Err(err) => Err(err),
  }
}

fn parse_header_u64(headers: &HeaderMap, name: &str) -> Option<u64> {
  headers
    .get(name)
    .and_then(|v| v.to_str().ok())
    .and_then(|v| v.trim().parse::<u64>().ok())
}

#[cfg(test)]
mod tests {
  use reqwest::header::HeaderValue;

  use super::*;

  #[test]
  fn maps_status_codes_to_tinify_error_taxonomy() {
    let body =
      r#"{"error":"Unauthorized","message":"Credentials are invalid"}"#;
    let err = error_from_response(StatusCode::UNAUTHORIZED, body);
    assert!(matches!(err, TinifyError::AccountError { status: 401, .. }));
    assert!(!err.is_retryable());
    assert!(!err.is_rate_limited());

    let rate = error_from_response(
      StatusCode::TOO_MANY_REQUESTS,
      r#"{"error":"TooManyRequests","message":"Your monthly limit has been exceeded"}"#,
    );
    assert!(rate.is_rate_limited());
    assert!(!rate.is_retryable());

    let client = error_from_response(
      StatusCode::UNSUPPORTED_MEDIA_TYPE,
      r#"{"error":"Unsupported media type","message":"The file type is not supported"}"#,
    );
    assert!(matches!(
      client,
      TinifyError::ClientError { status: 415, .. }
    ));
    assert!(!client.is_retryable());

    let server = error_from_response(
      StatusCode::SERVICE_UNAVAILABLE,
      r#"{"error":"InternalServerError","message":"Temporarily unavailable"}"#,
    );
    assert!(matches!(
      server,
      TinifyError::ServerError { status: 503, .. }
    ));
    assert!(server.is_retryable());

    let bad_gateway = error_from_response(
      StatusCode::BAD_GATEWAY,
      "<html>502 Bad Gateway</html>",
    );
    match bad_gateway {
      TinifyError::ServerError { status, upstream } => {
        assert_eq!(status, 502);
        assert_eq!(upstream.error, "ParseError");
        assert!(upstream.message.contains("502 Bad Gateway"));
      }
      other => panic!("unexpected error: {other:?}"),
    }
  }

  #[test]
  fn parses_metadata_and_strips_media_type_parameters() {
    let mut headers = HeaderMap::new();
    headers.insert(IMAGE_WIDTH_HEADER, HeaderValue::from_static("800"));
    headers.insert(IMAGE_HEIGHT_HEADER, HeaderValue::from_static("600"));
    headers.insert(CONTENT_LENGTH, HeaderValue::from_static("12345"));
    headers.insert(
      CONTENT_TYPE,
      HeaderValue::from_static("image/AVIF; charset=binary"),
    );
    headers.insert(COMPRESSION_COUNT_HEADER, HeaderValue::from_static("9"));

    let meta = parse_result_meta(&headers);
    assert_eq!(meta.width(), Some(800));
    assert_eq!(meta.height(), Some(600));
    assert_eq!(meta.size(), Some(12345));
    assert_eq!(meta.media_type(), Some("image/avif"));
    assert_eq!(meta.extension(), Some("avif"));
    assert_eq!(meta.compression_count(), Some(9));
  }

  #[test]
  fn maps_validate_responses_like_official_sdks() {
    assert!(map_validate_result(Ok(())).is_ok());
    assert!(
      map_validate_result(Err(TinifyError::ClientError {
        status: 400,
        upstream: UpstreamError {
          error: "InputMissing".to_string(),
          message: "Input file is empty".to_string(),
        },
      }))
      .is_ok()
    );
    assert!(
      map_validate_result(Err(TinifyError::AccountError {
        status: 429,
        upstream: UpstreamError {
          error: "TooManyRequests".to_string(),
          message: "Limit reached".to_string(),
        },
      }))
      .is_ok()
    );
    assert!(
      map_validate_result(Err(TinifyError::AccountError {
        status: 401,
        upstream: UpstreamError {
          error: "Unauthorized".to_string(),
          message: "Invalid credentials".to_string(),
        },
      }))
      .is_err()
    );
  }
}
