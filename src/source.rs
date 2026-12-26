use std::path::Path;

use crate::client::Client;
use crate::error::Result;
use crate::options::Convert;
use crate::options::Metadata;
use crate::options::Operations;
use crate::options::Resize;
use crate::options::Store;
use crate::options::Transform;
use crate::protocol::parse_result_meta;
use crate::result::Output;
use crate::result::ResultMeta;
use crate::result::ShrinkInfo;

/// A lazy, reusable handle to a compressed image hosted on Tinify.
///
/// Each combinator ([`Source::resize`], [`Source::convert`],
/// [`Source::transform`], [`Source::preserve`]) returns a new `Source` with
/// the updated options without mutating the original, so you can upload an
/// image once and produce multiple outputs (for example an original, a
/// thumbnail, and a WebP version).
#[derive(Debug, Clone)]
pub struct Source {
  client: Client,
  location: String,
  shrink_info: Option<ShrinkInfo>,
  operations: Operations,
}

impl Source {
  pub(crate) fn new(
    client: Client,
    location: String,
    shrink_info: Option<ShrinkInfo>,
  ) -> Self {
    Self {
      client,
      location,
      shrink_info,
      operations: Operations::default(),
    }
  }

  /// URL of the compressed image returned in the `Location` header.
  pub fn location(&self) -> &str {
    &self.location
  }

  /// Optional JSON summary returned by `POST /shrink`.
  pub fn shrink_info(&self) -> Option<&ShrinkInfo> {
    self.shrink_info.as_ref()
  }

  /// Return a new `Source` configured to resize the image.
  pub fn resize(&self, resize: Resize) -> Self {
    let mut next = self.clone();
    next.operations.resize = Some(resize);
    next
  }

  /// Return a new `Source` configured to convert the image format.
  pub fn convert(&self, convert: impl Into<Convert>) -> Self {
    let mut next = self.clone();
    next.operations.convert = Some(convert.into());
    next
  }

  /// Return a new `Source` configured to apply a background transform.
  pub fn transform(&self, transform: impl Into<Transform>) -> Self {
    let mut next = self.clone();
    next.operations.transform = Some(transform.into());
    next
  }

  /// Return a new `Source` configured to preserve the given metadata fields.
  ///
  /// Passing an empty iterator clears any previously configured `preserve`
  /// option.
  pub fn preserve(&self, metadata: impl IntoIterator<Item = Metadata>) -> Self {
    let mut next = self.clone();
    let items: Vec<Metadata> = metadata.into_iter().collect();
    next.operations.preserve =
      if items.is_empty() { None } else { Some(items) };
    next
  }

  /// Execute any pending operations and download the image together with its
  /// response metadata.
  pub async fn result(&self) -> Result<Output> {
    let (headers, bytes) = if self.operations.is_empty() {
      self.client.get_output(&self.location).await?
    } else {
      self
        .client
        .post_operations(&self.location, &self.operations)
        .await?
    };
    let meta = parse_result_meta(&headers);
    Ok(Output::new(bytes, meta))
  }

  /// Execute any pending operations and return the resulting image bytes.
  pub async fn to_buffer(&self) -> Result<Vec<u8>> {
    Ok(self.result().await?.into_bytes())
  }

  /// Execute any pending operations and write the resulting image to `path`.
  pub async fn to_file(&self, path: impl AsRef<Path>) -> Result<()> {
    let output = self.result().await?;
    output.write_to_file_async(path).await
  }

  /// Execute any pending operations and store the resulting image directly in
  /// Amazon S3 or Google Cloud Storage without downloading it locally.
  pub async fn store(&self, store: impl Into<Store>) -> Result<ResultMeta> {
    let mut ops = self.operations.clone();
    ops.store = Some(store.into());
    let (headers, _) =
      self.client.post_operations(&self.location, &ops).await?;
    Ok(parse_result_meta(&headers))
  }
}
