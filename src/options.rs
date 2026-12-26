//! Request option types for resizing, converting, transforming, metadata
//! preservation, and cloud storage.

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;
use serde::Serialize;

/// Supported image formats for conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ImageType {
  /// AVIF image (`image/avif`).
  #[serde(rename = "image/avif")]
  Avif,
  /// WebP image (`image/webp`).
  #[serde(rename = "image/webp")]
  Webp,
  /// JPEG image (`image/jpeg`).
  #[serde(rename = "image/jpeg")]
  Jpeg,
  /// PNG image (`image/png`).
  #[serde(rename = "image/png")]
  Png,
  /// Wildcard (`*/*`) — selects the smallest supported format.
  #[serde(rename = "*/*")]
  Wildcard,
}

impl ImageType {
  /// Returns the MIME type string sent to the Tinify API.
  pub fn mime_type(self) -> &'static str {
    match self {
      Self::Avif => "image/avif",
      Self::Webp => "image/webp",
      Self::Jpeg => "image/jpeg",
      Self::Png => "image/png",
      Self::Wildcard => "*/*",
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
enum ConvertTarget {
  Single(ImageType),
  Multiple(Vec<ImageType>),
}

/// Format conversion options.
///
/// Tinify supports converting between AVIF, WebP, JPEG, and PNG. When multiple
/// types (or [`ImageType::Wildcard`]) are supplied, the smallest format is
/// returned.
///
/// Converting counts as one additional compression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Convert {
  #[serde(rename = "type")]
  target: ConvertTarget,
}

impl Convert {
  /// Convert to a single target image format.
  pub fn to(image_type: ImageType) -> Self {
    Self {
      target: ConvertTarget::Single(image_type),
    }
  }

  /// Convert to whichever of the provided image formats produces the smallest
  /// file.
  pub fn smallest_of(types: impl IntoIterator<Item = ImageType>) -> Self {
    Self {
      target: ConvertTarget::Multiple(types.into_iter().collect()),
    }
  }

  /// Convert to the smallest supported image format (`*/*`).
  pub fn smallest() -> Self {
    Self::to(ImageType::Wildcard)
  }
}

impl From<ImageType> for Convert {
  fn from(image_type: ImageType) -> Self {
    Self::to(image_type)
  }
}

/// Image resizing options.
///
/// This enum makes invalid `scale` combinations unrepresentable at compile
/// time. Images are never scaled up beyond their original dimensions.
///
/// Resizing counts as one additional compression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Resize {
  /// Scale proportionally to an exact width.
  ScaleWidth {
    /// Target width in pixels.
    width: u32,
  },
  /// Scale proportionally to an exact height.
  ScaleHeight {
    /// Target height in pixels.
    height: u32,
  },
  /// Scale proportionally to fit within `width` × `height`.
  Fit {
    /// Maximum width in pixels.
    width: u32,
    /// Maximum height in pixels.
    height: u32,
  },
  /// Scale proportionally and crop intelligently to exact `width` × `height`.
  Cover {
    /// Exact width in pixels.
    width: u32,
    /// Exact height in pixels.
    height: u32,
  },
  /// Intelligent thumbnailing that detects cut-out objects on plain backgrounds.
  Thumb {
    /// Target width in pixels.
    width: u32,
    /// Target height in pixels.
    height: u32,
  },
}

impl Resize {
  /// Scale proportionally to the given `width`.
  pub fn scale_width(width: u32) -> Self {
    Self::ScaleWidth { width }
  }

  /// Scale proportionally to the given `height`.
  pub fn scale_height(height: u32) -> Self {
    Self::ScaleHeight { height }
  }

  /// Scale proportionally to fit within `width` × `height`.
  pub fn fit(width: u32, height: u32) -> Self {
    Self::Fit { width, height }
  }

  /// Scale proportionally and crop intelligently to exact `width` × `height`.
  pub fn cover(width: u32, height: u32) -> Self {
    Self::Cover { width, height }
  }

  /// Create an intelligent thumbnail of `width` × `height`.
  pub fn thumb(width: u32, height: u32) -> Self {
    Self::Thumb { width, height }
  }
}

#[derive(Serialize)]
struct ResizeWire {
  method: &'static str,
  #[serde(skip_serializing_if = "Option::is_none")]
  width: Option<u32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  height: Option<u32>,
}

