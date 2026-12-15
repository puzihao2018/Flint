//! Services that use other services, e.g. Open WebUI chatting through a
//! llama.cpp server.
//!
//! A catalog entry says what its package offers to others (`provides`, such
//! as `openai-api`); a data recipe says what it can use (`uses`) and which
//! environment variables receive the address. [`Engine::connect`] records
//! the choice in [`Config::connections`]; at each start the address is read
//! again from the other service, and a change (its port was edited) is
//! written to the log, never silently.
use super::*;

/// The address of a connected service, for `${use.*}`.
pub(crate) struct Used {
    pub url: String,
    pub endpoint: String,
    pub port: u16,
}

impl Engine {
    /// Connect service `id` to service `to` for one thing `id` can use (the
    /// first `to` provides when `what` is not given), or remove `id`'s
    /// connection for `what` (all of them when `what` is not given).
    pub fn connect(&self, id: &str, what: Option<&str>, to: Option<&str>) -> Result<View> {
        let mut inner = self.state();
        let e = inner.get(id).ok_or_else(|| msg!("service_not_found"))?;
        if e.removing {
            return Err(msg!("service_being_removed"));
        }
        let uses = recipes::find(&e.view.config.recipe)
            .map(|r| r.catalog()["uses"].clone())
            .unwrap_or_default();
        let uses: Vec<&str> = uses
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let mut connections = e.view.config.connections.clone();
        match to {
            Some(to) => {
                if to == id {
                    return Err(msg!("connect_self"));
                }
                let target = inner.get(to).ok_or_else(|| msg!("service_not_found"))?;
                let offers = recipes::find(&target.view.config.recipe)
                    .map(|r| recipes::provides(&r.catalog()))
                    .unwrap_or_default();
                let what = what
                    .map(str::to_owned)
                    .or_else(|| offers.iter().find(|o| uses.contains(&o.as_str())).cloned())
                    .filter(|w| uses.contains(&w.as_str()) && offers.contains(w))
                    .ok_or_else(|| {
                        msg!(
                            "connect_unsupported",
                            name = &e.view.config.name,
                            other = &target.view.config.name
                        )
                    })?;
                connections.insert(
                    what,
                    Connection {
                        service: to.into(),
                        url: base_url(target.view.config.port),
                    },
                );
            }
            None => match what {
                Some(what) => {
                    connections.remove(what);
                }
                None => connections.clear(),
            },
        }
        let old = std::mem::replace(
            &mut inner.get_mut(id).unwrap().view.config.connections,
            connections,
        );
        if let Err(error) = self.save_entries(&inner) {
            inner.get_mut(id).unwrap().view.config.connections = old;
            return Err(error);
        }
        Ok(inner[id].view.clone())
    }

    /// The service `c` uses for `what`, read now. A service that moved to
    /// another port since `c` last started is noted in `c`'s log; a removed
    /// one is skipped with a note.
    pub(crate) fn connected(&self, c: &Config, what: &str) -> Option<Used> {
        let link = c.connections.get(what)?;
        let Ok(v) = self.view(&link.service) else {
            self.log(&c.id, msg!("connection_missing", id = &link.service));
            return None;
        };
        let url = base_url(v.config.port);
        if url != link.url {
            self.log(
                &c.id,
                msg!(
                    "connection_moved",
                    name = &v.config.name,
                    from = &link.url,
                    to = &url
                ),
            );
            let (id, what, fresh) = (c.id.clone(), what.to_owned(), url.clone());
            self.update(&id, |e| {
                if let Some(link) = e.view.config.connections.get_mut(&what) {
                    link.url = fresh;
                }
            });
            let _ = self.save();
        }
        self.log(
            &c.id,
            msg!("connection_using", name = &v.config.name, url = &url),
        );
        Some(Used {
            url,
            endpoint: v.endpoint.clone(),
            port: v.config.port,
        })
    }

    /// Forget connections to a service that is being removed.
    pub(super) fn drop_connections_to(&self, inner: &mut BTreeMap<String, Entry>, id: &str) {
        for e in inner.values_mut() {
            e.view
                .config
                .connections
                .retain(|_, link| link.service != id);
        }
    }
}

pub(crate) fn base_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}
