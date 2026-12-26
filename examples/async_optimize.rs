use tinify::Client;
use tinify::Result;
use tinify::TinifyError;

#[tokio::main]
async fn main() -> Result<()> {
  let key = std::env::var("TINIFY_API_KEY").expect("set TINIFY_API_KEY");
  let client = Client::new(key)?;

  match client.from_file("./unoptimized.jpg").await {
    Ok(source) => {
      source.to_file("./optimized.jpg").await?;
      println!("Compressions this month: {:?}", client.compression_count());
    }
    Err(TinifyError::AccountError { status, upstream }) => {
      eprintln!("Account error ({status}): {}", upstream.message);
    }
    Err(err) => return Err(err),
  }

  Ok(())
}
