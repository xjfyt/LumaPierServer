//! A single-use catalog request is not a control grant. The requester picks
//! a public correlation ID; the registry reserves its own private slot key.
use super::*;

const TIMEOUT: Duration = Duration::from_secs(120);

pub(super) struct Exchange {
    source: String,
    target: String,
    rid: String,
    created: Instant,
}

impl Exchange {
    pub(super) fn expired(&self) -> bool {
        self.created.elapsed() >= TIMEOUT
    }
    #[cfg(test)]
    pub(super) fn expire(&mut self) {
        self.created -= TIMEOUT;
    }
}

impl Hub {
    pub(super) fn catalog_live(&self, sid: &str) -> bool {
        self.catalogs
            .get(sid)
            .is_some_and(|c| !c.expired() && self.online(&c.source) && self.online(&c.target))
    }

    pub(in super::super) fn expects_catalog(&self, link: &Link, rid: &str) -> bool {
        self.matches(link)
            && self
                .peers
                .get(&link.id)
                .and_then(|p| p.sid.as_deref())
                .is_some_and(|sid| {
                    self.catalog_live(sid)
                        && self
                            .catalogs
                            .get(sid)
                            .is_some_and(|c| c.target == link.id && c.rid == rid)
                })
    }

    pub(super) fn ask_catalog(&mut self, from: &str, target: &str, rid: String) {
        let Some(caller) = self.peers.get_mut(from) else {
            return;
        };
        if !key(&rid) {
            return;
        }
        let error = json!({"type":"catalog_error","rid":rid});
        if !caller.catalog
            || caller.sid.is_some()
            || from == target
            || caller
                .last_catalog
                .is_some_and(|t| t.elapsed() < CALL_INTERVAL)
            || self.pairs.len() + self.tasks.len() + self.catalogs.len() >= MAX_PAIRS
        {
            self.notify(from, error);
            return;
        }
        caller.last_catalog = Some(Instant::now());
        let owner = caller.owner;
        let Some(dest) = self
            .peers
            .get_mut(target)
            .filter(|p| p.catalog && p.owner == owner && p.available() && p.sid.is_none())
        else {
            self.notify(from, error);
            return;
        };
        let sid = Uuid::new_v4().to_string();
        dest.sid = Some(sid.clone());
        if let Some(p) = self.peers.get_mut(from) {
            p.sid = Some(sid.clone());
        }
        let offer = json!({"type":"catalog_offer","peer":from,"rid":rid});
        self.catalogs.insert(
            sid.clone(),
            Exchange {
                source: from.to_owned(),
                target: target.to_owned(),
                rid,
                created: Instant::now(),
            },
        );
        self.send(target, offer.to_string(), Some(sid));
    }

    pub(super) fn answer_catalog(
        &mut self,
        from: &str,
        rid: &str,
        cancel: bool,
        result: Option<&Command>,
    ) {
        let Some(sid) = self.peers.get(from).and_then(|p| p.sid.clone()) else {
            return;
        };
        let Some(c) = self.catalogs.get(&sid) else {
            return;
        };
        if c.rid != rid || (if cancel { &c.source } else { &c.target }) != from {
            return;
        }
        let reply = result
            .filter(|_| self.catalog_live(&sid))
            .and_then(|cmd| serde_json::to_string(cmd).ok());
        self.finish_catalog(&sid, reply);
    }

    pub(super) fn finish_catalog(&mut self, sid: &str, result: Option<String>) {
        let Some(c) = self.catalogs.remove(sid) else {
            return;
        };
        for id in [&c.source, &c.target] {
            if let Some(p) = self
                .peers
                .get_mut(id)
                .filter(|p| p.sid.as_deref() == Some(sid))
            {
                p.sid = None;
            }
        }
        if let Some(reply) = result {
            self.send(&c.source, reply, None);
        } else {
            let e = json!({"type":"catalog_error","rid":c.rid});
            self.notify(&c.source, e.clone());
            self.notify(&c.target, e);
        }
    }
}
