# Tinify API client for Rust 🦀

<p align="center">
  <a href="https://github.com/Danieroner/tinify-rs/actions">
    <img alt="CI Status" src="https://github.com/Danieroner/tinify-rs/actions/workflows/ci.yml/badge.svg" />
  </a>
  <a href="https://crates.io/crates/tinify-rs">
    <img alt="Crate Version" src="https://img.shields.io/crates/v/tinify-rs.svg" />
  </a>
</p>

A modern Rust 2024 client for the [Tinify API](https://tinypng.com/developers/reference), used by [TinyPNG](https://tinypng.com) and [TinyJPG](https://tinyjpg.com).

## Features

- [x] Compressing AVIF, WebP, JPEG, and PNG images (from file, buffer, or URL)
- [x] Resizing images (`scale` width/height, `fit`, `cover`, `thumb`) with compile-time safe options
- [x] Converting images (single format, smallest of multiple, or wildcard `*/*`, including AVIF)
- [x] Transforming transparent backgrounds (`white`, `black`, or hex color)
- [x] Preserving metadata (`copyright`, `creation`, `location`)
- [x] Saving directly to Amazon S3 (including optional `acl` and `headers`)
- [x] Saving directly to Google Cloud Storage (including optional `headers`)
- [x] API key validation and automatic `Compression-Count` tracking
- [x] Response metadata (`width`, `height`, `size`, `media_type`, `extension`, `location`)
- [x] Lazy, reusable `Source` handles (upload once, produce multiple outputs)
- [x] Async (`tinify::Client`, default) and additive blocking (`tinify::blocking::Client`) APIs
- [x] Configurable HTTP proxy, `User-Agent` app identifier, timeout, custom `reqwest::Client`, and automatic retries
- [x] Full Tinify error taxonomy (`AccountError`, `ClientError`, `ServerError`, `ConnectionError`)
- [x] `rustls` TLS by default (zero OpenSSL system dependency), with optional `native-tls`

## Installation

Add `tinify-rs` to your `Cargo.toml` (requires Rust 1.85+ / Edition 2024):

```toml
# Async client with rustls (default)
[dependencies]
tinify-rs = "2.0.0"

# Add the blocking client (additive — both async and blocking work together)
[dependencies]
tinify-rs = { version = "2.0.0", features = ["blocking"] }

# Blocking-only client with rustls
[dependencies]
tinify-rs = { version = "2.0.0", default-features = false, features = ["blocking", "rustls"] }

# Use OS-native TLS instead of rustls
[dependencies]
tinify-rs = { version = "2.0.0", default-features = false, features = ["async", "native-tls"] }
```

## Quick Start

Get an API key from <https://tinypng.com/developers>.

### Async (default)

```rust
use tinify::Background;
use tinify::Client;
use tinify::Convert;
use tinify::ImageType;
use tinify::Metadata;
use tinify::Resize;
use tinify::Result;
use tinify::Transform;

#[tokio::main]
async fn main() -> Result<()> {
  let client = Client::new("YOUR_API_KEY")?;

  // Validate key and read monthly usage count:
  client.validate().await?;
  println!("Used this month: {:?}", client.compression_count());

  // Upload once — Source is lazy and reusable:
  let source = client.from_file("./unoptimized.png").await?;

  // Save the compressed original:
  source.to_file("./optimized.png").await?;

  // Resize, convert to the smallest of AVIF/WebP, and preserve metadata:
  let best = source
    .resize(Resize::fit(300, 200))
    .convert(Convert::smallest_of([ImageType::Avif, ImageType::Webp]))
    .preserve([Metadata::Copyright, Metadata::Creation])
    .result()
    .await?;

  let ext = best.extension().unwrap_or("bin");
  best.write_to_file_async(format!("./thumbnail.{ext}")).await?;

  // Convert transparent PNG to JPEG with a solid background:
  source
    .convert(ImageType::Jpeg)
    .transform(Transform::background(Background::hex("#800020")))
    .to_file("./solid.jpg")
    .await?;

  Ok(())
}
```

### Blocking

```rust
use tinify::ImageType;
use tinify::Resize;
use tinify::Result;
use tinify::blocking::Client;

fn main() -> Result<()> {
  let client = Client::new("YOUR_API_KEY")?;

  let source = client.from_file("./unoptimized.jpg")?;
  source
    .resize(Resize::scale_width(400))
    .convert(ImageType::Webp)
    .to_file("./optimized.webp")?;

  Ok(())
}
```

### Saving to Amazon S3 or Google Cloud Storage

Storing directly to S3 or GCS never downloads the image bytes locally:

```rust
use tinify::Client;
use tinify::GcsStore;
use tinify::Result;
use tinify::S3Acl;
use tinify::S3Store;

async fn upload(client: &Client) -> Result<()> {
  let source = client.from_file("./large.jpg").await?;

  let s3_meta = source
    .store(
      S3Store::new(
        "AWS_ACCESS_KEY_ID",
        "AWS_SECRET_ACCESS_KEY",
        "us-west-1",
        "example-bucket/my-images/optimized.jpg",
      )
      .acl(S3Acl::NoAcl)
      .cache_control("public, max-age=31536000"),
    )
    .await?;
  println!("S3 URL: {:?}", s3_meta.location());

  let gcs_meta = source
    .store(
      GcsStore::new("GCP_ACCESS_TOKEN", "example-bucket/my-images/optimized.jpg")
        .cache_control("public, max-age=31536000"),
    )
    .await?;
  println!("GCS URL: {:?}", gcs_meta.location());

  Ok(())
}
```

For S3-compatible providers (Cloudflare R2, Backblaze B2, DigitalOcean Spaces, Wasabi, etc.) or Azure Blob Storage, call `source.to_buffer().await?` and upload the bytes using your preferred storage SDK.

### Client Configuration

```rust
use std::time::Duration;

use tinify::Client;
use tinify::Result;

fn configured_client() -> Result<Client> {
  Client::builder("YOUR_API_KEY")
    .proxy("http://user:pass@192.168.0.1:8080")
    .app_identifier("my-app/1.0")
    .timeout(Duration::from_secs(60))
    .retries(2)
    .retry_delay(Duration::from_millis(500))
    .build()
}
```

### Error Handling

```rust
use tinify::TinifyError;

fn handle_error(err: TinifyError) {
  match err {
    TinifyError::AccountError { status, upstream } => {
      eprintln!("Account/quota error ({status}): {}", upstream.message);
    }
    TinifyError::ClientError { status, upstream } => {
      eprintln!("Invalid request ({status}): {}", upstream.message);
    }
    TinifyError::ServerError { status, upstream } => {
      eprintln!("Temporary Tinify error ({status}): {}", upstream.message);
    }
    TinifyError::ConnectionError(source) => {
      eprintln!("Network error: {source}");
    }
    other => eprintln!("Error: {other}"),
  }
}
```

## Running Tests

Unit, mock integration, and doc tests run completely offline without an API key:

```sh
cargo test --all-features
cargo test --no-default-features --features blocking,rustls
```

To run the ignored live API test against `https://api.tinify.com`, set `TINIFY_API_KEY` (or `KEY` in `.env`) and run:

```sh
cargo test --test live_api -- --ignored
```

## License

MIT — see [LICENSE.md](LICENSE.md).
