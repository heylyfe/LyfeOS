//! Echo's loopback control port: a random port on 127.0.0.1, and an
//! endpoint file `~/.freefall/control-<port>.json` holding that port and a
//! per-run token. One JSON line in, one JSON line out, per connection. Same
//! wire as Echo, so Workspaces' `EchoAgent` and Echo's MCP server work
//! with either brain.

use crate::Brain;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// `%USERPROFILE%\.freefall\control-<port>.json`.
pub fn endpoint_path(port: u16) -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(
        PathBuf::from(home)
            .join(".freefall")
            .join(format!("control-{port}.json")),
    )
}

pub fn new_token() -> String {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("OS random source");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Removes the endpoint file when dropped.
pub struct Endpoint {
    path: PathBuf,
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// True when the endpoint file points at a port that still answers:
/// Echo (or another brain) is running, so we must not take over.
pub fn in_use(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    let Some(port) = v["port"].as_u64().and_then(|p| u16::try_from(p).ok()) else {
        return false;
    };
    TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(500)).is_ok()
}

/// Bind, write the endpoint file atomically, return both.
pub fn bind(path: &Path, token: &str) -> Result<(TcpListener, Endpoint), String> {
    if in_use(path) {
        return Err("another agent brain (Echo?) is already running; close it first".into());
    }
    let l = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, json!({ "port": port, "token": token }).to_string())
        .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok((
        l,
        Endpoint {
            path: path.to_path_buf(),
        },
    ))
}

/// Answer one connection.
pub fn serve_one(stream: TcpStream, token: &str, brain: &Mutex<Brain>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut line = String::new();
    let Ok(read) = stream.try_clone() else { return };
    if BufReader::new(read.take(256 << 10))
        .read_line(&mut line)
        .is_err()
    {
        return;
    }
    let reply = match serde_json::from_str::<Value>(&line) {
        Ok(mut req) => {
            let presented = req.as_object_mut().and_then(|o| o.remove("token"));
            if presented
                .as_ref()
                .and_then(Value::as_str)
                .map(|t| ct_eq(t, token))
                != Some(true)
            {
                json!({ "error": "unauthorized" })
            } else {
                brain
                    .lock()
                    .map(|mut b| b.handle(&req))
                    .unwrap_or_else(|_| json!({ "error": "control request failed" }))
            }
        }
        Err(_) => json!({ "error": "control request failed" }),
    };
    let mut s = stream;
    let _ = s.write_all((reply.to_string() + "\n").as_bytes());
}

/// Serve forever, one thread per connection.
pub fn serve(l: TcpListener, token: String, brain: Brain) {
    let brain = Arc::new(Mutex::new(brain));
    let token = Arc::new(token);
    for s in l.incoming().flatten() {
        let (b, t) = (brain.clone(), token.clone());
        std::thread::spawn(move || serve_one(s, &t, &b));
    }
}

fn ct_eq(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}
