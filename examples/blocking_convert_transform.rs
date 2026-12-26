use tinify::Background;
use tinify::ImageType;
use tinify::Result;
use tinify::Transform;
use tinify::blocking::Client;

fn main() -> Result<()> {
  let key = std::env::var("TINIFY_API_KEY").expect("set TINIFY_API_KEY");
  let client = Client::new(key)?;

  client
    .from_url("https://tinypng.com/images/panda-happy.png")?
    .convert(ImageType::Jpeg)
    .transform(Transform::background(Background::hex("#800020")))
    .to_file("./optimized.jpg")?;

  Ok(())
}
