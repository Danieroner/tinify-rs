use tinify::Background;
use tinify::Client;
use tinify::Convert;
use tinify::ImageType;
use tinify::Result;
use tinify::Transform;

#[tokio::main]
async fn main() -> Result<()> {
  let key = std::env::var("TINIFY_API_KEY").expect("set TINIFY_API_KEY");
  let client = Client::new(key)?;

  let source = client
    .from_url("https://tinypng.com/images/panda-happy.png")
    .await?;

  // Convert a transparent PNG to JPEG with a custom hex background color:
  source
    .convert(ImageType::Jpeg)
    .transform(Transform::background(Background::hex("#800020")))
    .to_file("./optimized.jpg")
    .await?;

  // Or pick the smallest format between AVIF and WebP and inspect its extension:
  let best = source
    .convert(Convert::smallest_of([ImageType::Avif, ImageType::Webp]))
    .result()
    .await?;
  let ext = best.extension().unwrap_or("bin");
  best
    .write_to_file_async(format!("./optimized.{ext}"))
    .await?;

  Ok(())
}
