//! # tinify-rs
//!
//! A modern Rust client for the [Tinify API](https://tinypng.com/developers/reference)
//! (used by [TinyPNG](https://tinypng.com) and [TinyJPG](https://tinyjpg.com)).
//!
//! Supports compressing, resizing, converting (including AVIF, WebP, JPEG, and
//! PNG), transforming transparent backgrounds, preserving metadata, storing
//! directly to Amazon S3 or Google Cloud Storage, validating API keys, and
//! tracking monthly compression counts.
//!
//! ## Async usage (default)
//!
//! ```no_run
//! # #[cfg(feature = "async")]
//! # async fn run() -> tinify::Result<()> {
//! use tinify::Client;
//! use tinify::ImageType;
//! use tinify::Metadata;
//! use tinify::Resize;
//!
//! let client = Client::new("YOUR_API_KEY")?;
//! let source = client.from_file("unoptimized.png").await?;
//!
//! // Reuse the uploaded source for multiple outputs:
//! source.to_file("optimized.png").await?;
//! source
//!   .resize(Resize::fit(300, 200))
//!   .convert(ImageType::Webp)
//!   .preserve([Metadata::Copyright])
//!   .to_file("thumbnail.webp")
//!   .await?;
//!
//! println!("Compressions this month: {:?}", client.compression_count());
//! # Ok(())
//! # }
//! ```
//!
//! ## Blocking usage (`features = ["blocking"]`)
//!
//! ```no_run
//! # #[cfg(feature = "blocking")]
//! # fn run() -> tinify::Result<()> {
//! use tinify::blocking::Client;
//!
//! let client = Client::new("YOUR_API_KEY")?;
//! client.from_file("unoptimized.jpg")?.to_file("optimized.jpg")?;
//! # Ok(())
//! # }
//! ```

#![warn(missing_docs)]

#[cfg(feature = "blocking")]
pub mod blocking;
#[cfg(any(feature = "async", feature = "blocking"))]
mod config;
pub mod error;
pub mod options;
#[cfg(any(feature = "async", feature = "blocking"))]
mod protocol;
pub mod result;

#[cfg(feature = "async")]
mod client;
#[cfg(feature = "async")]
mod source;

#[cfg(feature = "async")]
pub use crate::client::Client;
#[cfg(feature = "async")]
pub use crate::client::ClientBuilder;
pub use crate::error::Result;
pub use crate::error::TinifyError;
pub use crate::error::UpstreamError;
pub use crate::options::Background;
pub use crate::options::Convert;
pub use crate::options::GcsStore;
pub use crate::options::ImageType;
pub use crate::options::Metadata;
pub use crate::options::Resize;
pub use crate::options::S3Acl;
pub use crate::options::S3Store;
pub use crate::options::Store;
pub use crate::options::Transform;
pub use crate::result::ImageSummary;
pub use crate::result::Output;
pub use crate::result::ResultMeta;
pub use crate::result::ShrinkInfo;
pub use crate::result::ShrinkOutputSummary;
#[cfg(feature = "async")]
pub use crate::source::Source;
