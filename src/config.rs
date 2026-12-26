use std::fmt;
use std::time::Duration;

use url::Url;

use crate::error::Result;
use crate::error::TinifyError;

pub(crate) const DEFAULT_API_ENDPOINT: &str = "https://api.tinify.com";
pub(crate) const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);
pub(crate) const DEFAULT_RETRIES: usize = 1;
pub(crate) const DEFAULT_RETRY_DELAY: Duration = Duration::from_millis(500);

pub(crate) struct ClientSettings {
  pub(crate) api_key: String,
  pub(crate) endpoint: String,
  pub(crate) proxy: Option<String>,
  pub(crate) app_identifier: Option<String>,
  pub(crate) timeout: Duration,
  pub(crate) retries: usize,
  pub(crate) retry_delay: Duration,
}

impl ClientSettings {
  pub(crate) fn new(api_key: String) -> Self {
    Self {
      api_key,
      endpoint: DEFAULT_API_ENDPOINT.to_string(),
      proxy: None,
      app_identifier: None,
      timeout: DEFAULT_TIMEOUT,
      retries: DEFAULT_RETRIES,
      retry_delay: DEFAULT_RETRY_DELAY,
    }
  }

  pub(crate) fn validate(&self) -> Result<Url> {
    if self.api_key.trim().is_empty() {
      return Err(TinifyError::Config(
        "Tinify API key must not be empty".to_string(),
      ));
    }
    Url::parse(&self.endpoint).map_err(|err| {
      TinifyError::Config(format!("invalid API endpoint URL: {err}"))
    })
  }
}

impl fmt::Debug for ClientSettings {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let proxy = self.proxy.as_deref().map(redact_proxy);
    f.debug_struct("ClientSettings")
      .field("api_key", &"[REDACTED]")
      .field("endpoint", &self.endpoint)
      .field("proxy", &proxy)
      .field("app_identifier", &self.app_identifier)
      .field("timeout", &self.timeout)
      .field("retries", &self.retries)
      .field("retry_delay", &self.retry_delay)
      .finish()
  }
}

pub(crate) fn redact_proxy(proxy: &str) -> &'static str {
  if let Ok(url) = Url::parse(proxy) {
    if !url.username().is_empty() || url.password().is_some() {
      "[REDACTED]"
    } else {
      "<configured>"
    }
  } else {
    "[REDACTED]"
  }
}

pub(crate) fn build_user_agent(app_identifier: Option<&str>) -> String {
  let base = concat!("Tinify-rs/", env!("CARGO_PKG_VERSION"));
  match app_identifier.map(str::trim).filter(|s| !s.is_empty()) {
    Some(app) => format!("{base} {app}"),
    None => base.to_string(),
  }
}
