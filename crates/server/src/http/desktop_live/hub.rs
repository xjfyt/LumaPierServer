//! One live socket per installation, one offer or accepted session per socket.
//! Mutations are synchronous; no network operation ever holds the registry lock.
use super::protocol::Command;
use axum::extract::ws::Message;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use tokio::sync::mpsc;
use uuid::Uuid;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

const MAX_PEERS: usize = 2048;
const MAX_PAIRS: usize = 96;
const QUEUE: usize = 128;
const HEARTBEAT: Duration = Duration::from_secs(16);
const OFFER: Duration = Duration::from_secs(35);
const CALL_INTERVAL: Duration = Duration::from_secs(2);
const AUTH_TTL: Duration = Duration::from_secs(10);
pub(super) const MAX_FRAME: usize = 36 + 1024 * 1024;

pub(super) struct Identity {
    pub id: String,
    pub owner: i32,
    pub name: String,
    pub session: i32,
}

pub(super) struct Link {
    pub id: String,
    generation: Uuid,
}

pub(super) struct Packet {
    pub message: Message,
    // Drop stale frames, input and started notifications at dequeue as well.
    active: Option<String>,
}

struct Peer {
    generation: Uuid,
    owner: i32,
    name: String,
    sender: mpsc::Sender<Packet>,
    sid: Option<String>,
    last_ping: Instant,
    checked: Instant,
    last_call: Option<Instant>,
}

impl Peer {
    fn available(&self) -> bool {
        !self.sender.is_closed()
            && self.last_ping.elapsed() < HEARTBEAT
            && self.checked.elapsed() < AUTH_TTL
    }
}

struct Pair {
    viewer: String,
    host: String,
    watch: bool,
    offered: Instant,
    accepted: bool,
}

#[derive(Default)]
pub(super) struct Hub {
    peers: HashMap<String, Peer>,
    pairs: HashMap<String, Pair>,
}

impl Hub {
    pub fn online(&self, id: &str) -> bool {
        self.peers.get(id).is_some_and(Peer::available)
    }

    pub fn join(&mut self, identity: Identity) -> Option<(Link, mpsc::Receiver<Packet>)> {
        let Identity {
            id, name, owner, ..
        } = identity;
        if self.online(&id) || (self.peers.len() >= MAX_PEERS && !self.peers.contains_key(&id)) {
            return None;
        }
        self.remove(&id);
        let (sender, receiver) = mpsc::channel(QUEUE);
        let generation = Uuid::new_v4();
        self.peers.insert(
            id.clone(),
            Peer {
                generation,
                owner,
                name,
                sender,
                sid: None,
                last_ping: Instant::now(),
                checked: Instant::now(),
                last_call: None,
            },
        );
        self.notify(&id, json!({"type":"ready","id":id}));
        Some((Link { id, generation }, receiver))
    }

    pub fn leave(&mut self, link: &Link) {
        if self.matches(link) {
            self.remove(&link.id);
        }
    }

    fn remove(&mut self, id: &str) {
        if let Some(sid) = self.peers.remove(id).and_then(|p| p.sid) {
            self.end(&sid, "closed");
        }
    }

    fn end(&mut self, sid: &str, reason: &str) {
        let Some(pair) = self.pairs.remove(sid) else {
            return;
        };
        for id in [pair.viewer, pair.host] {
            if let Some(peer) = self.peers.get_mut(&id) {
                peer.sid = None;
                self.notify(&id, json!({"type":"ended","sid":sid,"reason":reason}));
            }
        }
    }

    fn notify(&mut self, id: &str, value: Value) {
        self.send(id, Message::Text(value.to_string()), None);
    }

    fn send(&mut self, id: &str, message: Message, active: Option<String>) {
        let Some(peer) = self.peers.get(id) else {
            return;
        };
        // At most two frames in the outbound queue. Drop video under pressure,
        // but never silently lose a key-up or a consent control message.
        if matches!(message, Message::Binary(_)) && peer.sender.capacity() <= QUEUE - 2 {
            return;
        }
        if peer.sender.try_send(Packet { message, active }).is_err() {
            self.remove(id);
        }
    }

    fn matches(&self, link: &Link) -> bool {
        self.peers
            .get(&link.id)
            .is_some_and(|p| p.generation == link.generation)
    }

    pub fn tick(&mut self, link: &Link, checked: bool) -> bool {
        if !self.matches(link) {
            return false;
        }
        let Some(peer) = self.peers.get_mut(&link.id) else {
            return false;
        };
        if !peer.available() {
            return false;
        }
        if checked {
            peer.checked = Instant::now();
        }
        if let Some(sid) = peer.sid.clone() {
            if self
                .pairs
                .get(&sid)
                .is_some_and(|p| !p.accepted && p.offered.elapsed() >= OFFER)
            {
                self.end(&sid, "timeout");
            }
        }
        true
    }

