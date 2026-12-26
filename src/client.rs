use std::fmt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use reqwest::Method;
use reqwest::Proxy;
use reqwest::header::CONTENT_TYPE;
use reqwest::header::HeaderMap;
use reqwest::header::HeaderValue;
use reqwest::header::USER_AGENT;
use serde::Serialize;
use url::Url;

use crate::config::ClientSettings;
use crate::config::build_user_agent;
use crate::error::Result;
use crate::error::TinifyError;
use crate::protocol::CompressionCounter;
use crate::protocol::error_from_response;
use crate::protocol::map_validate_result;
use crate::protocol::parse_compression_count;
use crate::protocol::parse_shrink_info;
use crate::protocol::parse_shrink_location;
use crate::protocol::resolve_location;
use crate::protocol::shrink_url;
use crate::protocol::shrink_url_payload;
use crate::source::Source;

enum RequestBody {
  Empty,
  Json(Vec<u8>),
  Binary(Vec<u8>),
}

struct ClientInner {
  http: reqwest::Client,
  api_key: String,
  endpoint: Url,
  user_agent: HeaderValue,
  timeout: Duration,
  retries: usize,
  retry_delay: Duration,
  compression_count: CompressionCounter,
}

/// Reusable, thread-safe asynchronous client for the Tinify API.
///
/// Cloning a `Client` is cheap and shares the underlying connection pool and
/// tracked monthly compression count.
#[derive(Clone)]
pub struct Client {
  inner: Arc<ClientInner>,
}

impl fmt::Debug for Client {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Client")
      .field("api_key", &"[REDACTED]")
      .field("endpoint", &self.inner.endpoint.as_str())
      .field("timeout", &self.inner.timeout)
      .field("retries", &self.inner.retries)
      .field("retry_delay", &self.inner.retry_delay)
      .field("compression_count", &self.inner.compression_count.get())
      .finish()
  }
}

impl Client {
  /// Create a new Tinify client with default settings.
  pub fn new(api_key: impl Into<String>) -> Result<Self> {
    Self::builder(api_key).build()
  }

  /// Create a [`ClientBuilder`] for customizing proxy, timeout, retries,
  /// user-agent app identifier, endpoint, or HTTP client.
  pub fn builder(api_key: impl Into<String>) -> ClientBuilder {
    ClientBuilder {
      settings: ClientSettings::new(api_key.into()),
      http_client: None,
    }
  }

  /// Returns the latest monthly compression count reported by Tinify via the
  /// `Compression-Count` response header.
  pub fn compression_count(&self) -> Option<u64> {
    self.inner.compression_count.get()
  }

  /// Validate the API key and network connectivity by sending an empty request
  /// to `POST /shrink`.
  ///
  /// On success, [`Client::compression_count`] is updated if the API returned
  /// the header.
  pub async fn validate(&self) -> Result<()> {
    let url = shrink_url(&self.inner.endpoint)?;
    let result = self
      .send_with_retry(Method::POST, url, RequestBody::Empty)
      .await
      .map(|_| ());
    map_validate_result(result)
  }

  /// Upload and compress an image from a local file path.
  ///
  /// The returned [`Source`] is lazy and reusable: the compressed image is only
  /// downloaded when [`Source::result`], [`Source::to_buffer`], or
  /// [`Source::to_file`] is called.
  pub async fn from_file(&self, path: impl AsRef<Path>) -> Result<Source> {
    let data = tokio::fs::read(path).await?;
    self.shrink(RequestBody::Binary(data)).await
  }

  /// Upload and compress an image from an in-memory byte slice.
  pub async fn from_buffer(&self, buffer: impl AsRef<[u8]>) -> Result<Source> {
    self
      .shrink(RequestBody::Binary(buffer.as_ref().to_vec()))
      .await
  }

  /// Instruct Tinify to download and compress an image from a public URL.
  pub async fn from_url(&self, url: impl Into<String>) -> Result<Source> {
    let payload = shrink_url_payload(url.into());
    let body = serde_json::to_vec(&payload)?;
    self.shrink(RequestBody::Json(body)).await
  }

  async fn shrink(&self, body: RequestBody) -> Result<Source> {
    let url = shrink_url(&self.inner.endpoint)?;
    let (headers, response_body) =
      self.send_with_retry(Method::POST, url, body).await?;
    let location = parse_shrink_location(&headers, &self.inner.endpoint)?;
    let shrink_info = parse_shrink_info(&response_body);
    Ok(Source::new(self.clone(), location, shrink_info))
  }

  pub(crate) async fn get_output(
    &self,
    location: &str,
  ) -> Result<(HeaderMap, Vec<u8>)> {
    let url = resolve_location(&self.inner.endpoint, location)?;
    self
      .send_with_retry(Method::GET, url, RequestBody::Empty)
      .await
  }

  pub(crate) async fn post_operations<T: Serialize>(
    &self,
    location: &str,
    operations: &T,
  ) -> Result<(HeaderMap, Vec<u8>)> {
    let url = resolve_location(&self.inner.endpoint, location)?;
    let body = serde_json::to_vec(operations)?;
    self
      .send_with_retry(Method::POST, url, RequestBody::Json(body))
      .await
  }

