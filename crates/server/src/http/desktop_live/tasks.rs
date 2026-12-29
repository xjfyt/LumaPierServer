//! Independent, mutually exclusive same-account tasks. A file transfer or
//! power prompt never creates a desktop session or carries remote input.
use super::*;

const TIMEOUT: Duration = Duration::from_secs(60);
const MAX_SIZE: u64 = 64 * 1024 * 1024;
const CHUNK: usize = 64 * 1024;
const HEADER: usize = 4 + 36 + 8;

pub(super) struct Task {
    source: String,
    target: String,
    progress: Instant,
    file: Option<Transfer>,
}

struct Transfer {
    size: u64,
    accepted: bool,
    offset: u64,
    awaiting: Option<u64>,
    queued: Option<Vec<u8>>,
}

impl Task {
    #[cfg(test)]
    pub(super) fn expire(&mut self) {
        self.progress -= TIMEOUT;
    }

    pub(super) fn expired(&self) -> bool {
        self.progress.elapsed() >= TIMEOUT
    }
}

fn valid_file(name: &str, size: u64, digest: &str) -> bool {
    (1..=MAX_SIZE).contains(&size)
        && digest.len() == 64
        && digest.bytes().all(|b| b.is_ascii_digit() || matches!(b,b'a'..=b'f'))
        && (1..=240).contains(&name.len())
        && name.trim() == name
        && !name.ends_with('.')
        && !name.chars().any(|c| c.is_control()
            || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

impl Hub {
    pub(super) fn task_live(&self, sid: &str) -> bool {
        self.tasks
            .get(sid)
            .is_some_and(|t| !t.expired() && self.online(&t.source) && self.online(&t.target))
    }

    pub(super) fn offer_task(&mut self, from: &str, cmd: Command) {
        let Some(source) = self.peers.get_mut(from).filter(|p| p.v2) else {
            return;
        };
        let owner = source.owner;
        let file = matches!(cmd, Command::FileOffer { .. });
        let ended = if file { "file_ended" } else { "power_ended" };
        if source.sid.is_some()
            || source
                .last_call
                .is_some_and(|t| t.elapsed() < CALL_INTERVAL)
            || self.pairs.len() + self.tasks.len() + self.catalogs.len() >= MAX_PAIRS
        {
            self.notify(from, json!({"type":ended,"reason":"busy"}));
            return;
        }
        source.last_call = Some(Instant::now());
        let peer = &source.name;
        let sid = Uuid::new_v4().to_string();
        let (target, offer, transfer) = match cmd {
            Command::FileOffer {
                id,
                name,
                size,
                sha256,
            } => {
                if !valid_file(&name, size, &sha256) {
                    self.notify(from, json!({"type":ended,"reason":"invalid"}));
                    return;
                }
                let offer = json!({"type":"file_offer","sid":sid,"id":from,"peer":peer,"name":name,"size":size,"sha256":sha256});
                (
                    id,
                    offer,
                    Some(Transfer {
                        size,
                        accepted: false,
                        offset: 0,
                        awaiting: None,
                        queued: None,
                    }),
                )
            }
            Command::PowerRequest { id, action } => (
                id,
                json!({"type":"power_offer","sid":sid,"id":from,"peer":peer,"action":action}),
                None,
            ),
            _ => return,
        };
        let Some(dest) = self.peers.get_mut(&target).filter(|p| {
            target != from
                && p.owner == owner
                && p.v2
                && p.role != Role::MobileViewer
                && p.available()
        }) else {
            self.notify(from, json!({"type":ended,"reason":"unavailable"}));
            return;
        };
        if dest.sid.is_some() {
            self.notify(from, json!({"type":ended,"reason":"busy"}));
            return;
        }
        dest.sid = Some(sid.clone());
        if let Some(source) = self.peers.get_mut(from) {
            source.sid = Some(sid.clone());
        }
        self.tasks.insert(
            sid.clone(),
            Task {
                source: from.into(),
                target: target.clone(),
                progress: Instant::now(),
                file: transfer,
            },
        );
        let waiting = if file {
            "file_waiting"
        } else {
            "power_waiting"
        };
        self.notify(from, json!({"type":waiting,"sid":sid}));
        if self.tasks.contains_key(&sid) {
            self.send(&target, offer.to_string(), Some(sid));
        }
    }

    pub(super) fn end_task(&mut self, sid: &str, reason: &str) {
        let Some(t) = self.tasks.remove(sid) else {
            return;
        };
        let kind = if t.file.is_some() {
            "file_ended"
        } else {
            "power_ended"
        };
        for id in [t.source, t.target] {
            if let Some(p) = self
                .peers
                .get_mut(&id)
                .filter(|p| p.sid.as_deref() == Some(sid))
            {
                p.sid = None;
                self.notify(&id, json!({"type":kind,"sid":sid,"reason":reason}));
            }
        }
    }

    pub(super) fn cancel_task(&mut self, from: &str, sid: &str, file: bool) {
        let Some(t) = self
            .tasks
            .get(sid)
            .filter(|t| t.file.is_some() == file && (t.source == from || t.target == from))
        else {
            return;
        };
        let declined = t.target == from && !t.file.as_ref().is_some_and(|f| f.accepted);
        self.end_task(sid, if declined { "declined" } else { "closed" });
    }

    pub(super) fn power_result(&mut self, from: &str, sid: &str, ok: bool) {
        if self.task_live(sid)
            && self
                .tasks
                .get(sid)
                .is_some_and(|t| t.target == from && t.file.is_none())
        {
            self.end_task(sid, if ok { "completed" } else { "failed" });
        }
    }

    pub(super) fn file_accept(&mut self, from: &str, sid: &str) {
        if !self.task_live(sid) {
            return;
        }
        let Some(t) = self.tasks.get_mut(sid).filter(|t| t.target == from) else {
            return;
        };
        let Some(f) = t.file.as_mut().filter(|f| !f.accepted) else {
            return;
        };
        f.accepted = true;
        t.progress = Instant::now();
        for id in [t.target.clone(), t.source.clone()] {
            self.send(
                &id,
                json!({"type":"file_started","sid":sid}).to_string(),
                Some(sid.into()),
            );
        }
    }

    // A sender can have exactly one chunk in flight. The queue holds only a
    // wakeup key, so cancellation immediately releases the pending bytes.
    pub(super) fn chunk(&mut self, link: &Link, bytes: Vec<u8>) {
        let Some(sid) = bytes
            .get(4..40)
            .and_then(|s| std::str::from_utf8(s).ok())
            .map(str::to_owned)
        else {
            return;
        };
        if !self.task_live(&sid) {
            return;
        }
        let Some(t) = self.tasks.get_mut(&sid).filter(|t| t.source == link.id) else {
            return;
        };
        let Some(f) = t.file.as_mut().filter(|f| f.accepted) else {
            return;
        };
        let offset = bytes
            .get(40..HEADER)
            .and_then(|s| s.try_into().ok())
            .map(u64::from_be_bytes);
        if !(HEADER + 1..=HEADER + CHUNK).contains(&bytes.len())
            || f.awaiting.is_some()
            || offset != Some(f.offset)
            || f.offset + (bytes.len() - HEADER) as u64 > f.size
        {
            self.end_task(&sid, "invalid");
            return;
        }
        f.awaiting = Some(f.offset + (bytes.len() - HEADER) as u64);
        f.queued = Some(bytes);
        t.progress = Instant::now();
        if self
            .peers
            .get(&t.target)
            .is_none_or(|p| p.sender.try_send(Packet::FileReady(sid.clone())).is_err())
        {
            self.end_task(&sid, "closed");
        }
    }

    pub(super) fn take_chunk(&mut self, link: &Link, sid: &str) -> Option<Message> {
        if !self.task_live(sid) {
            return None;
        }
        self.tasks
            .get_mut(sid)
            .filter(|t| t.target == link.id)?
            .file
            .as_mut()?
            .queued
            .take()
            .map(Message::Binary)
    }

    pub(super) fn file_ack(&mut self, from: &str, sid: &str, offset: u64) {
        if !self.task_live(sid) {
            return;
        }
        let Some(t) = self.tasks.get_mut(sid).filter(|t| t.target == from) else {
            return;
        };
        let Some(f) = t.file.as_mut().filter(|f| f.accepted) else {
            return;
        };
        if f.queued.is_some() || f.awaiting != Some(offset) {
            self.end_task(sid, "invalid");
            return;
        }
        f.offset = offset;
        f.awaiting = None;
        t.progress = Instant::now();
        let source = t.source.clone();
        let complete = f.size == offset;
        let ack = json!({"type":"file_ack","sid":sid,"offset":offset});
        if complete {
            self.notify(&source, ack);
            self.end_task(sid, "completed");
        } else {
            self.send(&source, ack.to_string(), Some(sid.into()));
        }
    }
}
