#![cfg(feature = "async")]

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::json;
use tempfile::tempdir;
use wiremock::Mock;
use wiremock::MockServer;
use wiremock::Request;
use wiremock::Respond;
use wiremock::ResponseTemplate;
use wiremock::matchers::body_json;
use wiremock::matchers::header;
use wiremock::matchers::header_exists;
use wiremock::matchers::method;
use wiremock::matchers::path;

use tinify::Background;
use tinify::Client;
use tinify::Convert;
use tinify::GcsStore;
use tinify::ImageType;
use tinify::Metadata;
use tinify::Resize;
use tinify::S3Acl;
use tinify::S3Store;
use tinify::TinifyError;
use tinify::Transform;

const AUTH_HEADER: &str = "Basic YXBpOnRlc3Qta2V5"; // base64("api:test-key")

fn test_client(server: &MockServer) -> Client {
  Client::builder("test-key")
    .endpoint(server.uri())
    .retries(0)
    .retry_delay(Duration::ZERO)
    .build()
    .expect("client builds")
}

#[tokio::test]
async fn validate_handles_400_429_and_401() {
  let server = MockServer::start().await;
  Mock::given(method("POST"))
    .and(path("/shrink"))
    .and(header("authorization", AUTH_HEADER))
    .respond_with(
      ResponseTemplate::new(400)
        .insert_header("Compression-Count", "12")
        .set_body_json(json!({
          "error": "InputMissing",
          "message": "Input file is empty"
        })),
    )
    .expect(1)
    .mount(&server)
    .await;

  let client = test_client(&server);
  assert_eq!(client.compression_count(), None);
  client.validate().await.expect("400 counts as valid key");
  assert_eq!(client.compression_count(), Some(12));

  let server_429 = MockServer::start().await;
  Mock::given(method("POST"))
    .and(path("/shrink"))
    .respond_with(
      ResponseTemplate::new(429)
        .insert_header("Compression-Count", "500")
        .set_body_json(json!({
          "error": "TooManyRequests",
          "message": "Your monthly limit has been exceeded"
        })),
    )
    .expect(1)
    .mount(&server_429)
    .await;

  let client_429 = test_client(&server_429);
  client_429
    .validate()
    .await
    .expect("429 counts as valid key");
  assert_eq!(client_429.compression_count(), Some(500));

  let server_401 = MockServer::start().await;
  Mock::given(method("POST"))
    .and(path("/shrink"))
    .respond_with(ResponseTemplate::new(401).set_body_json(json!({
      "error": "Unauthorized",
      "message": "Credentials are invalid"
    })))
    .expect(1)
    .mount(&server_401)
    .await;

  let err = test_client(&server_401)
    .validate()
    .await
    .expect_err("401 must fail validation");
  assert!(matches!(err, TinifyError::AccountError { status: 401, .. }));
}

#[tokio::test]
async fn from_file_and_to_file_send_auth_and_user_agent() {
  let server = MockServer::start().await;
  let dir = tempdir().unwrap();
  let input_path = dir.path().join("input.png");
  let output_path = dir.path().join("output.png");
  let input_bytes = b"fake-png-input".to_vec();
  let output_bytes = b"compressed-png".to_vec();
  tokio::fs::write(&input_path, &input_bytes).await.unwrap();

  Mock::given(method("POST"))
    .and(path("/shrink"))
    .and(header("authorization", AUTH_HEADER))
    .and(header(
      "user-agent",
      format!("Tinify-rs/{} my-app/1.0", env!("CARGO_PKG_VERSION")),
    ))
    .respond_with(
      ResponseTemplate::new(201)
        .insert_header("Location", format!("{}/output/abc123", server.uri()))
        .insert_header("Compression-Count", "7")
        .set_body_json(json!({
          "input": { "size": input_bytes.len(), "type": "image/png" },
          "output": { "size": output_bytes.len(), "type": "image/png", "ratio": 0.9 }
        })),
    )
    .expect(1)
    .mount(&server)
    .await;

  Mock::given(method("GET"))
    .and(path("/output/abc123"))
    .and(header("authorization", AUTH_HEADER))
    .and(header_exists("user-agent"))
    .respond_with(
      ResponseTemplate::new(200)
        .insert_header("Compression-Count", "7")
        .insert_header("Content-Type", "image/png")
        .insert_header("Image-Width", "640")
        .insert_header("Image-Height", "480")
        .set_body_bytes(output_bytes.clone()),
    )
    .expect(1)
    .mount(&server)
    .await;

  let client = Client::builder("test-key")
    .endpoint(server.uri())
    .app_identifier("my-app/1.0")
    .retries(0)
    .build()
    .unwrap();

  let source = client.from_file(&input_path).await.unwrap();
  assert_eq!(source.location(), format!("{}/output/abc123", server.uri()));
  assert_eq!(
    source
      .shrink_info()
      .and_then(|i| i.input.as_ref())
      .and_then(|i| i.media_type.as_deref()),
    Some("image/png")
  );
  source.to_file(&output_path).await.unwrap();

  let written = tokio::fs::read(&output_path).await.unwrap();
  assert_eq!(written, output_bytes);
  assert_eq!(client.compression_count(), Some(7));
}

