use tinify::Result;
use tinify::blocking::Client;

fn main() -> Result<()> {
  let key = std::env::var("TINIFY_API_KEY").expect("set TINIFY_API_KEY");
  let client = Client::new(key)?;

  client
    .from_file("./unoptimized.jpg")?
    .to_file("./optimized.jpg")?;
  println!("Compressions this month: {:?}", client.compression_count());

  Ok(())
}
