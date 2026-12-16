//! Where the app's services are managed: in this process, or by a
//! `flint serve` that already owns the data folder.
//!
//! One process owns a data folder at a time (see `flint_core::host`). When
//! the app starts and `flint serve` already owns it, the app attaches as a
//! client: every request goes over the local socket and events come back on
//! a subscription, so the window and the CLI show the same state. Quitting
//! the app then leaves those services running. When that host exits, the
//! app takes the folder over and manages the services itself.
use flint_core::{
    api::Request,
    engine::Engine,
    host::{self, Client},
    message::Message,
};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{Mutex, RwLock},
};

pub enum Backend {
    /// This process owns the data folder.
    Local(Engine, host::Lock),
    /// Another process (`flint serve`) does; `host` is what it said it is.
    Remote {
        client: Mutex<Option<Client>>,
        host: Value,
    },
}

pub struct Core {
    pub root: PathBuf,
    pub backend: RwLock<Backend>,
}

impl Core {
    /// Own the data folder, or attach to the process that does.
    pub fn open(root: PathBuf, uv: PathBuf) -> Result<Self, Message> {
        let backend = match host::lock(&root) {
            Ok(lock) => Backend::Local(Engine::new(root.clone(), uv)?, lock),
            Err(busy) => {
                // Another host has it: talk to that one instead.
                let mut client = Client::connect(&root).map_err(|_| busy.clone())?;
                let host = client
                    .call("hello", None)
                    .ok()
                    .and_then(|r| r.ok())
                    .ok_or(busy)?;
                Backend::Remote {
                    client: Mutex::new(Some(client)),
                    host,
                }
            }
        };
        Ok(Self {
            root,
            backend: RwLock::new(backend),
        })
    }

    /// The engine, when this process owns the data folder.
    pub fn engine(&self) -> Option<Engine> {
        match &*self.backend.read().unwrap() {
            Backend::Local(engine, _) => Some(engine.clone()),
            Backend::Remote { .. } => None,
        }
    }

    /// Who manages the services: `{"attached": false}` here, or
    /// `{"attached": true, "host": "cli", "pid": ...}` for another process.
    pub fn host(&self) -> Value {
        match &*self.backend.read().unwrap() {
            Backend::Local(..) => json!({ "attached": false }),
            Backend::Remote { host, .. } => {
                let mut v = host.clone();
                v["attached"] = true.into();
                v
            }
        }
    }

    /// One request, answered as the engine (or the remote host) answers it:
    /// a result, or an error `{"code", "params", "message"}`.
    pub fn handle(&self, request: Value) -> Result<Value, Value> {
        let backend = self.backend.read().unwrap();
        match &*backend {
            Backend::Local(engine, _) => serde_json::from_value::<Request>(request)
                .map_err(Message::raw)
                .and_then(|r| engine.handle(r))
                .map_err(|e| serde_json::to_value(e).unwrap_or_default()),
            Backend::Remote { client, .. } => {
                let method = request["method"].as_str().unwrap_or_default().to_owned();
                let params = request.get("params").cloned();
                let mut client = client.lock().unwrap();
                // Reconnect once if the connection dropped.
                for _ in 0..2 {
                    if client.is_none() {
                        *client = Client::connect(&self.root).ok();
                    }
                    let Some(c) = client.as_mut() else { break };
                    match c.call(&method, params.clone()) {
                        Ok(Ok(result)) => return Ok(result),
                        Ok(Err(remote)) => {
                            return Err(serde_json::to_value(remote).unwrap_or_default())
                        }
                        Err(_) => *client = None,
                    }
                }
                Err(serde_json::to_value(msg_host_gone()).unwrap_or_default())
            }
        }
    }

    /// Offer the local engine on the socket, so the CLI and agents reach it.
    pub fn serve(&self) {
        if let Backend::Local(engine, lock) = &*self.backend.read().unwrap() {
            if let Err(e) = host::serve(engine.clone(), &self.root, lock, "desktop") {
                eprintln!("Flint: the local socket is unavailable: {}", e.render("en"));
            }
        }
    }

    /// Talk to whichever process owns the folder now, after the one this
    /// app was attached to went away. True when another host answered.
    pub fn reattach(&self) -> bool {
        let Ok(mut client) = Client::connect(&self.root) else {
            return false;
        };
        let Some(host) = client.call("hello", None).ok().and_then(|r| r.ok()) else {
            return false;
        };
        *self.backend.write().unwrap() = Backend::Remote {
            client: Mutex::new(Some(client)),
            host,
        };
        true
    }

    /// Become the owner after the other host exited, if the folder is free.
    pub fn take_over(&self, uv: PathBuf) -> Option<Engine> {
        let lock = host::lock(&self.root).ok()?;
        let engine = Engine::new(self.root.clone(), uv).ok()?;
        *self.backend.write().unwrap() = Backend::Local(engine.clone(), lock);
        Some(engine)
    }
}

fn msg_host_gone() -> Message {
    flint_core::msg!("host_gone")
}

/// Follow the remote host's events until it goes away, passing each to
/// `emit`. Returns when the connection ends.
pub fn follow_remote(root: &std::path::Path, mut emit: impl FnMut(Value)) {
    let Ok(mut events) = Client::connect(root) else {
        return;
    };
    if events.subscribe().is_err() {
        return;
    }
    while let Ok(event) = events.next_event() {
        emit(event);
    }
}