#[tokio::test]
async fn source_is_lazy_and_reusable_without_redundant_get() {
  let server = MockServer::start().await;

  Mock::given(method("POST"))
    .and(path("/shrink"))
    .and(body_json(json!({
      "source": { "url": "https://example.com/photo.png" }
    })))
    .respond_with(
      ResponseTemplate::new(201)
        .insert_header("Location", "/output/reusable")
        .insert_header("Compression-Count", "1")
        .set_body_json(json!({
          "output": { "size": 30734, "type": "image/png" }
        })),
    )
    .expect(1)
    .mount(&server)
    .await;

  // Expect ZERO GET requests when only transformed outputs are fetched.
  Mock::given(method("GET"))
    .and(path("/output/reusable"))
    .respond_with(ResponseTemplate::new(500))
    .expect(0)
    .mount(&server)
    .await;

  Mock::given(method("POST"))
    .and(path("/output/reusable"))
    .and(body_json(json!({
      "resize": { "method": "fit", "width": 150, "height": 100 }
    })))
    .respond_with(
      ResponseTemplate::new(200)
        .insert_header("Compression-Count", "2")
        .insert_header("Content-Type", "image/png")
        .insert_header("Image-Width", "150")
        .insert_header("Image-Height", "85")
        .set_body_bytes(b"thumb".to_vec()),
    )
    .expect(1)
    .mount(&server)
    .await;

  Mock::given(method("POST"))
    .and(path("/output/reusable"))
    .and(body_json(json!({
      "convert": { "type": ["image/avif", "image/webp"] },
      "transform": { "background": "#800020" },
      "preserve": ["copyright", "creation", "location"]
    })))
    .respond_with(
      ResponseTemplate::new(200)
        .insert_header("Compression-Count", "3")
        .insert_header("Content-Type", "image/avif")
        .insert_header("Image-Width", "530")
        .insert_header("Image-Height", "300")
        .set_body_bytes(b"avif-bytes".to_vec()),
    )
    .expect(1)
    .mount(&server)
    .await;

  let client = test_client(&server);
  let source = client
    .from_url("https://example.com/photo.png")
    .await
    .unwrap();

  let thumb = source
    .resize(Resize::fit(150, 100))
    .to_buffer()
    .await
    .unwrap();
  assert_eq!(thumb, b"thumb");

  let converted = source
    .convert(Convert::smallest_of([ImageType::Avif, ImageType::Webp]))
    .transform(Transform::background(Background::hex("800020")))
    .preserve([Metadata::Copyright, Metadata::Creation, Metadata::Location])
    .result()
    .await
    .unwrap();
  assert_eq!(converted.data(), b"avif-bytes");
  assert_eq!(converted.media_type(), Some("image/avif"));
  assert_eq!(converted.extension(), Some("avif"));
  assert_eq!(converted.width(), Some(530));
  assert_eq!(converted.height(), Some(300));
  assert_eq!(client.compression_count(), Some(3));
}

#[tokio::test]
async fn store_s3_and_gcs_do_not_download_image() {
  let server = MockServer::start().await;

  Mock::given(method("POST"))
    .and(path("/shrink"))
    .respond_with(
      ResponseTemplate::new(201)
        .insert_header("Location", format!("{}/output/cloud", server.uri()))
        .insert_header("Compression-Count", "10"),
    )
    .expect(1)
    .mount(&server)
    .await;

  Mock::given(method("GET"))
    .and(path("/output/cloud"))
    .respond_with(ResponseTemplate::new(500))
    .expect(0)
    .mount(&server)
    .await;

  Mock::given(method("POST"))
    .and(path("/output/cloud"))
    .and(body_json(json!({
      "store": {
        "service": "s3",
        "aws_access_key_id": "AKIA",
        "aws_secret_access_key": "SECRET",
        "region": "us-west-1",
        "path": "my-bucket/images/out.jpg",
        "acl": "no-acl",
        "headers": { "Cache-Control": "public, max-age=31536000" }
      }
    })))
    .respond_with(
      ResponseTemplate::new(200)
        .insert_header("Compression-Count", "11")
        .insert_header("Image-Width", "530")
        .insert_header("Image-Height", "300")
        .insert_header(
          "Location",
          "https://s3-us-west-1.amazonaws.com/my-bucket/images/out.jpg",
        ),
    )
    .expect(1)
    .mount(&server)
    .await;

  Mock::given(method("POST"))
    .and(path("/output/cloud"))
    .and(body_json(json!({
      "convert": { "type": "*/*" },
      "store": {
        "service": "gcs",
        "gcp_access_token": "TOKEN",
        "path": "my-bucket/images/out.webp",
        "headers": { "Cache-Control": "public, max-age=60" }
      }
    })))
    .respond_with(
      ResponseTemplate::new(200)
        .insert_header("Compression-Count", "12")
        .insert_header(
          "Location",
          "https://storage.googleapis.com/my-bucket/images/out.webp",
        ),
    )
    .expect(1)
    .mount(&server)
    .await;

  let client = test_client(&server);
  let source = client.from_buffer(b"img").await.unwrap();

  let s3_meta = source
    .store(
      S3Store::new("AKIA", "SECRET", "us-west-1", "my-bucket/images/out.jpg")
        .acl(S3Acl::NoAcl)
        .cache_control("public, max-age=31536000"),
    )
    .await
    .unwrap();
  assert_eq!(
    s3_meta.location(),
    Some("https://s3-us-west-1.amazonaws.com/my-bucket/images/out.jpg")
  );
  assert_eq!(s3_meta.width(), Some(530));
  assert_eq!(s3_meta.height(), Some(300));
  assert_eq!(s3_meta.compression_count(), Some(11));

  let gcs_meta = source
    .convert(Convert::smallest())
    .store(
      GcsStore::new("TOKEN", "my-bucket/images/out.webp")
        .cache_control("public, max-age=60"),
    )
    .await
    .unwrap();
  assert_eq!(
    gcs_meta.location(),
    Some("https://storage.googleapis.com/my-bucket/images/out.webp")
  );
  assert_eq!(client.compression_count(), Some(12));
}

