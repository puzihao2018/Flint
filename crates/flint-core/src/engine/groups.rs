//! "Start all" and "Stop all".
//!
//! Every service is in Start all unless the user leaves it out
//! ([`Config::skip_start_all`]). Services that a service in Start all uses
//! (its connections) start first, even when they are left out, so that a
//! chat app never starts without the model server it talks to. Stop all stops
//! every service that runs or is starting; installs keep going.
use super::*;
use std::collections::BTreeSet;

/// What Start all or Stop all did for one service.
#[derive(Clone, Debug, Serialize)]
pub struct GroupResult {
    pub id: String,
    /// `started`, `running` (already running or busy), `skipped` (not
    /// installed, or left interrupted), `failed`; for Stop all `stopping`.
    pub outcome: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<Message>,
}

impl Engine {
    /// Put a service in Start all, or leave it out.
    pub fn set_start_all(&self, id: &str, included: bool) -> Result<View> {
        let mut inner = self.state();
        let e = inner.get_mut(id).ok_or_else(|| msg!("service_not_found"))?;
        if e.removing {
            return Err(msg!("service_being_removed"));
        }
        if e.view.config.skip_start_all != included {
            return Ok(e.view.clone());
        }
        e.view.config.skip_start_all = !included;
        if let Err(error) = self.save_entries(&inner) {
            if let Some(e) = inner.get_mut(id) {
                e.view.config.skip_start_all = included;
            }
            return Err(error);
        }
        Ok(inner[id].view.clone())
    }

    /// The services Start all starts, each after the services it uses.
    pub fn start_all_order(&self) -> Vec<String> {
        let inner = self.state();
        let mut names: Vec<(&String, &Entry)> = inner.iter().collect();
        names.sort_by(|a, b| {
            let key = |e: &Entry| e.view.config.name.to_lowercase();
            key(a.1).cmp(&key(b.1)).then(a.0.cmp(b.0))
        });
        let mut order = Vec::new();
        let mut seen = BTreeSet::new();
        fn visit(
            id: &str,
            inner: &BTreeMap<String, Entry>,
            seen: &mut BTreeSet<String>,
            order: &mut Vec<String>,
        ) {
            if !seen.insert(id.to_owned()) {
                return;
            }
            let Some(e) = inner.get(id) else { return };
            for c in e.view.config.connections.values() {
                visit(&c.service, inner, seen, order);
            }
            order.push(id.to_owned());
        }
        for (id, e) in names {
            if !e.view.config.skip_start_all {
                visit(id, &inner, &mut seen, &mut order);
            }
        }
        order
    }

    /// Start every service in Start all that is installed and not running.
    /// One that cannot start shows why and the others still start.
    pub fn start_all(&self) -> Vec<GroupResult> {
        self.start_all_order()
            .into_iter()
            .map(|id| {
                let v = match self.view(&id) {
                    Ok(v) => v,
                    Err(reason) => return result(id, "failed", Some(reason)),
                };
                if v.status != "stopped" && v.status != "error" && v.status != "interrupted" {
                    return result(id, "running", None);
                }
                if !v.config.installed {
                    return result(id, "skipped", Some(msg!("install_first")));
                }
                self.log(&id, msg!("group_starting"));
                match self.start_unattended(&id) {
                    Ok(()) => result(id, "started", None),
                    Err(reason) => {
                        let error = msg!("auto_start_failed", error = &reason);
                        self.log(&id, &error);
                        self.update(&id, |e| e.view.error = Some(error));
                        let outcome = if v.status == "interrupted" {
                            "skipped"
                        } else {
                            "failed"
                        };
                        result(id, outcome, Some(reason))
                    }
                }
            })
            .collect()
    }

    /// Stop every service that runs or is starting.
    pub fn stop_all(&self) -> Vec<GroupResult> {
        let ids: Vec<String> = self
            .state()
            .values()
            .filter(|e| e.busy && (e.view.status == "running" || e.view.status == "starting"))
            .map(|e| e.view.config.id.clone())
            .collect();
        ids.into_iter()
            .map(|id| match self.stop(&id) {
                Ok(()) => result(id, "stopping", None),
                Err(reason) => result(id, "failed", Some(reason)),
            })
            .collect()
    }
}

fn result(id: String, outcome: &'static str, reason: Option<Message>) -> GroupResult {
    GroupResult {
        id,
        outcome,
        reason,
    }
}
