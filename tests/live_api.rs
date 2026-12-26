//! Ignored live integration tests against `https://api.tinify.com`.
//!
//! Run with:
//! `cargo test --test live_api -- --ignored`
//!
//! Requires `TINIFY_API_KEY` or `KEY` in the environment or `.env` file.

#![cfg(feature = "async")]

use std::env;

use tempfile::tempdir;

use tinify::Client;
use tinify::Convert;
use tinify::ImageType;
use tinify::Metadata;
use tinify::Resize;
use tinify::Result;

fn load_api_key() -> String {
  dotenvy::dotenv().ok();
  env::var("TINIFY_API_KEY")
    .or_else(|_| env::var("KEY"))
    .expect("set TINIFY_API_KEY or KEY to run ignored live API tests")
}

#[tokio::test]
#[ignore = "requires TINIFY_API_KEY or KEY in environment/.env"]
async fn live_compress_resize_convert_and_preserve() -> Result<()> {
  let client = Client::new(load_api_key())?;
  client.validate().await?;
  assert!(client.compression_count().is_some());

  let dir = tempdir()?;
  let optimized = dir.path().join("optimized.jpg");
  let source = client.from_file("tmp_image.jpg").await?;
  source.to_file(&optimized).await?;

  let orig_len = std::fs::metadata("tmp_image.jpg")?.len();
  let opt_len = std::fs::metadata(&optimized)?.len();
  assert!(opt_len > 0 && opt_len < orig_len);

  let resized = source.resize(Resize::scale_width(400)).to_buffer().await?;
  let dim = imagesize::blob_size(&resized).expect("valid resized image");
  assert_eq!((dim.width, dim.height), (400, 200));

  let converted = source
    .convert(Convert::smallest_of([ImageType::Avif, ImageType::Webp]))
    .preserve([Metadata::Copyright])
    .result()
    .await?;
  assert!(!converted.data().is_empty());
  assert!(matches!(converted.extension(), Some("avif" | "webp")));

  Ok(())
}
