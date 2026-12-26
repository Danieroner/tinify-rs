use tinify::Client;
use tinify::GcsStore;
use tinify::Result;

#[tokio::main]
async fn main() -> Result<()> {
  let key = std::env::var("TINIFY_API_KEY").expect("set TINIFY_API_KEY");
  let client = Client::new(key)?;

  let gcs =
    GcsStore::new("GCP_ACCESS_TOKEN", "example-bucket/my-images/optimized.jpg")
      .cache_control("public, max-age=31536000");

  let meta = client.from_file("./large.jpg").await?.store(gcs).await?;
  println!("Stored at: {:?}", meta.location());

  Ok(())
}
