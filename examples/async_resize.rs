use tinify::Client;
use tinify::Resize;
use tinify::Result;

#[tokio::main]
async fn main() -> Result<()> {
  let key = std::env::var("TINIFY_API_KEY").expect("set TINIFY_API_KEY");
  let client = Client::new(key)?;

  let source = client.from_file("./unoptimized.jpg").await?;

  // Upload once and produce multiple resized variants:
  source
    .resize(Resize::fit(150, 100))
    .to_file("./thumbnail-fit.jpg")
    .await?;
  source
    .resize(Resize::cover(200, 200))
    .to_file("./thumbnail-cover.jpg")
    .await?;

  Ok(())
}
