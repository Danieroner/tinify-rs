#![cfg(feature = "blocking")]

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::json;
use tempfile::tempdir;
use tokio::runtime::Runtime;
use wiremock::Mock;
use wiremock::MockServer;
use wiremock::Request;
use wiremock::Respond;
use wiremock::ResponseTemplate;
use wiremock::matchers::body_json;
use wiremock::matchers::header;
use wiremock::matchers::method;
use wiremock::matchers::path;

use tinify::Background;
use tinify::Convert;
use tinify::GcsStore;
use tinify::ImageType;
use tinify::Metadata;
use tinify::Resize;
use tinify::S3Acl;
use tinify::S3Store;
use tinify::TinifyError;
use tinify::Transform;
use tinify::blocking::Client;

const AUTH_HEADER: &str = "Basic YXBpOnRlc3Qta2V5"; // base64("api:test-key")

fn test_client(server: &MockServer) -> Client {
  Client::builder("test-key")
    .endpoint(server.uri())
    .retries(0)
    .retry_delay(Duration::ZERO)
    .build()
    .expect("blocking client builds")
}

#[test]
fn blocking_validate_and_error_mapping() {
  let rt = Runtime::new().unwrap();
  let server = rt.block_on(async {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
      .and(path("/shrink"))
      .and(header("authorization", AUTH_HEADER))
      .respond_with(
        ResponseTemplate::new(400)
          .insert_header("Compression-Count", "15")
          .set_body_json(json!({
            "error": "InputMissing",
            "message": "Input file is empty"
          })),
      )
      .expect(1)
      .mount(&server)
      .await;
    server
  });

  let client = test_client(&server);
  client.validate().expect("400 counts as valid key");
  assert_eq!(client.compression_count(), Some(15));

  let server_429 = rt.block_on(async {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
      .and(path("/shrink"))
      .respond_with(ResponseTemplate::new(429).set_body_json(json!({
        "error": "TooManyRequests",
        "message": "Limit exceeded"
      })))
      .expect(1)
      .mount(&server)
      .await;
    server
  });

  let err = test_client(&server_429)
    .from_buffer(b"img")
    .expect_err("429 must fail on upload");
  assert!(err.is_rate_limited());
  assert!(!err.is_retryable());
}

#[test]
fn blocking_file_buffer_url_and_lazy_operations() {
  let rt = Runtime::new().unwrap();
  let dir = tempdir().unwrap();
  let input_path = dir.path().join("in.jpg");
  let output_path = dir.path().join("out.jpg");
  std::fs::write(&input_path, b"raw-jpg").unwrap();

  let server = rt.block_on(async {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
      .and(path("/shrink"))
      .and(header("authorization", AUTH_HEADER))
      .respond_with(
        ResponseTemplate::new(201)
          .insert_header("Location", format!("{}/output/b1", server.uri()))
          .insert_header("Compression-Count", "4"),
      )
      .expect(1)
      .mount(&server)
      .await;

    Mock::given(method("GET"))
      .and(path("/output/b1"))
      .and(header("authorization", AUTH_HEADER))
      .respond_with(
        ResponseTemplate::new(200)
          .insert_header("Content-Type", "image/jpeg")
          .insert_header("Image-Width", "400")
          .insert_header("Image-Height", "200")
          .set_body_bytes(b"opt-jpg".to_vec()),
      )
      .expect(1)
      .mount(&server)
      .await;

    Mock::given(method("POST"))
      .and(path("/output/b1"))
      .and(body_json(json!({
        "resize": { "method": "cover", "width": 100, "height": 100 },
        "convert": { "type": "image/webp" },
        "transform": { "background": "white" },
        "preserve": ["copyright"]
      })))
      .respond_with(
        ResponseTemplate::new(200)
          .insert_header("Compression-Count", "5")
          .insert_header("Content-Type", "image/webp")
          .set_body_bytes(b"webp-out".to_vec()),
      )
      .expect(1)
      .mount(&server)
      .await;

    server
  });

  let client = test_client(&server);
  let source = client.from_file(&input_path).unwrap();
  source.to_file(&output_path).unwrap();
  assert_eq!(std::fs::read(&output_path).unwrap(), b"opt-jpg");

  let converted = source
    .resize(Resize::cover(100, 100))
    .convert(ImageType::Webp)
    .transform(Transform::background(Background::White))
    .preserve([Metadata::Copyright])
    .result()
    .unwrap();
  assert_eq!(converted.data(), b"webp-out");
  assert_eq!(converted.extension(), Some("webp"));
  assert_eq!(client.compression_count(), Some(5));
}