    pub fn deliverable(&self, link: &Link, packet: &Packet) -> bool {
        self.matches(link)
            && self.online(&link.id)
            && packet
                .active
                .as_ref()
                .is_none_or(|sid| self.active(sid).is_some())
    }

    fn active(&self, sid: &str) -> Option<&Pair> {
        self.pairs
            .get(sid)
            .filter(|p| p.accepted && self.online(&p.viewer) && self.online(&p.host))
    }

    fn call(&mut self, from: &str, id: &str, watch: bool) {
        let Some(caller) = self.peers.get_mut(from) else {
            return;
        };
        if caller.sid.is_some() {
            // A crossed invitation must not supersede the existing offer.
            self.notify(from, json!({"type":"ended","reason":"busy"}));
            return;
        }
        if caller
            .last_call
            .is_some_and(|t| t.elapsed() < CALL_INTERVAL)
            || self.pairs.len() >= MAX_PAIRS
        {
            self.notify(from, json!({"type":"ended","reason":"busy"}));
            return;
        }
        caller.last_call = Some(Instant::now());
        let owner = caller.owner;
        let name = caller.name.clone();
        let Some(host) = self
            .peers
            .get_mut(id)
            .filter(|p| id != from && p.available())
        else {
            self.notify(from, json!({"type":"ended","reason":"unavailable"}));
            return;
        };
        let same = host.owner == owner;
        if host.sid.is_some() {
            let reason = if same { "busy" } else { "unavailable" };
            self.notify(from, json!({"type":"ended","reason":reason}));
            return;
        }
        let sid = Uuid::new_v4().to_string();
        host.sid = Some(sid.clone());
        if let Some(caller) = self.peers.get_mut(from) {
            caller.sid = Some(sid.clone());
        }
        self.pairs.insert(
            sid.clone(),
            Pair {
                viewer: from.into(),
                host: id.into(),
                watch,
                offered: Instant::now(),
                accepted: false,
            },
        );
        self.notify(from, json!({"type":"waiting","sid":sid}));
        if self.pairs.contains_key(&sid) {
            self.notify(
                id,
                json!({"type":"offer","sid":sid,"id":from,"name":name,"same":same,"watch":watch}),
            );
        }
    }

    pub fn command(&mut self, link: &Link, command: Command) -> bool {
        if !self.tick(link, false) {
            return false;
        }
        let from = &link.id;
        match command {
            Command::Ping => {
                if let Some(peer) = self.peers.get_mut(from) {
                    peer.last_ping = Instant::now();
                }
                self.notify(from, json!({"type":"pong"}));
            }
            Command::Call { id, watch } => self.call(from, &id, watch),
            Command::Accept { sid } => {
                let Some(pair) = self.pairs.get_mut(&sid) else {
                    return true;
                };
                if pair.host != *from || pair.accepted {
                    return true;
                }
                pair.accepted = true;
                let viewer = pair.viewer.clone();
                if !self.online(&viewer) {
                    self.end(&sid, "closed");
                    return true;
                }
                for to in [&viewer, from] {
                    let started = json!({"type":"started","sid":sid}).to_string();
                    self.send(to, Message::Text(started), Some(sid.clone()));
                }
            }
            Command::End { sid } => {
                if let Some(pair) = self.pairs.get(&sid) {
                    if pair.host == *from || pair.viewer == *from {
                        let reason = if pair.host == *from && !pair.accepted {
                            "declined"
                        } else {
                            "closed"
                        };
                        self.end(&sid, reason);
                    }
                }
            }
            Command::Input { sid, event } => {
                let Some(pair) = self.active(&sid) else {
                    return true;
                };
                if pair.viewer == *from && !pair.watch && event.valid() {
                    let host = pair.host.clone();
                    let text = json!({"type":"input","sid":sid,"event":event}).to_string();
                    self.send(&host, Message::Text(text), Some(sid));
                }
            }
        }
        true
    }

    pub fn frame(&mut self, link: &Link, bytes: Vec<u8>) -> bool {
        if !self.tick(link, false)
            || !(40..=MAX_FRAME).contains(&bytes.len())
            || !bytes[36..].starts_with(&[0xff, 0xd8])
            || !bytes.ends_with(&[0xff, 0xd9])
        {
            return false;
        }
        let Ok(sid) = std::str::from_utf8(&bytes[..36]) else {
            return false;
        };
        if let Some(pair) = self.active(sid).filter(|pair| pair.host == link.id) {
            let viewer = pair.viewer.clone();
            let id = sid.to_owned();
            self.send(&viewer, Message::Binary(bytes), Some(id));
        }
        true
    }
}