#[tokio::test]
async fn handles_errors_without_panicking() {
  let server = MockServer::start().await;
  Mock::given(method("POST"))
    .and(path("/shrink"))
    .respond_with(
      ResponseTemplate::new(502).set_body_string("<html>502 Gateway</html>"),
    )
    .mount(&server)
    .await;

  let err = test_client(&server)
    .from_buffer(b"img")
    .await
    .expect_err("502 must error");
  assert!(matches!(err, TinifyError::ServerError { status: 502, .. }));
  assert!(err.is_retryable());

  let server_missing_loc = MockServer::start().await;
  Mock::given(method("POST"))
    .and(path("/shrink"))
    .respond_with(ResponseTemplate::new(201))
    .mount(&server_missing_loc)
    .await;

  let err = test_client(&server_missing_loc)
    .from_buffer(b"img")
    .await
    .expect_err("missing Location must error");
  assert!(matches!(err, TinifyError::ServerError { status: 201, .. }));

  let empty_key = Client::new("   ").expect_err("empty key must fail");
  assert!(matches!(empty_key, TinifyError::Config(_)));
}

struct FlakyResponder {
  hits: Arc<AtomicUsize>,
  location: String,
}

impl Respond for FlakyResponder {
  fn respond(&self, _request: &Request) -> ResponseTemplate {
    let hit = self.hits.fetch_add(1, Ordering::SeqCst);
    if hit == 0 {
      ResponseTemplate::new(503).set_body_json(json!({
        "error": "InternalServerError",
        "message": "Try again"
      }))
    } else {
      ResponseTemplate::new(201)
        .insert_header("Location", self.location.clone())
        .insert_header("Compression-Count", "3")
    }
  }
}

#[tokio::test]
async fn retries_once_on_503_and_respects_retries_zero() {
  let server = MockServer::start().await;
  let hits = Arc::new(AtomicUsize::new(0));
  Mock::given(method("POST"))
    .and(path("/shrink"))
    .respond_with(FlakyResponder {
      hits: hits.clone(),
      location: format!("{}/output/ok", server.uri()),
    })
    .mount(&server)
    .await;

  let client = Client::builder("test-key")
    .endpoint(server.uri())
    .retries(1)
    .retry_delay(Duration::from_millis(5))
    .build()
    .unwrap();

  let source = client.from_buffer(b"img").await.expect("retry succeeds");
  assert_eq!(source.location(), format!("{}/output/ok", server.uri()));
  assert_eq!(hits.load(Ordering::SeqCst), 2);
  assert_eq!(client.compression_count(), Some(3));

  let server_no_retry = MockServer::start().await;
  let hits_no_retry = Arc::new(AtomicUsize::new(0));
  Mock::given(method("POST"))
    .and(path("/shrink"))
    .respond_with(FlakyResponder {
      hits: hits_no_retry.clone(),
      location: format!("{}/output/ok", server_no_retry.uri()),
    })
    .mount(&server_no_retry)
    .await;

  let err = test_client(&server_no_retry)
    .from_buffer(b"img")
    .await
    .expect_err("retries=0 must fail on first 503");
  assert!(matches!(err, TinifyError::ServerError { status: 503, .. }));
  assert_eq!(hits_no_retry.load(Ordering::SeqCst), 1);
}

#[test]
fn debug_redacts_api_key_and_proxy_credentials() {
  let builder = Client::builder("my-super-secret-api-key")
    .proxy("http://alice:hunter2@127.0.0.1:8080");
  let builder_dbg = format!("{builder:?}");
  assert!(!builder_dbg.contains("my-super-secret-api-key"));
  assert!(!builder_dbg.contains("hunter2"));
  assert!(builder_dbg.contains("[REDACTED]"));

  let client = builder.build().unwrap();
  let client_dbg = format!("{client:?}");
  assert!(!client_dbg.contains("my-super-secret-api-key"));
  assert!(client_dbg.contains("[REDACTED]"));
}
