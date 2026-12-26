//! Response metadata and downloaded image results.

use std::path::Path;

use serde::Deserialize;
use serde::Serialize;

use crate::error::Result;

/// Summary of an input image returned by `POST /shrink`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageSummary {
  /// Size of the input image in bytes.
  pub size: Option<u64>,
  /// MIME type of the input image.
  #[serde(rename = "type")]
  pub media_type: Option<String>,
}

/// Summary of a compressed output image returned by `POST /shrink`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShrinkOutputSummary {
  /// Size of the compressed image in bytes.
  pub size: Option<u64>,
  /// MIME type of the compressed image.
  #[serde(rename = "type")]
  pub media_type: Option<String>,
  /// Width of the compressed image in pixels.
  pub width: Option<u32>,
  /// Height of the compressed image in pixels.
  pub height: Option<u32>,
  /// Compression ratio (`output.size / input.size`).
  pub ratio: Option<f64>,
  /// Output URL returned in the JSON body (when present).
  pub url: Option<String>,
}

/// Optional JSON metadata returned by `POST /shrink`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShrinkInfo {
  /// Information about the uploaded input image.
  pub input: Option<ImageSummary>,
  /// Information about the compressed output image.
  pub output: Option<ShrinkOutputSummary>,
}

/// Response metadata headers returned by Tinify output and store operations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResultMeta {
  pub(crate) width: Option<u32>,
  pub(crate) height: Option<u32>,
  pub(crate) size: Option<u64>,
  pub(crate) media_type: Option<String>,
  pub(crate) location: Option<String>,
  pub(crate) compression_count: Option<u64>,
}

impl ResultMeta {
  /// Image width from the `Image-Width` header.
  pub fn width(&self) -> Option<u32> {
    self.width
  }

  /// Image height from the `Image-Height` header.
  pub fn height(&self) -> Option<u32> {
    self.height
  }

  /// Payload size in bytes from the `Content-Length` header.
  pub fn size(&self) -> Option<u64> {
    self.size
  }

  /// MIME type from the `Content-Type` header (with parameters stripped).
  pub fn media_type(&self) -> Option<&str> {
    self.media_type.as_deref()
  }

  /// File extension derived from `media_type` (for example `"webp"`, `"avif"`,
  /// `"jpeg"`, or `"png"`).
  pub fn extension(&self) -> Option<&str> {
    self
      .media_type
      .as_deref()
      .and_then(|mime| mime.split_once('/').map(|(_, subtype)| subtype))
  }

  /// URL from the `Location` header (for example the uploaded S3 or GCS URL
  /// after calling `store`).
  pub fn location(&self) -> Option<&str> {
    self.location.as_deref()
  }

  /// Monthly compression count from the `Compression-Count` header.
  pub fn compression_count(&self) -> Option<u64> {
    self.compression_count
  }
}

/// A downloaded image together with its response metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
  data: Vec<u8>,
  meta: ResultMeta,
}

impl Output {
  #[cfg(any(feature = "async", feature = "blocking", test))]
  pub(crate) fn new(data: Vec<u8>, meta: ResultMeta) -> Self {
    Self { data, meta }
  }

  /// Raw image bytes.
  pub fn data(&self) -> &[u8] {
    &self.data
  }

  /// Consume this output and return its raw image bytes.
  pub fn into_bytes(self) -> Vec<u8> {
    self.data
  }

  /// Response metadata headers.
  pub fn meta(&self) -> &ResultMeta {
    &self.meta
  }

  /// Image width from the `Image-Width` header.
  pub fn width(&self) -> Option<u32> {
    self.meta.width()
  }

  /// Image height from the `Image-Height` header.
  pub fn height(&self) -> Option<u32> {
    self.meta.height()
  }

  /// Size of the image in bytes (from `Content-Length`, or the byte length of
  /// `data` when the header is absent).
  pub fn size(&self) -> u64 {
    self.meta.size().unwrap_or(self.data.len() as u64)
  }

  /// MIME type from the `Content-Type` header.
  pub fn media_type(&self) -> Option<&str> {
    self.meta.media_type()
  }

  /// File extension derived from `media_type`.
  pub fn extension(&self) -> Option<&str> {
    self.meta.extension()
  }

  /// Monthly compression count from the `Compression-Count` header.
  pub fn compression_count(&self) -> Option<u64> {
    self.meta.compression_count()
  }

  /// Write the image bytes to a file synchronously.
  pub fn write_to_file(&self, path: impl AsRef<Path>) -> Result<()> {
    std::fs::write(path, &self.data)?;
    Ok(())
  }

  /// Write the image bytes to a file asynchronously using Tokio.
  #[cfg(feature = "async")]
  pub async fn write_to_file_async(
    &self,
    path: impl AsRef<Path>,
  ) -> Result<()> {
    tokio::fs::write(path, &self.data).await?;
    Ok(())
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn result_meta_extension_and_output_size_fallback() {
    let meta = ResultMeta {
      width: Some(530),
      height: Some(300),
      size: None,
      media_type: Some("image/webp".to_string()),
      location: Some("https://storage.example/out.webp".to_string()),
      compression_count: Some(42),
    };
    assert_eq!(meta.extension(), Some("webp"));
    assert_eq!(meta.width(), Some(530));
    assert_eq!(meta.height(), Some(300));
    assert_eq!(meta.location(), Some("https://storage.example/out.webp"));
    assert_eq!(meta.compression_count(), Some(42));

    let output = Output::new(vec![1, 2, 3, 4], meta);
    assert_eq!(output.size(), 4);
    assert_eq!(output.extension(), Some("webp"));
    assert_eq!(output.data(), &[1, 2, 3, 4]);
    assert_eq!(output.into_bytes(), vec![1, 2, 3, 4]);
  }
}
