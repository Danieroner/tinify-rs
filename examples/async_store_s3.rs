use tinify::Client;
use tinify::Result;
use tinify::S3Acl;
use tinify::S3Store;

#[tokio::main]
async fn main() -> Result<()> {
  let key = std::env::var("TINIFY_API_KEY").expect("set TINIFY_API_KEY");
  let client = Client::new(key)?;

  let s3 = S3Store::new(
    "AWS_ACCESS_KEY_ID",
    "AWS_SECRET_ACCESS_KEY",
    "us-west-1",
    "example-bucket/my-images/optimized.jpg",
  )
  .acl(S3Acl::NoAcl)
  .cache_control("public, max-age=31536000");

  let meta = client.from_file("./large.jpg").await?.store(s3).await?;
  println!("Stored at: {:?}", meta.location());

  Ok(())
}