impl Serialize for Resize {
  fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: serde::Serializer,
  {
    let wire = match *self {
      Self::ScaleWidth { width } => ResizeWire {
        method: "scale",
        width: Some(width),
        height: None,
      },
      Self::ScaleHeight { height } => ResizeWire {
        method: "scale",
        width: None,
        height: Some(height),
      },
      Self::Fit { width, height } => ResizeWire {
        method: "fit",
        width: Some(width),
        height: Some(height),
      },
      Self::Cover { width, height } => ResizeWire {
        method: "cover",
        width: Some(width),
        height: Some(height),
      },
      Self::Thumb { width, height } => ResizeWire {
        method: "thumb",
        width: Some(width),
        height: Some(height),
      },
    };
    wire.serialize(serializer)
  }
}

/// Background color used when filling transparent areas during transformation.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Background {
  /// Solid white (`"white"`).
  White,
  /// Solid black (`"black"`).
  Black,
  /// Custom hexadecimal color (for example `"#800020"`).
  Hex(String),
}

impl Background {
  /// Create a hex background color, prepending `#` if omitted.
  pub fn hex(color: impl Into<String>) -> Self {
    let color = color.into();
    if color.starts_with('#') {
      Self::Hex(color)
    } else {
      Self::Hex(format!("#{color}"))
    }
  }
}

impl Serialize for Background {
  fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: serde::Serializer,
  {
    match self {
      Self::White => serializer.serialize_str("white"),
      Self::Black => serializer.serialize_str("black"),
      Self::Hex(hex) => serializer.serialize_str(hex),
    }
  }
}

/// Stylistic transformation options.
///
/// Required when converting a transparent image to a format that does not
/// support transparency (such as JPEG).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Transform {
  /// Background color to fill transparent areas with.
  pub background: Background,
}

impl Transform {
  /// Create a transform that fills transparent backgrounds with `background`.
  pub fn background(background: impl Into<Background>) -> Self {
    Self {
      background: background.into(),
    }
  }
}

impl From<Background> for Transform {
  fn from(background: Background) -> Self {
    Self::background(background)
  }
}

/// Metadata fields that Tinify can preserve from the uploaded image.
///
/// Preserving metadata does not count as an additional compression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Metadata {
  /// Copyright information (EXIF copyright tag / XMP rights tag).
  Copyright,
  /// Original creation date and time.
  Creation,
  /// GPS location data (JPEG only).
  Location,
}

/// Optional Access Control List (ACL) setting for Amazon S3 uploads.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum S3Acl {
  /// `public-read` (Tinify's default when `acl` is omitted).
  PublicRead,
  /// `private`.
  Private,
  /// `authenticated-read`.
  AuthenticatedRead,
  /// `no-acl` — prevents Tinify from sending an ACL header (required for S3
  /// buckets using Bucket Owner Enforced / ACLs disabled).
  NoAcl,
  /// Any other AWS canned ACL string.
  Custom(String),
}

impl Serialize for S3Acl {
  fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: serde::Serializer,
  {
    let value = match self {
      Self::PublicRead => "public-read",
      Self::Private => "private",
      Self::AuthenticatedRead => "authenticated-read",
      Self::NoAcl => "no-acl",
      Self::Custom(custom) => custom.as_str(),
    };
    serializer.serialize_str(value)
  }
}

/// Configuration for saving a compressed image directly to Amazon S3.
///
/// Storing an image counts as one additional compression.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct S3Store {
  /// AWS access key ID.
  pub aws_access_key_id: String,
  /// AWS secret access key.
  pub aws_secret_access_key: String,
  /// AWS region containing the bucket (for example `"us-west-1"`).
  pub region: String,
  /// Destination path in `<bucket>/<path>/<filename>` format.
  pub path: String,
  /// Optional canned ACL value.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub acl: Option<S3Acl>,
  /// Optional HTTP headers (for example `Cache-Control`).
  #[serde(skip_serializing_if = "BTreeMap::is_empty")]
  pub headers: BTreeMap<String, String>,
}

impl fmt::Debug for S3Store {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("S3Store")
      .field("aws_access_key_id", &self.aws_access_key_id)
      .field("aws_secret_access_key", &"[REDACTED]")
      .field("region", &self.region)
      .field("path", &self.path)
      .field("acl", &self.acl)
      .field("headers", &self.headers)
      .finish()
  }
}

