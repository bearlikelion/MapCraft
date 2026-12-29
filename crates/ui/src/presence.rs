//! Shows MapCraft as the game being played on Discord, over the socket its desktop client listens on.

use std::io::{self, Read, Write};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::app::MapCraftApp;
use crate::prefs::Prefs;

/// The application ID from Discord's developer portal, whose name Discord shows.
const APP: &str = "1587529026812248106";
const LOGO: &str = "https://raw.githubusercontent.com/bearlikelion/MapCraft/main/apps/mapcraft/assets/mapcraft-512.png";
/// Sending again this often finds a Discord started later and outlasts its limit of 5 updates in 20 seconds.
const RESEND: Duration = Duration::from_secs(15);
const MAX_REPLY: u32 = 64 << 10;

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const PING: u32 = 3;
const PONG: u32 = 4;

trait Pipe: Read + Write {}
impl<T: Read + Write> Pipe for T {}

pub(crate) struct Presence {
    tx: mpsc::Sender<Option<String>>,
    sent: Option<String>,
}

impl Presence {
    pub(crate) fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || run(&rx));
        Self { tx, sent: None }
    }

    fn show(&mut self, text: Option<String>) {
        if text != self.sent {
            self.sent.clone_from(&text);
            let _ = self.tx.send(text);
        }
    }
}

impl MapCraftApp {
    pub(crate) fn update_presence(&mut self) {
        let text = status(self.prefs.get(), &self.map_name());
        if let Some(p) = &mut self.presence {
            p.show(text);
        }
    }
}

fn status(prefs: &Prefs, map: &str) -> Option<String> {
    prefs.discord.then(|| if prefs.discord_map_name { format!("Editing {map}") } else { "Editing a map".into() })
}

fn run(rx: &mpsc::Receiver<Option<String>>) {
    let start = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let mut pipe: Option<Box<dyn Pipe>> = None;
    let mut text = None;
    loop {
        match rx.recv_timeout(RESEND) {
            Ok(t) => text = rx.try_iter().last().unwrap_or(t),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // Discord takes the game down once its connection closes.
        let Some(text) = &text else {
            pipe = None;
            continue;
        };
        if pipe.is_none() {
            pipe = connect();
        }
        if let Some(p) = &mut pipe
            && let Err(e) = call(p, FRAME, &activity(text, start))
        {
            log::debug!("discord: {e}");
            pipe = None;
        }
    }
}

fn activity(text: &str, start: u64) -> Value {
    // Discord refuses longer details.
    let details: String = text.chars().take(128).collect();
    json!({
        "cmd": "SET_ACTIVITY",
        "nonce": "mapcraft",
        "args": {"pid": std::process::id(), "activity": {
            "details": details,
            "timestamps": {"start": start},
            "assets": {"large_image": LOGO, "large_text": crate::BRAND},
        }},
    })
}

fn connect() -> Option<Box<dyn Pipe>> {
    let mut pipe = (0..10).find_map(open)?;
    let hello = call(&mut pipe, HANDSHAKE, &json!({"v": 1, "client_id": APP}));
    hello.map_err(|e| log::debug!("discord: {e}")).ok()?;
    Some(pipe)
}

#[cfg(unix)]
fn open(n: u32) -> Option<Box<dyn Pipe>> {
    let dirs = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).into_iter().chain([std::env::temp_dir()]);
    // Flatpak and Snap keep the socket in a folder of their own.
    let mut paths = dirs.flat_map(|d| ["", "app/com.discordapp.Discord", "snap.discord"].map(|s| d.join(s).join(format!("discord-ipc-{n}"))));
    let stream = paths.find_map(|p| std::os::unix::net::UnixStream::connect(p).ok())?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok()?;
    Some(Box::new(stream))
}

#[cfg(windows)]
fn open(n: u32) -> Option<Box<dyn Pipe>> {
    let pipe = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}")).ok()?;
    Some(Box::new(pipe))
}

fn send(pipe: &mut dyn Pipe, op: u32, body: &[u8]) -> io::Result<()> {
    let len = u32::try_from(body.len()).map_err(io::Error::other)?;
    pipe.write_all(&[&op.to_le_bytes()[..], &len.to_le_bytes(), body].concat())?;
    pipe.flush()
}

/// Sends one frame and waits for its answer.
fn call(pipe: &mut dyn Pipe, op: u32, body: &Value) -> io::Result<()> {
    send(pipe, op, body.to_string().as_bytes())?;
    loop {
        let (mut op, mut len) = ([0; 4], [0; 4]);
        pipe.read_exact(&mut op)?;
        pipe.read_exact(&mut len)?;
        let len = u32::from_le_bytes(len);
        if len > MAX_REPLY {
            return Err(io::Error::other("the reply is too long"));
        }
        let mut body = vec![0; usize::try_from(len).map_err(io::Error::other)?];
        pipe.read_exact(&mut body)?;
        match u32::from_le_bytes(op) {
            PING => send(pipe, PONG, &body)?,
            FRAME => return Ok(()),
            _ => return Err(io::Error::other(String::from_utf8_lossy(&body).into_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_hide_the_map_name_or_everything() {
        let mut prefs = Prefs::default();
        assert_eq!(status(&prefs, "surf_cave.mcmap").as_deref(), Some("Editing surf_cave.mcmap"));
        prefs.discord_map_name = false;
        assert_eq!(status(&prefs, "surf_cave.mcmap").as_deref(), Some("Editing a map"));
        prefs.discord = false;
        assert_eq!(status(&prefs, "surf_cave.mcmap"), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_call_answers_pings_and_refuses_bad_replies() {
        let (mut ours, mut discord) = std::os::unix::net::UnixStream::pair().unwrap();
        send(&mut discord, PING, b"hi").unwrap();
        send(&mut discord, FRAME, b"{}").unwrap();
        call(&mut ours, FRAME, &activity(&"x".repeat(500), 1)).unwrap();

        let mut frame = || {
            let mut head = [0; 8];
            discord.read_exact(&mut head).unwrap();
            let mut body = vec![0; u32::from_le_bytes(head[4..].try_into().unwrap()) as usize];
            discord.read_exact(&mut body).unwrap();
            (u32::from(head[0]), body)
        };
        let (op, body) = frame();
        let sent: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!((op, sent["args"]["activity"]["details"].as_str().unwrap().len()), (FRAME, 128));
        assert_eq!(frame(), (PONG, b"hi".to_vec()));

        send(&mut discord, 2, b"Invalid Client ID").unwrap();
        assert!(call(&mut ours, HANDSHAKE, &json!({})).is_err(), "a close");
        discord.write_all(&[1, 0, 0, 0, 255, 255, 255, 255]).unwrap();
        assert!(call(&mut ours, FRAME, &json!({})).is_err(), "a length past the limit");
    }
}