  async fn send_with_retry(
    &self,
    method: Method,
    url: Url,
    body: RequestBody,
  ) -> Result<(HeaderMap, Vec<u8>)> {
    for attempt in 0..=self.inner.retries {
      if attempt > 0 && !self.inner.retry_delay.is_zero() {
        tokio::time::sleep(self.inner.retry_delay).await;
      }

      let mut request = self
        .inner
        .http
        .request(method.clone(), url.clone())
        .basic_auth("api", Some(&self.inner.api_key))
        .header(USER_AGENT, self.inner.user_agent.clone())
        .timeout(self.inner.timeout);

      request = match &body {
        RequestBody::Empty => request,
        RequestBody::Json(bytes) => request
          .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
          .body(bytes.clone()),
        RequestBody::Binary(bytes) => request.body(bytes.clone()),
      };

      let response = match request.send().await {
        Ok(response) => response,
        Err(err) if attempt < self.inner.retries => {
          let _ = err;
          continue;
        }
        Err(err) => return Err(TinifyError::ConnectionError(err)),
      };

      let status = response.status();
      let headers = response.headers().clone();
      if let Some(count) = parse_compression_count(&headers) {
        self.inner.compression_count.update(count);
      }

      let bytes = match response.bytes().await {
        Ok(bytes) => bytes,
        Err(err) if attempt < self.inner.retries => {
          let _ = err;
          continue;
        }
        Err(err) => return Err(TinifyError::ConnectionError(err)),
      };

      if status.is_success() {
        return Ok((headers, bytes.to_vec()));
      }

      if status.is_server_error() && attempt < self.inner.retries {
        continue;
      }

      let text = String::from_utf8_lossy(&bytes);
      return Err(error_from_response(status, &text));
    }

    unreachable!("retry loop always returns on the final attempt")
  }
}

/// Builder for configuring an asynchronous [`Client`].
pub struct ClientBuilder {
  settings: ClientSettings,
  http_client: Option<reqwest::Client>,
}

impl fmt::Debug for ClientBuilder {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("ClientBuilder")
      .field("settings", &self.settings)
      .field("has_custom_http_client", &self.http_client.is_some())
      .finish()
  }
}

impl ClientBuilder {
  /// Route all requests through an HTTP/HTTPS proxy URL (optionally including
  /// credentials such as `http://user:pass@192.168.0.1:8080`).
  pub fn proxy(mut self, proxy: impl Into<String>) -> Self {
    self.settings.proxy = Some(proxy.into());
    self
  }

  /// Append a custom application identifier to the `User-Agent` header.
  pub fn app_identifier(mut self, identifier: impl Into<String>) -> Self {
    self.settings.app_identifier = Some(identifier.into());
    self
  }

  /// Set the per-request timeout (defaults to 300 seconds).
  pub fn timeout(mut self, timeout: Duration) -> Self {
    self.settings.timeout = timeout;
    self
  }

  /// Set the number of automatic retries on transient connection or `5xx`
  /// server errors (defaults to `1`).
  pub fn retries(mut self, retries: usize) -> Self {
    self.settings.retries = retries;
    self
  }

  /// Set the delay between retry attempts (defaults to 500 ms).
  pub fn retry_delay(mut self, delay: Duration) -> Self {
    self.settings.retry_delay = delay;
    self
  }

  /// Override the API endpoint URL (defaults to `https://api.tinify.com`).
  pub fn endpoint(mut self, endpoint: impl Into<String>) -> Self {
    self.settings.endpoint = endpoint.into();
    self
  }

  /// Provide a pre-configured `reqwest::Client`.
  ///
  /// When set, the client's own proxy/TLS configuration is used; `proxy()` is
  /// ignored. Per-request authentication, `User-Agent`, and timeout are still
  /// applied.
  pub fn http_client(mut self, client: reqwest::Client) -> Self {
    self.http_client = Some(client);
    self
  }

  /// Build the [`Client`].
  pub fn build(self) -> Result<Client> {
    let endpoint = self.settings.validate()?;
    let user_agent_str =
      build_user_agent(self.settings.app_identifier.as_deref());
    let user_agent = HeaderValue::from_str(&user_agent_str).map_err(|err| {
      TinifyError::Config(format!("invalid User-Agent app identifier: {err}"))
    })?;

    let http = match self.http_client {
      Some(client) => client,
      None => {
        let mut builder =
          reqwest::Client::builder().timeout(self.settings.timeout);
        if let Some(proxy_url) = self.settings.proxy.as_deref() {
          let proxy = Proxy::all(proxy_url).map_err(|err| {
            TinifyError::Config(format!("invalid proxy URL: {err}"))
          })?;
          builder = builder.proxy(proxy);
        }
        builder.build().map_err(|err| {
          TinifyError::Config(format!("failed to build HTTP client: {err}"))
        })?
      }
    };

    Ok(Client {
      inner: Arc::new(ClientInner {
        http,
        api_key: self.settings.api_key,
        endpoint,
        user_agent,
        timeout: self.settings.timeout,
        retries: self.settings.retries,
        retry_delay: self.settings.retry_delay,
        compression_count: CompressionCounter::default(),
      }),
    })
  }
}