impl S3Store {
  /// Create a new Amazon S3 store configuration.
  pub fn new(
    aws_access_key_id: impl Into<String>,
    aws_secret_access_key: impl Into<String>,
    region: impl Into<String>,
    path: impl Into<String>,
  ) -> Self {
    Self {
      aws_access_key_id: aws_access_key_id.into(),
      aws_secret_access_key: aws_secret_access_key.into(),
      region: region.into(),
      path: path.into(),
      acl: None,
      headers: BTreeMap::new(),
    }
  }

  /// Set the optional S3 canned ACL.
  pub fn acl(mut self, acl: S3Acl) -> Self {
    self.acl = Some(acl);
    self
  }

  /// Set the `Cache-Control` header on the stored object.
  pub fn cache_control(self, value: impl Into<String>) -> Self {
    self.header("Cache-Control", value)
  }

  /// Add an HTTP header on the stored object.
  pub fn header(
    mut self,
    name: impl Into<String>,
    value: impl Into<String>,
  ) -> Self {
    self.headers.insert(name.into(), value.into());
    self
  }

  /// Replace all HTTP headers on the stored object.
  pub fn headers(mut self, headers: BTreeMap<String, String>) -> Self {
    self.headers = headers;
    self
  }
}

/// Configuration for saving a compressed image directly to Google Cloud Storage.
///
/// Storing an image counts as one additional compression.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct GcsStore {
  /// OAuth2 access token generated for a GCP service account.
  pub gcp_access_token: String,
  /// Destination path in `<bucket>/<path>/<filename>` format.
  pub path: String,
  /// Optional HTTP headers (for example `Cache-Control`).
  #[serde(skip_serializing_if = "BTreeMap::is_empty")]
  pub headers: BTreeMap<String, String>,
}

impl fmt::Debug for GcsStore {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("GcsStore")
      .field("gcp_access_token", &"[REDACTED]")
      .field("path", &self.path)
      .field("headers", &self.headers)
      .finish()
  }
}

impl GcsStore {
  /// Create a new Google Cloud Storage store configuration.
  pub fn new(
    gcp_access_token: impl Into<String>,
    path: impl Into<String>,
  ) -> Self {
    Self {
      gcp_access_token: gcp_access_token.into(),
      path: path.into(),
      headers: BTreeMap::new(),
    }
  }

  /// Set the `Cache-Control` header on the stored object.
  pub fn cache_control(self, value: impl Into<String>) -> Self {
    self.header("Cache-Control", value)
  }

  /// Add an HTTP header on the stored object.
  pub fn header(
    mut self,
    name: impl Into<String>,
    value: impl Into<String>,
  ) -> Self {
    self.headers.insert(name.into(), value.into());
    self
  }

  /// Replace all HTTP headers on the stored object.
  pub fn headers(mut self, headers: BTreeMap<String, String>) -> Self {
    self.headers = headers;
    self
  }
}

/// Cloud storage destination for the Tinify `store` operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "service")]
#[non_exhaustive]
pub enum Store {
  /// Amazon S3 storage.
  #[serde(rename = "s3")]
  S3(S3Store),
  /// Google Cloud Storage.
  #[serde(rename = "gcs")]
  Gcs(GcsStore),
}

impl From<S3Store> for Store {
  fn from(store: S3Store) -> Self {
    Self::S3(store)
  }
}

impl From<GcsStore> for Store {
  fn from(store: GcsStore) -> Self {
    Self::Gcs(store)
  }
}

#[cfg(any(feature = "async", feature = "blocking", test))]
#[derive(Debug, Clone, Default, Serialize)]
pub(crate) struct Operations {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub(crate) resize: Option<Resize>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub(crate) convert: Option<Convert>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub(crate) transform: Option<Transform>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub(crate) preserve: Option<Vec<Metadata>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub(crate) store: Option<Store>,
}

#[cfg(any(feature = "async", feature = "blocking", test))]
impl Operations {
  pub(crate) fn is_empty(&self) -> bool {
    self.resize.is_none()
      && self.convert.is_none()
      && self.transform.is_none()
      && self.preserve.is_none()
      && self.store.is_none()
  }
}

#[cfg(test)]
mod tests {
  use serde_json::json;

  use super::*;

