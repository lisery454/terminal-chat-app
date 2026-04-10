use std::net::IpAddr;

use chat_core::*;
use log::info;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("not inited")]
    NotInited,
}

struct ClientState {
    addr: std::net::SocketAddr,
    username: String,
    last_seen: Instant,
    tx: mpsc::UnboundedSender<String>,
}

type ClientStateMap = Arc<Mutex<HashMap<std::net::SocketAddr, ClientState>>>;

pub struct ChatServerApp {
    ip: IpAddr,
    port: u16,
    listener: Option<TcpListener>,
    state_map: Option<ClientStateMap>,
}

impl ChatServerApp {
    pub fn new(ip: IpAddr, port: u16) -> Self {
        Self {
            ip,
            port,
            listener: None,
            state_map: None,
        }
    }

    pub async fn start(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.listener = Some(TcpListener::bind(format!("{}:{}", self.ip, self.port)).await?);
        self.state_map = Some(Arc::new(Mutex::new(HashMap::new())));
        self.start_gc_thread()?;
        info!("Chat Server Started.");
        self.listen_for_client().await?;
        Ok(())
    }

    fn start_gc_thread(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(state_map) = self.state_map.as_mut() {
            let state_map_for_gc = Arc::clone(state_map);
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(CHECK_DISCONNECTION_DURATION).await;
                    let mut clients = state_map_for_gc.lock().unwrap();
                    let now = Instant::now();
                    clients.retain(|_, client| {
                        if now.duration_since(client.last_seen) > DISCONNECTION_DURATION {
                            info!("client {} ({}) disconnected.", client.username, client.addr);
                            false
                        } else {
                            true
                        }
                    });
                }
            });
            Ok(())
        } else {
            Err(AppError::NotInited.into())
        }
    }

    pub async fn listen_for_client(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(state_map) = self.state_map.as_mut()
            && let Some(listener) = self.listener.as_mut()
        {
            loop {
                let (stream, addr) = listener.accept().await?;
                let state_map_clone = Arc::clone(&state_map);
                tokio::spawn(async move {
                    ChatServerApp::handle_connection(stream, addr, state_map_clone).await;
                });
            }
        } else {
            Err(AppError::NotInited.into())
        }
    }

    async fn handle_connection(
        stream: TcpStream,
        addr: std::net::SocketAddr,
        state_map: ClientStateMap,
    ) {
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        let (mut reader, mut writer) = stream.into_split();

        // write rx msg to stream writer
        tokio::spawn(async move {
            while let Some(msg) = rx.recv().await {
                if writer.write_all(msg.as_bytes()).await.is_err() {
                    break;
                }
            }
        });

        let mut buf = [0; 512];
        let mut username = String::from("anonymous");

        loop {
            tokio::select! {
                // send ping
                _ = tokio::time::sleep(PING_DURATION) => {
                    let _ = tx.send(PING_PKG.to_string());
                }
                // read client msg
                result = reader.read(&mut buf) => {
                    let n = match result {
                        Ok(n) if n == 0 => break,
                        Ok(n) => n,
                        Err(_) => break,
                    };

                    let raw_msg = String::from_utf8_lossy(&buf[0..n]).trim().to_string();
                    let mut clients = state_map.lock().unwrap();

                    if is_pong_pkg(&raw_msg) {
                        if let Some(client) = clients.get_mut(&addr) {
                            client.last_seen = Instant::now();
                        }
                    } else if let Some(u) = unwrap_pkg( LOGIN_PKG,&raw_msg) {
                        username = u.to_string();
                        clients.insert(addr, ClientState { addr, username: username.clone(), last_seen: Instant::now(), tx: tx.clone() });
                        let broadcast_msg = format!("{} joined the chat room", username);
                        info!("{} joined the chat room", username);
                        for client in clients.values() {
                            let _ = client.tx.send(broadcast_msg.clone());
                        }
                    } else if let Some(message) = unwrap_pkg(MSG_PKG,           &raw_msg){
                        let broadcast_msg = format!("{}: {}\n", username, message);
                        for client in clients.values() {
                            let _ = client.tx.send(broadcast_msg.clone());
                        }
                    }
                }
            }
        }

        // if break loop, it means client disconnected.
        info!("client {} ({}) disconnected.", username, addr);
        state_map.lock().unwrap().remove(&addr);
    }
}
