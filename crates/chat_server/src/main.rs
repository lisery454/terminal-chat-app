use std::io::{self, Write};

use env_logger::{Builder, Target};

mod app;

use app::ChatServerApp;
use log::LevelFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    Builder::from_default_env()
        .filter_level(LevelFilter::Info)
        .target(Target::Stdout)
        .init();

    print!("input port: ");
    io::stdout().flush()?;
    let mut port_str = String::new();
    io::stdin().read_line(&mut port_str)?;
    let port: u16 = port_str.trim().parse()?;
    ChatServerApp::new("0.0.0.0".parse()?, port).start().await?;
    Ok(())
}