  #[test]
  fn serializes_resize_variants() {
    assert_eq!(
      serde_json::to_value(Resize::scale_width(400)).unwrap(),
      json!({ "method": "scale", "width": 400 })
    );
    assert_eq!(
      serde_json::to_value(Resize::scale_height(300)).unwrap(),
      json!({ "method": "scale", "height": 300 })
    );
    assert_eq!(
      serde_json::to_value(Resize::fit(150, 100)).unwrap(),
      json!({ "method": "fit", "width": 150, "height": 100 })
    );
    assert_eq!(
      serde_json::to_value(Resize::cover(200, 200)).unwrap(),
      json!({ "method": "cover", "width": 200, "height": 200 })
    );
    assert_eq!(
      serde_json::to_value(Resize::thumb(128, 128)).unwrap(),
      json!({ "method": "thumb", "width": 128, "height": 128 })
    );
  }

  #[test]
  fn serializes_convert_options() {
    assert_eq!(
      serde_json::to_value(Convert::to(ImageType::Avif)).unwrap(),
      json!({ "type": "image/avif" })
    );
    assert_eq!(
      serde_json::to_value(Convert::smallest_of([
        ImageType::Webp,
        ImageType::Png
      ]))
      .unwrap(),
      json!({ "type": ["image/webp", "image/png"] })
    );
    assert_eq!(
      serde_json::to_value(Convert::smallest()).unwrap(),
      json!({ "type": "*/*" })
    );
    assert_eq!(ImageType::Avif.mime_type(), "image/avif");
  }

  #[test]
  fn serializes_transform_and_background() {
    assert_eq!(
      serde_json::to_value(Transform::background(Background::White)).unwrap(),
      json!({ "background": "white" })
    );
    assert_eq!(
      serde_json::to_value(Transform::background(Background::Black)).unwrap(),
      json!({ "background": "black" })
    );
    assert_eq!(
      serde_json::to_value(Transform::background(Background::hex("800020")))
        .unwrap(),
      json!({ "background": "#800020" })
    );
    assert_eq!(
      serde_json::to_value(Transform::background(Background::hex("#000000")))
        .unwrap(),
      json!({ "background": "#000000" })
    );
  }

  #[test]
  fn serializes_s3_and_gcs_store_and_redacts_secrets() {
    let s3 = S3Store::new("AKIA", "SUPER_SECRET", "us-west-1", "bucket/a.jpg")
      .acl(S3Acl::NoAcl)
      .cache_control("public, max-age=31536000");
    let s3_dbg = format!("{s3:?}");
    assert!(!s3_dbg.contains("SUPER_SECRET"));
    assert!(s3_dbg.contains("[REDACTED]"));

    assert_eq!(
      serde_json::to_value(Store::from(s3)).unwrap(),
      json!({
        "service": "s3",
        "aws_access_key_id": "AKIA",
        "aws_secret_access_key": "SUPER_SECRET",
        "region": "us-west-1",
        "path": "bucket/a.jpg",
        "acl": "no-acl",
        "headers": {
          "Cache-Control": "public, max-age=31536000"
        }
      })
    );

    let gcs = GcsStore::new("GCP_TOKEN_SECRET", "bucket/b.webp");
    let gcs_dbg = format!("{gcs:?}");
    assert!(!gcs_dbg.contains("GCP_TOKEN_SECRET"));
    assert!(gcs_dbg.contains("[REDACTED]"));

    assert_eq!(
      serde_json::to_value(Store::from(gcs)).unwrap(),
      json!({
        "service": "gcs",
        "gcp_access_token": "GCP_TOKEN_SECRET",
        "path": "bucket/b.webp"
      })
    );
  }

  #[test]
  fn serializes_combined_operations() {
    let ops = Operations {
      resize: Some(Resize::fit(150, 100)),
      convert: Some(Convert::to(ImageType::Webp)),
      transform: Some(Transform::background(Background::White)),
      preserve: Some(vec![Metadata::Copyright, Metadata::Creation]),
      store: None,
    };
    assert!(!ops.is_empty());
    assert_eq!(
      serde_json::to_value(&ops).unwrap(),
      json!({
        "resize": { "method": "fit", "width": 150, "height": 100 },
        "convert": { "type": "image/webp" },
        "transform": { "background": "white" },
        "preserve": ["copyright", "creation"]
      })
    );
    assert!(Operations::default().is_empty());
  }
}
