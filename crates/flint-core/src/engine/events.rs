//! Change notifications for front ends.
//!
//! Every change to the service registry goes through [`State`], a guard over
//! the registry lock. When a guard that was used for writing is dropped, it
//! compares each service with what subscribers last saw and sends one event
//! per service that changed. Engine code therefore cannot forget to notify:
//! there is no other way to mutate a service.
use super::{Engine, Entry, View};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    ops::{Deref, DerefMut},
    sync::{
        mpsc::{channel, Receiver, Sender},
        Mutex, MutexGuard,
    },
};

/// Something a front end should redraw. Serialized with an `event` tag, e.g.
/// `{"event":"service_changed","service":{...}}`.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// A service was added, or its configuration, status, stage, error or
    /// process changed. Carries the whole new view.
    ServiceChanged { service: Box<View> },
    /// A service is no longer registered.
    ServiceRemoved { id: String },
    /// The catalog changed: a newer online index is in use. Front ends
    /// reload it. `serial` is the index's, `None` for the built-in catalog.
    CatalogChanged { serial: Option<u64> },
}

#[derive(Default)]
pub(crate) struct Registry {
    entries: Mutex<BTreeMap<String, Entry>>,
    /// What subscribers have been told, as JSON so any field change counts.
    published: Mutex<BTreeMap<String, Value>>,
    subscribers: Mutex<Vec<Sender<Event>>>,
}

pub(crate) struct State<'a> {
    guard: MutexGuard<'a, BTreeMap<String, Entry>>,
    registry: &'a Registry,
    written: bool,
}
impl Deref for State<'_> {
    type Target = BTreeMap<String, Entry>;
    fn deref(&self) -> &Self::Target {
        &self.guard
    }
}
impl DerefMut for State<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.written = true;
        &mut self.guard
    }
}
impl Drop for State<'_> {
    fn drop(&mut self) {
        if self.written {
            // Still under the registry lock, so events leave in the order the
            // changes happened.
            self.registry.publish(&self.guard);
        }
    }
}

impl Registry {
    fn publish(&self, entries: &BTreeMap<String, Entry>) {
        let mut published = self.published.lock().unwrap();
        let mut events = Vec::new();
        for (id, e) in entries {
            let now = serde_json::to_value(&e.view).unwrap_or(Value::Null);
            if published.get(id) != Some(&now) {
                published.insert(id.clone(), now);
                events.push(Event::ServiceChanged {
                    service: Box::new(e.view.clone()),
                });
            }
        }
        published.retain(|id, _| {
            let keep = entries.contains_key(id);
            if !keep {
                events.push(Event::ServiceRemoved { id: id.clone() });
            }
            keep
        });
        if events.is_empty() {
            return;
        }
        let mut subscribers = self.subscribers.lock().unwrap();
        subscribers.retain(|tx| events.iter().all(|ev| tx.send(ev.clone()).is_ok()));
    }
}

impl Registry {
    /// Sends an event that is not about one service.
    pub(crate) fn send(&self, event: Event) {
        let _entries = self.entries.lock().unwrap();
        let mut subscribers = self.subscribers.lock().unwrap();
        subscribers.retain(|tx| tx.send(event.clone()).is_ok());
    }
}

impl Engine {
    pub(crate) fn state(&self) -> State<'_> {
        State {
            guard: self.registry.entries.lock().unwrap(),
            registry: &self.registry,
            written: false,
        }
    }
    /// Receive every later change. Call [`Engine::views`] after subscribing to
    /// get the starting point; no change is lost between the two calls.
    /// Dropping the receiver unsubscribes.
    pub fn subscribe(&self) -> Receiver<Event> {
        let (tx, rx) = channel();
        // Take the registry lock so no change can be published between this
        // subscription and a snapshot taken right after it.
        let _entries = self.registry.entries.lock().unwrap();
        self.registry.subscribers.lock().unwrap().push(tx);
        rx
    }
}
