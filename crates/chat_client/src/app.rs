use std::{
    io::{self, Stdout, Write},
    net::IpAddr,
    time::Duration,
};

use chat_core::{LOGIN_PKG, MSG_PKG, PONG_PKG, is_ping_pkg, wrap_pkg};
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, MouseEventKind},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{prelude::*, widgets::*};

use thiserror::Error;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{
        TcpStream,
        tcp::{OwnedReadHalf, OwnedWriteHalf},
    },
    sync::mpsc::{self, UnboundedReceiver, UnboundedSender},
};
use unicode_width::UnicodeWidthStr;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("not inited")]
    NotInited,
}

const EVENT_POLL_DURATION: Duration = Duration::from_millis(16);
const ZERO_POLL_DURATION: Duration = std::time::Duration::from_millis(0);

pub struct ChatClientApp {
    server_ip: IpAddr,
    server_port: u16,
    username: Option<String>,
    terminal: Option<Terminal<CrosstermBackend<Stdout>>>,
    tx: Option<UnboundedSender<String>>,
    rx: Option<UnboundedReceiver<String>>,
    // ui state
    input: String,
    messages: Vec<String>,
    message_state: ListState,
}

impl ChatClientApp {
    pub fn new(ip: IpAddr, port: u16) -> Self {
        Self {
            server_ip: ip,
            server_port: port,
            username: None,
            terminal: None,
            tx: None,
            rx: None,
            input: String::new(),
            messages: Vec::new(),
            message_state: ListState::default(),
        }
    }

    pub async fn start(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let stream = TcpStream::connect(format!("{}:{}", self.server_ip, self.server_port)).await?;
        let (reader, mut writer) = stream.into_split();
        self.input_username()?;
        self.login_server(&mut writer).await?;
        self.init_ui()?;
        self.init_channel()?;
        self.init_receive_thread(reader)?;
        self.start_ui_loop(writer).await?;
        Ok(())
    }

    fn input_username(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        loop {
            print!("input your username: ");
            io::stdout().flush()?;
            let mut username = String::new();
            io::stdin().read_line(&mut username)?;
            let username = username.trim().to_string();
            if !username.is_empty() {
                self.username = Some(username);
                break;
            } else {
                println!("username can not be empty!");
            }
        }
        Ok(())
    }

    async fn login_server(
        &mut self,
        writer: &mut OwnedWriteHalf,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(username) = &self.username {
            let pkg = wrap_pkg(LOGIN_PKG, username);
            writer.write_all(pkg.as_bytes()).await?;
            Ok(())
        } else {
            Err(AppError::NotInited.into())
        }
    }

    fn init_ui(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)?;
        execute!(stdout, EnableMouseCapture)?;
        let backend = CrosstermBackend::new(stdout);
        self.terminal = Some(Terminal::new(backend)?);
        Ok(())
    }

    fn init_channel(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let (tx, rx) = mpsc::unbounded_channel::<String>();
        self.tx = Some(tx);
        self.rx = Some(rx);
        Ok(())
    }

    fn init_receive_thread(
        &mut self,
        reader: OwnedReadHalf,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(tx) = &self.tx {
            let tx_clone = tx.clone();
            let mut reader = reader;
            tokio::spawn(async move {
                let mut buf = [0; 512];
                loop {
                    match reader.read(&mut buf).await {
                        Ok(0) => break,
                        Ok(n) => {
                            let msg = String::from_utf8_lossy(&buf[0..n]).to_string();
                            for line in msg.lines() {
                                let _ = tx_clone.send(line.to_string());
                            }
                        }
                        Err(_) => break,
                    }
                }
            });

            Ok(())
        } else {
            Err(AppError::NotInited.into())
        }
    }

    async fn start_ui_loop(
        &mut self,
        writer: OwnedWriteHalf,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(terminal) = &mut self.terminal
            && let Some(username) = &self.username
            && let Some(rx) = &mut self.rx
        {
            let mut writer = writer;
            loop {
                terminal.draw(|f| {
                    let chunks = Layout::default()
                        .direction(Direction::Vertical)
                        .constraints([Constraint::Min(3), Constraint::Length(3)])
                        .split(f.area());

                    let items: Vec<ListItem> = self
                        .messages
                        .iter()
                        .map(|m| ListItem::new(m.as_str()))
                        .collect();
                    let list = List::new(items).block(
                        Block::default()
                            .borders(Borders::ALL)
                            .title(format!(" Chatroom - User: {} ", username)),
                    );
                    f.render_stateful_widget(list, chunks[0], &mut self.message_state);

                    let input_width = self.input.width();
                    let widget_width = chunks[1].width as usize;
                    let max_display_width = widget_width.saturating_sub(2);
                    let scroll = input_width.saturating_sub(max_display_width);
                    let input_widget = Paragraph::new(self.input.as_str())
                        .block(
                            Block::default()
                                .borders(Borders::ALL)
                                .title("input (Enter to send, Esc to exit) "),
                        )
                        .scroll((0, scroll as u16));
                    f.render_widget(input_widget, chunks[1]);

                    f.set_cursor_position((
                        chunks[1].x + (input_width.min(max_display_width) as u16) + 1,
                        chunks[1].y + 1,
                    ));
                })?;

                tokio::select! {
                    // receive
                    Some(msg) = rx.recv() => {
                        if  is_ping_pkg(&msg){
                            writer.write_all(PONG_PKG.as_bytes()).await?;
                        } else {
                           self.messages.push(msg);
                           self.message_state.select(Some(self.messages.len() - 1));
                            if self.messages.len() > 100 { self.messages.remove(0); }
                        }
                    }
                    // input
                    res = tokio::task::spawn_blocking(|| event::poll(EVENT_POLL_DURATION)) => {
                        if let Ok(true) = res.unwrap() {
                            loop {
                                match event::read()? {
                                    Event::Key(key) => {
                                        if key.kind == event::KeyEventKind::Press {
                                            match key.code {
                                                KeyCode::Enter => {
                                                    if !self.input.is_empty() {
                                                        writer.write_all(wrap_pkg(MSG_PKG, &self.input).as_bytes()).await?;
                                                        self.input.clear();
                                                    }
                                                }
                                                KeyCode::Char(c) => self.input.push(c),
                                                KeyCode::Backspace => { self.input.pop(); },
                                                KeyCode::Esc => {
                                                    return Ok(());
                                                },
                                                _ => {}
                                            }
                                        }
                                    }
                                    Event::Mouse(mouse) => {
                                        match mouse.kind {
                                            MouseEventKind::ScrollUp => {
                                                let i = self.message_state.selected().unwrap_or(0);
                                                self.message_state.select(Some(i.saturating_sub(1)));
                                            }
                                            MouseEventKind::ScrollDown => {
                                                let i = self.message_state.selected().unwrap_or(0);
                                                if !self.messages.is_empty() {
                                                    self.message_state.select(Some((i + 1).min(self.messages.len() - 1)));
                                                }
                                            }
                                            _ => {}
                                        }
                                    }
                                    _ => {}
                                }

                                if !event::poll(ZERO_POLL_DURATION)? {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        } else {
            Err(AppError::NotInited.into())
        }
    }
}

impl Drop for ChatClientApp {
    fn drop(&mut self) {
        if let Some(terminal) = &mut self.terminal {
            let _ = execute!(terminal.backend_mut(), LeaveAlternateScreen);
            let _ = execute!(terminal.backend_mut(), DisableMouseCapture);
            let _ = disable_raw_mode();
        }
    }
}
