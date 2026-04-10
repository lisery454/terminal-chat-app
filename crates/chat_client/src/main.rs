mod app;

use std::{
    io::{self, Write},
    net::IpAddr,
};

use app::ChatClientApp;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    print!("input server ip: ");
    io::stdout().flush()?;
    let mut ip_str = String::new();
    io::stdin().read_line(&mut ip_str)?;
    let ip: IpAddr = ip_str.trim().parse()?;

    print!("input server port: ");
    io::stdout().flush()?;
    let mut port_str = String::new();
    io::stdin().read_line(&mut port_str)?;
    let port: u16 = port_str.trim().parse()?;

    ChatClientApp::new(ip, port).start().await?;

    Ok(())
}
