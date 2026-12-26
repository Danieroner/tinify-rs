use tinify::Client;
use tinify::Metadata;
use tinify::Result;

#[tokio::main]
async fn main() -> Result<()> {
  let key = std::env::var("TINIFY_API_KEY").expect("set TINIFY_API_KEY");
  let client = Client::new(key)?;

  client
    .from_file("./large.jpg")
    .await?
    .preserve([Metadata::Copyright, Metadata::Creation, Metadata::Location])
    .to_file("./optimized-with-metadata.jpg")
    .await?;

  Ok(())
}
