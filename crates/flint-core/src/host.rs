//! One host per data folder, reachable over a local socket.
//!
//! Exactly one process, the desktop app or `flint serve`, owns a data folder
//! at a time. It holds `flint.lock` there for as long as it runs; the
//! operating system releases the lock when the process exits, even after a
//! crash. The host listens on a local socket that only the current user can
//! use: `flint.sock` in the data folder on macOS and Linux, and a named pipe
//! derived from the folder's path on Windows.
//!
//! The protocol is one JSON object per line. A request is
//! `{"id": 1, "method": "start", "params": {"id": "..."}}`, with the methods
//! of [`crate::api::Request`] plus `hello` and `subscribe`. Each request gets
//! one reply line, `{"id": 1, "result": ...}` or
//! `{"id": 1, "error": {"code", "params", "message"}}`. After `subscribe` the
//! reply carries the snapshot, and the connection then only carries events,
//! `{"event": "service_changed", "service": {...}}`, until the client leaves.
use crate::{api::Request, engine::Engine, message::Message};
use interprocess::local_socket::{prelude::*, ListenerOptions, Name, Stream};
use serde_json::{json, Value};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::{mpsc::RecvTimeoutError, Arc},
    thread,
    time::Duration,
};

type Result<T> = std::result::Result<T, Message>;

/// Proof that this process owns the data folder. Dropping it releases it.
pub struct Lock {
    _file: File,
}

/// Take ownership of `root`, or explain who already has it.
pub fn lock(root: &Path) -> Result<Lock> {
    fs::create_dir_all(root).map_err(Message::raw)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join("flint.lock"))
        .map_err(Message::raw)?;
    match file.try_lock() {
        Ok(()) => Ok(Lock { _file: file }),
        Err(fs::TryLockError::WouldBlock) => {
            Err(msg!("host_busy", root = root.display().to_string()))
        }
        Err(fs::TryLockError::Error(e)) => Err(Message::raw(e)),
    }
}

/// Where the socket for `root` lives, for messages and for `flint` itself.
pub fn address(root: &Path) -> String {
    if cfg!(windows) {
        format!(r"\\.\pipe\{}", pipe_name(root))
    } else {
        socket_path(root).display().to_string()
    }
}
fn socket_path(root: &Path) -> PathBuf {
    root.join("flint.sock")
}
/// A pipe name that is the same for every process that names the same folder.
fn pipe_name(root: &Path) -> String {
    let key = root.display().to_string().to_lowercase();
    // FNV-1a: stable across builds, unlike std's hasher.
    let hash = key.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    });
    format!("flint-{hash:016x}")
}
fn name(root: &Path) -> io::Result<Name<'static>> {
    #[cfg(windows)]
    {
        use interprocess::local_socket::GenericNamespaced;
        pipe_name(root).to_ns_name::<GenericNamespaced>()
    }
    #[cfg(not(windows))]
    {
        use interprocess::local_socket::GenericFilePath;
        socket_path(root).to_fs_name::<GenericFilePath>()
    }
}

/// Answer requests for `engine` on the socket for `root` until the process
/// exits. Needs the folder's [`Lock`]: with it, a socket file left by a
/// crashed host is known to be stale and is replaced.
pub fn serve(engine: Engine, root: &Path, _lock: &Lock, kind: &'static str) -> Result<()> {
    let listener = ListenerOptions::new()
        .name(name(root).map_err(Message::raw)?)
        .try_overwrite(true)
        .create_sync()
        .map_err(|e| Message::raw(format!("{}: {e}", address(root))))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(socket_path(root), fs::Permissions::from_mode(0o600))
            .map_err(Message::raw)?;
    }
    thread::Builder::new()
        .name("flint-socket".into())
        .spawn(move || {
            for conn in listener.incoming().flatten() {
                let engine = engine.clone();
                let _ = thread::Builder::new()
                    .name("flint-client".into())
                    .spawn(move || {
                        let _ = session(&engine, conn, kind);
                    });
            }
        })
        .map_err(Message::raw)?;
    Ok(())
}

/// One end of a connection that can be read and written from separate
/// handles, since `&Stream` is both `Read` and `Write`.
struct Shared(Arc<Stream>);
impl Shared {
    fn pair(conn: Stream) -> (Self, Self) {
        let conn = Arc::new(conn);
        (Self(conn.clone()), Self(conn))
    }
}
impl Read for Shared {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(buf)
    }
}
impl Write for Shared {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        (&*self.0).write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        (&*self.0).flush()
    }
}

