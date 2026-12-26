use tinify::Resize;
use tinify::Result;
use tinify::blocking::Client;

fn main() -> Result<()> {
  let key = std::env::var("TINIFY_API_KEY").expect("set TINIFY_API_KEY");
  let client = Client::new(key)?;

  client
    .from_file("./unoptimized.jpg")?
    .resize(Resize::fit(150, 100))
    .to_file("./optimized.jpg")?;

  Ok(())
}