#[test]
fn blocking_store_s3_and_gcs_without_get() {
  let rt = Runtime::new().unwrap();
  let server = rt.block_on(async {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
      .and(path("/shrink"))
      .respond_with(
        ResponseTemplate::new(201).insert_header("Location", "/output/s"),
      )
      .expect(1)
      .mount(&server)
      .await;

    Mock::given(method("GET"))
      .and(path("/output/s"))
      .respond_with(ResponseTemplate::new(500))
      .expect(0)
      .mount(&server)
      .await;

    Mock::given(method("POST"))
      .and(path("/output/s"))
      .and(body_json(json!({
        "store": {
          "service": "s3",
          "aws_access_key_id": "KEY",
          "aws_secret_access_key": "SEC",
          "region": "eu-west-1",
          "path": "bucket/a.png",
          "acl": "private"
        }
      })))
      .respond_with(
        ResponseTemplate::new(200)
          .insert_header("Location", "https://s3.example/bucket/a.png"),
      )
      .expect(1)
      .mount(&server)
      .await;

    Mock::given(method("POST"))
      .and(path("/output/s"))
      .and(body_json(json!({
        "convert": { "type": ["image/avif", "image/webp"] },
        "store": {
          "service": "gcs",
          "gcp_access_token": "TOK",
          "path": "bucket/a.avif"
        }
      })))
      .respond_with(
        ResponseTemplate::new(200)
          .insert_header("Location", "https://storage.example/bucket/a.avif"),
      )
      .expect(1)
      .mount(&server)
      .await;

    server
  });

  let client = test_client(&server);
  let source = client.from_url("https://example.com/a.png").unwrap();

  let s3_meta = source
    .store(
      S3Store::new("KEY", "SEC", "eu-west-1", "bucket/a.png")
        .acl(S3Acl::Private),
    )
    .unwrap();
  assert_eq!(s3_meta.location(), Some("https://s3.example/bucket/a.png"));

  let gcs_meta = source
    .convert(Convert::smallest_of([ImageType::Avif, ImageType::Webp]))
    .store(GcsStore::new("TOK", "bucket/a.avif"))
    .unwrap();
  assert_eq!(
    gcs_meta.location(),
    Some("https://storage.example/bucket/a.avif")
  );
}

struct BlockingFlaky {
  hits: Arc<AtomicUsize>,
  location: String,
}

impl Respond for BlockingFlaky {
  fn respond(&self, _request: &Request) -> ResponseTemplate {
    let hit = self.hits.fetch_add(1, Ordering::SeqCst);
    if hit == 0 {
      ResponseTemplate::new(503).set_body_json(json!({
        "error": "InternalServerError",
        "message": "Temporary error"
      }))
    } else {
      ResponseTemplate::new(201)
        .insert_header("Location", self.location.clone())
    }
  }
}

#[test]
fn blocking_retries_on_503_and_rejects_empty_key() {
  let rt = Runtime::new().unwrap();
  let hits = Arc::new(AtomicUsize::new(0));
  let server = rt.block_on(async {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
      .and(path("/shrink"))
      .respond_with(BlockingFlaky {
        hits: hits.clone(),
        location: format!("{}/output/ok", server.uri()),
      })
      .mount(&server)
      .await;
    server
  });

  let client = Client::builder("test-key")
    .endpoint(server.uri())
    .retries(1)
    .retry_delay(Duration::from_millis(5))
    .build()
    .unwrap();

  let source = client.from_buffer(b"img").expect("retry succeeds");
  assert_eq!(source.location(), format!("{}/output/ok", server.uri()));
  assert_eq!(hits.load(Ordering::SeqCst), 2);

  let err = Client::new("").expect_err("empty key must fail");
  assert!(matches!(err, TinifyError::Config(_)));
}
