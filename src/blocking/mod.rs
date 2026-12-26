//! Synchronous (blocking) Tinify API client.
//!
//! Enabled via the additive `blocking` Cargo feature:
//!
//! ```toml
//! [dependencies]
//! tinify-rs = { version = "2", features = ["blocking"] }
//! ```

mod client;
mod source;

pub use self::client::Client;
pub use self::client::ClientBuilder;
pub use self::source::Source;