fn session(engine: &Engine, conn: Stream, kind: &'static str) -> io::Result<()> {
    let (recv, mut send) = Shared::pair(conn);
    for line in BufReader::new(recv).lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let mut request: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                reply(&mut send, Value::Null, Err(Message::raw(e)))?;
                continue;
            }
        };
        let id = request
            .as_object_mut()
            .and_then(|o| o.remove("id"))
            .unwrap_or(Value::Null);
        match request["method"].as_str() {
            Some("hello") => reply(
                &mut send,
                id,
                Ok(json!({
                    "host": kind,
                    "version": env!("CARGO_PKG_VERSION"),
                    "pid": std::process::id(),
                })),
            )?,
            Some("subscribe") => {
                let events = engine.subscribe();
                let snapshot = serde_json::to_value(engine.snapshot()).map_err(io::Error::other);
                reply(&mut send, id, snapshot.map_err(Message::raw))?;
                loop {
                    match events.recv_timeout(Duration::from_secs(15)) {
                        Ok(event) => write_line(&mut send, &serde_json::to_value(event)?)?,
                        // A blank line finds out whether the client is gone.
                        Err(RecvTimeoutError::Timeout) => send.write_all(b"\n")?,
                        Err(RecvTimeoutError::Disconnected) => return Ok(()),
                    }
                }
            }
            _ => {
                let result = serde_json::from_value::<Request>(request)
                    .map_err(Message::raw)
                    .and_then(|r| engine.handle(r));
                reply(&mut send, id, result)?
            }
        }
    }
    Ok(())
}
fn reply(out: &mut impl Write, id: Value, result: Result<Value>) -> io::Result<()> {
    let line = match result {
        Ok(result) => json!({ "id": id, "result": result }),
        Err(error) => json!({ "id": id, "error": error }),
    };
    write_line(out, &line)
}
fn write_line(out: &mut impl Write, value: &Value) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(value)?;
    bytes.push(b'\n');
    out.write_all(&bytes)?;
    out.flush()
}

/// An error the host reported, as `{"code", "params", "message"}`.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct RemoteError {
    pub code: String,
    #[serde(default)]
    pub params: Value,
    pub message: String,
}
impl std::fmt::Display for RemoteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// A connection to the host of a data folder.
pub struct Client {
    lines: io::Lines<BufReader<Shared>>,
    send: Shared,
    next_id: u64,
}
impl Client {
    /// Fails with `NotFound` or `ConnectionRefused` when no host runs.
    pub fn connect(root: &Path) -> io::Result<Self> {
        let (recv, send) = Shared::pair(Stream::connect(name(root)?)?);
        Ok(Self {
            lines: BufReader::new(recv).lines(),
            send,
            next_id: 1,
        })
    }
    /// Send one request and wait for its reply.
    pub fn call(
        &mut self,
        method: &str,
        params: Option<Value>,
    ) -> io::Result<std::result::Result<Value, RemoteError>> {
        let id = self.next_id;
        self.next_id += 1;
        let mut request = json!({ "id": id, "method": method });
        if let Some(params) = params {
            request["params"] = params;
        }
        write_line(&mut self.send, &request)?;
        loop {
            let reply = self.read()?;
            if reply["id"] != id {
                continue;
            }
            return Ok(match reply.get("error") {
                Some(error) => Err(serde_json::from_value(error.clone())?),
                None => Ok(reply["result"].clone()),
            });
        }
    }
    /// Switch this connection to events. Returns the snapshot taken right
    /// after subscribing; read events with [`Client::next_event`].
    pub fn subscribe(&mut self) -> io::Result<Value> {
        match self.call("subscribe", None)? {
            Ok(snapshot) => Ok(snapshot),
            Err(e) => Err(io::Error::other(e.message)),
        }
    }
    /// The next event, waiting as long as it takes.
    pub fn next_event(&mut self) -> io::Result<Value> {
        self.read()
    }
    fn read(&mut self) -> io::Result<Value> {
        loop {
            let line = self.lines.next().ok_or_else(|| {
                io::Error::new(io::ErrorKind::UnexpectedEof, "Flint closed the connection")
            })??;
            if !line.trim().is_empty() {
                return Ok(serde_json::from_str(&line)?);
            }
        }
    }
}
