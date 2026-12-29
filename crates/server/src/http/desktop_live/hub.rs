//! One live socket per installation, one offer or accepted session per socket.
//! Mutations are synchronous; no network operation ever holds the registry lock.
use super::protocol::{key, valid_candidate, Command, Video, VideoMode};
use super::Role;
use crate::services::desktop_devices::MobileAvailability;
use axum::extract::ws::Message;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

#[path = "catalog.rs"]
mod catalog;
mod mobile;
use mobile::{Channel, Guard};
mod overview;
#[path = "tasks.rs"]
mod tasks;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

const MAX_PEERS: usize = 2048;
const MAX_PAIRS: usize = 96;
const QUEUE: usize = 128;
const MAX_QUEUED_FRAMES: usize = 4;
const HEARTBEAT: Duration = Duration::from_secs(16);
const OFFER: Duration = Duration::from_secs(35);
const ANDROID_AUTHORIZATION: Duration = Duration::from_secs(45);
const CALL_INTERVAL: Duration = Duration::from_secs(2);
const AUTH_TTL: Duration = Duration::from_secs(10);
pub(super) const MAX_FRAME: usize = 36 + 1024 * 1024;

pub(super) struct Identity {
    pub id: String,
    pub owner: i32,
    pub name: String,
    pub session: i32,
    pub role: Role,
}

pub(super) struct Link {
    pub id: String,
    generation: Uuid,
    pub role: Role,
    mobile: MobileCaps,
}

pub(super) enum Packet {
    Control {
        text: String,
        active: Option<String>,
        guard: Guard,
    },
    FrameReady(String, Guard),
    FileReady(String),
}

#[derive(Clone, Copy, Default)]
pub(super) struct Extensions {
    pub mobile: MobileCaps,
    pub avc: bool,
    pub avc_recovery: bool,
    pub tailnet: bool,
    pub feedback: bool,
}

#[derive(Clone, Copy, Default)]
pub(super) struct MobileCaps {
    pub control: bool,
    pub android_host: bool,
    pub display: bool,
    pub lan: bool,
}

struct Peer {
    role: Role,
    extensions: Extensions,
    v2: bool,
    catalog: bool,
    video: VideoMode,
    last_catalog: Option<Instant>,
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Consent {
    Offered(Instant),
    Authorizing(Instant),
    Accepted,
}

impl Consent {
    fn expired(self) -> bool {
        match self {
            Self::Offered(at) => at.elapsed() >= OFFER,
            Self::Authorizing(at) => at.elapsed() >= ANDROID_AUTHORIZATION,
            Self::Accepted => false,
        }
    }
}

struct Pair {
    viewer: String,
    host: String,
    watch: bool,
    channel: Channel,
    consent: Consent,
    stream: Option<Stream>,
    frames: std::collections::VecDeque<(Video, Vec<u8>)>,
    notices: usize,
    // Only the host of this grant can be waiting for a dequeue.
    room: Option<oneshot::Sender<()>>,
}

impl Pair {
    fn accepts(&self, video: &Video) -> bool {
        match video {
            Video::Full => true,
            Video::Avc { .. } => self.stream.as_ref().is_some_and(|s| s.avc),
            Video::Patch { mode, base } => self
                .stream
                .as_ref()
                .is_some_and(|s| s.video >= *mode && s.acknowledged == Some(*base)),
        }
    }
}

#[derive(Default)]
struct Rate {
    start: Option<Instant>,
    count: u8,
}

impl Rate {
    fn allow(&mut self, limit: u8) -> bool {
        if self
            .start
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            self.start = Some(Instant::now());
            self.count = 0;
        }
        if self.count >= limit {
            return false;
        }
        self.count += 1;
        true
    }
}

// Negotiated once per invitation, never reused on another socket. No LAN
// addresses, certificates, frame data or input are retained in this state.
#[derive(Default)]
struct Stream {
    same: bool,
    viewer_sent: bool,
    host_sent: bool,
    tailnet: bool,
    avc: bool,
    avc_recovery: Option<Rate>,
    feedback: Option<Rate>,
    relayed: bool,
    video: VideoMode,
    acknowledged: Option<std::num::NonZeroU32>,
    frame_acks: Rate,
    profiles: Rate,
    text: Rate,
    probes: Rate,
    echoes: Rate,
    catalog: bool,
    requested: Option<String>,
    replied: bool,
}

impl Stream {
    fn allow(&mut self, viewer: bool, cmd: &Command) -> bool {
        match cmd {
            Command::Profile {
                height,
                quality,
                fps,
                mbps,
                ..
            } => {
                viewer
                    && matches!(height, 540 | 720 | 900 | 1080 | 1440 | 2160)
                    && (30..=95).contains(quality)
                    && (5..=60).contains(fps)
                    && (*mbps == 0 || (self.video == VideoMode::Atlas && *mbps <= 100))
                    && self.profiles.allow(16)
            }
            Command::AvcRefresh { .. } => {
                viewer && self.avc && self.avc_recovery.as_mut().is_some_and(|r| r.allow(1))
            }
            Command::AvcStop { .. } if viewer && self.avc => {
                // A decoder fault disables AVC for this grant only. Dropping
                // any in-flight packets must leave JPEG and input usable.
                self.avc = false;
                true
            }
            Command::FrameAck { base, .. }
                if viewer && self.video >= VideoMode::Regions && self.frame_acks.allow(10) =>
            {
                // ACKs always use WSS even when the full image travelled over QUIC.
                self.acknowledged = Some(*base);
                true
            }
            // Decode completions can straddle report intervals, so decoded
            // and received are bounded independently, even in watch mode.
            Command::Feedback {
                kbps,
                received,
                decoded,
                decode_ms,
                ..
            } => {
                viewer
                    && *kbps <= 1_000_000
                    && *received <= 240
                    && *decoded <= 240
                    && *decode_ms <= 5000
                    && self.feedback.as_mut().is_some_and(|r| r.allow(3))
            }
            Command::Probe { .. } => viewer && self.probes.allow(10),
            Command::Echo { .. } => !viewer && self.echoes.allow(10),
            Command::App { app, .. }
                if viewer && self.same && self.catalog && self.requested.is_none() && key(app) =>
            {
                self.requested = Some(app.clone());
                true
            }
            Command::AppResult { app, .. }
                if !viewer
                    && self.same
                    && !self.replied
                    && self.requested.as_ref() == Some(app) =>
            {
                self.replied = true;
                true
            }
            Command::Lan { cert, addrs, .. } if self.same && !self.relayed => {
                let sent = if viewer {
                    &mut self.viewer_sent
                } else {
                    &mut self.host_sent
                };
                if *sent || !valid_candidate(cert, addrs, self.tailnet) {
                    return false;
                }
                *sent = true;
                true
            }
            // A single notification suffices. Both ends already fall back
            // locally if they report failure at the same time.
            Command::Relay { .. } if self.same && !self.relayed => {
                self.relayed = true;
                true
            }
            _ => false,
        }
    }
}

#[derive(Default)]
pub(super) struct Hub {
    peers: HashMap<String, Peer>,
    pairs: HashMap<String, Pair>,
    tasks: HashMap<String, tasks::Task>,
    catalogs: HashMap<String, catalog::Exchange>,
}

impl Hub {
    pub fn online(&self, id: &str) -> bool {
        self.peers.get(id).is_some_and(Peer::available)
    }

    pub fn presence(&self, id: &str, owner: i32) -> Option<MobileAvailability> {
        let peer = self.peers.get(id)?;
        if peer.owner != owner || !peer.available() {
            return None;
        }
        let watch = peer.role == Role::Windows && peer.v2;
        Some(MobileAvailability {
            watch,
            mobile_control: watch && peer.extensions.mobile.control,
            display: watch && peer.extensions.mobile.display,
            busy: peer.sid.is_some(),
        })
    }

    pub fn join(
        &mut self,
        identity: Identity,
        v2: bool,
        catalog: bool,
        video: VideoMode,
        extensions: Extensions,
    ) -> Option<(Link, mpsc::Receiver<Packet>)> {
        let Identity {
            id,
            name,
            owner,
            role,
            ..
        } = identity;
        let mobile = role.mobile();
        let caps = extensions.mobile;
        if !caps.valid_for(role, v2) {
            return None;
        }
        // Mobile links use complete JPEG only, even if a client advertises
        // an unrelated desktop video codec or tool extension.
        let catalog = !mobile && catalog;
        if self.online(&id) || (self.peers.len() >= MAX_PEERS && !self.peers.contains_key(&id)) {
            return None;
        }
        self.remove(&id);
        let (sender, receiver) = mpsc::channel(QUEUE);
        let generation = Uuid::new_v4();
        self.peers.insert(
            id.clone(),
            Peer {
                role,
                extensions: if mobile {
                    Extensions {
                        mobile: caps,
                        ..Default::default()
                    }
                } else {
                    extensions
                },
                v2,
                catalog: v2 && catalog,
                video: if v2 && !mobile {
                    video
                } else {
                    VideoMode::Full
                },
                last_catalog: None,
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
        let mut ready = if caps.android_host {
            json!({"type":"ready","id":id,"android_host":true,"android_authorizing":true})
        } else if mobile {
            json!({"type":"ready","id":id,"viewer":true})
        } else if v2 && catalog {
            json!({"type":"ready","id":id,"tools":true,"catalog":true})
        } else if v2 {
            json!({"type":"ready","id":id,"tools":true})
        } else {
            json!({"type":"ready","id":id})
        };
        caps.advertise(&mut ready, role);
        self.notify(&id, ready);
        Some((
            Link {
                id,
                generation,
                role,
                mobile: caps,
            },
            receiver,
        ))
    }

    pub fn leave(&mut self, link: &Link) {
        if self.matches(link) {
            self.remove(&link.id);
        }
    }

    fn remove(&mut self, id: &str) {
        if let Some(sid) = self.peers.remove(id).and_then(|p| p.sid) {
            self.end(&sid, "closed");
            self.end_task(&sid, "closed");
            self.finish_catalog(&sid, None);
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
        self.send(id, value.to_string(), None);
    }

    fn send(&mut self, id: &str, text: String, active: Option<String>) {
        self.send_guarded(id, text, active, Guard::Always)
    }

    fn send_guarded(&mut self, id: &str, text: String, active: Option<String>, guard: Guard) {
        let Some(peer) = self.peers.get(id) else {
            return;
        };
        // Never silently lose a key-up or a consent control message.
        if peer
            .sender
            .try_send(Packet::Control {
                text,
                active,
                guard,
            })
            .is_err()
        {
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
                .catalogs
                .get(&sid)
                .is_some_and(catalog::Exchange::expired)
            {
                self.finish_catalog(&sid, None);
            }
            if self.tasks.get(&sid).is_some_and(tasks::Task::expired) {
                self.end_task(&sid, "timeout");
            }
            if self.pairs.get(&sid).is_some_and(|p| p.consent.expired()) {
                self.end(&sid, "timeout");
            }
        }
        true
    }

    // Discard stale frames, inputs and start notifications at dequeue.
    pub fn take(&mut self, link: &Link, packet: Packet) -> Option<Message> {
        if !self.matches(link) || !self.online(&link.id) {
            return None;
        }
        match packet {
            Packet::Control {
                text,
                active,
                guard,
            } => {
                if let Some(sid) = active {
                    if guard == Guard::Authorizing {
                        // A cancelled invitation must not open a late OS permission dialog.
                        let pair = self.pairs.get(&sid)?;
                        if pair.host != link.id
                            || !matches!(pair.consent, Consent::Authorizing(_))
                            || pair.consent.expired()
                            || !self.online(&pair.viewer)
                        {
                            return None;
                        }
                    } else if let Some(pair) = self.active(&sid) {
                        if !pair.channel.current(guard) {
                            return None;
                        }
                    } else if !self.task_live(&sid) && !self.catalog_live(&sid) {
                        return None;
                    }
                }
                Some(Message::Text(text))
            }
            Packet::FrameReady(sid, guard) => {
                self.active(&sid)
                    .filter(|p| p.viewer == link.id && p.channel.current(guard))?;
                let pair = self.pairs.get_mut(&sid)?;
                pair.notices = pair.notices.saturating_sub(1);
                let (video, bytes) = pair.frames.pop_front()?;
                if let Some(room) = pair.room.take() {
                    let _ = room.send(());
                }
                // The viewer may have acknowledged another base while this
                // packet was queued, e.g. while moving from QUIC to WSS.
                pair.accepts(&video).then_some(Message::Binary(bytes))
            }
            Packet::FileReady(sid) => self.take_chunk(link, &sid),
        }
    }

    fn active(&self, sid: &str) -> Option<&Pair> {
        self.pairs.get(sid).filter(|p| {
            p.consent == Consent::Accepted && self.online(&p.viewer) && self.online(&p.host)
        })
    }

    fn call(&mut self, from: &str, id: &str, watch: bool, display: bool) {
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
            || self.pairs.len() + self.tasks.len() + self.catalogs.len() >= MAX_PAIRS
        {
            self.notify(from, json!({"type":"ended","reason":"busy"}));
            return;
        }
        caller.last_call = Some(Instant::now());
        let owner = caller.owner;
        let viewer_role = caller.role;
        let viewer_v2 = caller.v2;
        let caller_catalog = caller.catalog;
        let caller_video = caller.video;
        let extensions = caller.extensions;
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
        let Some(channel) = Channel::negotiate(
            viewer_role,
            extensions.mobile,
            host,
            same && viewer_v2 && host.v2,
            watch,
            display,
        ) else {
            self.notify(from, json!({"type":"ended","reason":"unavailable"}));
            return;
        };
        let avc = extensions.avc && host.extensions.avc;
        let stream = (viewer_v2 && host.v2).then_some(Stream {
            same,
            // Mobile signaling never uses desktop QUIC candidates.
            relayed: channel.mobile(),
            catalog: caller_catalog && host.catalog,
            video: caller_video.min(host.video),
            tailnet: same && extensions.tailnet && host.extensions.tailnet,
            avc,
            avc_recovery: (avc && extensions.avc_recovery && host.extensions.avc_recovery)
                .then(Rate::default),
            feedback: (extensions.feedback && host.extensions.feedback).then(Rate::default),
            ..Stream::default()
        });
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
                channel,
                consent: Consent::Offered(Instant::now()),
                stream,
                frames: Default::default(),
                notices: 0,
                room: None,
            },
        );
        self.notify(from, json!({"type":"waiting","sid":sid}));
        if self.pairs.contains_key(&sid) {
            let mut offer =
                json!({"type":"offer","sid":sid,"id":from,"name":name,"same":same,"watch":watch});
            channel.describe(&mut offer, false);
            self.notify(id, offer);
        }
    }

    pub fn command(&mut self, link: &Link, command: Command) -> bool {
        if !self.tick(link, false) {
            return false;
        }
        let from = &link.id;
        if link.role.mobile() && !link.mobile.allows(&command) {
            return true;
        }
        match command {
            Command::Ping => {
                if let Some(peer) = self.peers.get_mut(from) {
                    peer.last_ping = Instant::now();
                }
                self.notify(from, json!({"type":"pong"}));
            }
            Command::Call { id, watch, display } => self.call(from, &id, watch, display),
            Command::Authorizing { sid } => self.android_authorizing(link, sid),
            Command::Accept { sid } => {
                let Some(pair) = self.pairs.get_mut(&sid) else {
                    return true;
                };
                if pair.host != *from || pair.consent == Consent::Accepted {
                    return true;
                }
                pair.consent = Consent::Accepted;
                let channel = pair.channel;
                let mut started = json!({"type":"started","sid":sid});
                if channel.mobile() && !pair.watch {
                    started["control"] = json!(true);
                }
                let viewer = pair.viewer.clone();
                if let Some(stream) = &pair.stream {
                    started["v"] = json!(2);
                    started["same"] = json!(stream.same);
                    if stream.tailnet {
                        started["tailnet"] = json!(true);
                    }
                    if stream.avc {
                        started["avc"] = json!(true);
                    }
                    if stream.avc_recovery.is_some() {
                        started["avc_recovery"] = json!(true);
                    }
                    if stream.feedback.is_some() {
                        started["feedback"] = json!(true);
                    }
                    if stream.video >= VideoMode::Regions {
                        started["regions"] = json!(true);
                    }
                    if stream.video == VideoMode::Atlas {
                        started["atlas"] = json!(true);
                    }
                }
                if !self.online(&viewer) {
                    self.end(&sid, "closed");
                    return true;
                }
                channel.describe(&mut started, true);
                self.send(&viewer, started.to_string(), Some(sid.clone()));
                channel.describe(&mut started, false);
                self.send(from, started.to_string(), Some(sid.clone()));
                if let Some(windows) = channel.relay_notice(&viewer, from) {
                    self.send(
                        windows,
                        json!({"type":"relay","sid":sid}).to_string(),
                        Some(sid),
                    );
                }
            }
            Command::End { sid } => {
                if let Some(pair) = self.pairs.get(&sid) {
                    if pair.host == *from || pair.viewer == *from {
                        let reason = if pair.host == *from && pair.consent != Consent::Accepted {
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
                    let Some(guard) = pair.channel.relay_guard() else {
                        return true;
                    };
                    let host = pair.host.clone();
                    let text = json!({"type":"input","sid":sid,"event":event}).to_string();
                    self.send_guarded(&host, text, Some(sid), guard);
                }
            }
            Command::Profile { ref sid, .. }
            | Command::Text { ref sid, .. }
            | Command::MobileLan { ref sid, .. }
            | Command::MobileConnected { ref sid }
            | Command::App { ref sid, .. }
            | Command::AppResult { ref sid, .. }
            | Command::FrameAck { ref sid, .. }
            | Command::AvcRefresh { ref sid }
            | Command::AvcStop { ref sid }
            | Command::Feedback { ref sid, .. }
            | Command::Probe { ref sid, .. }
            | Command::Echo { ref sid, .. }
            | Command::Lan { ref sid, .. }
            | Command::Relay { ref sid } => {
                self.forward(from, sid, &command);
            }
            Command::FileOffer { .. } | Command::PowerRequest { .. } => {
                self.offer_task(from, command)
            }
            Command::FileAccept { sid } => self.file_accept(from, &sid),
            Command::FileAck { sid, offset } => self.file_ack(from, &sid, offset),
            Command::PowerResult { sid, ok } => self.power_result(from, &sid, ok),
            Command::FileEnd { sid } => self.cancel_task(from, &sid, true),
            Command::PowerEnd { sid } => self.cancel_task(from, &sid, false),
            Command::CatalogRequest { peer, rid } => self.ask_catalog(from, &peer, rid),
            Command::CatalogCancel { rid } => self.answer_catalog(from, &rid, true, None),
            Command::CatalogError { rid } => self.answer_catalog(from, &rid, false, None),
            Command::CatalogResult { ref rid, .. } => {
                self.answer_catalog(from, rid, false, Some(&command))
            }
        }
        true
    }

    fn forward(&mut self, from: &str, sid: &str, command: &Command) {
        let Some(pair) = self.active(sid) else {
            return;
        };
        let viewer = pair.viewer == from;
        if pair.watch && matches!(command, Command::App { .. } | Command::AppResult { .. }) {
            return;
        }
        if !viewer && pair.host != from {
            return;
        }
        let to = if viewer { &pair.host } else { &pair.viewer }.clone();
        if pair.channel.mobile()
            && matches!(
                command,
                Command::MobileLan { .. }
                    | Command::MobileConnected { .. }
                    | Command::Relay { .. }
                    | Command::Text { .. }
            )
        {
            self.mobile_signal(sid, viewer, &to, command);
            return;
        }
        let Some(guard) = pair.channel.profile_guard(command) else {
            return;
        };
        let Some(Pair {
            stream: Some(stream),
            room,
            ..
        }) = self.pairs.get_mut(sid)
        else {
            return;
        };
        if stream.allow(viewer, command) {
            if matches!(command, Command::AvcStop { .. }) {
                *room = None;
            }
            if let Ok(text) = serde_json::to_string(command) {
                self.send_guarded(&to, text, Some(sid.into()), guard);
            }
        }
    }

    #[cfg(test)]
    fn frame(&mut self, link: &Link, bytes: Vec<u8>) -> bool {
        self.enqueue(link, bytes, &mut None)
    }

    pub(super) fn enqueue(
        &mut self,
        link: &Link,
        bytes: Vec<u8>,
        wait: &mut Option<oneshot::Receiver<()>>,
    ) -> bool {
        if !self.tick(link, false) || (link.role.mobile() && !link.mobile.android_host) {
            return false;
        }
        if bytes.starts_with(b"LPF1") {
            if link.role.mobile() {
                return false;
            }
            self.chunk(link, bytes);
            return true;
        }
        if !(40..=MAX_FRAME).contains(&bytes.len()) {
            return false;
        }
        let Some(video) = Video::parse(&bytes[36..]) else {
            return false;
        };
        let Ok(sid) = std::str::from_utf8(&bytes[..36]) else {
            return false;
        };
        let Some(pair) = self.active(sid).filter(|pair| pair.host == link.id) else {
            return true;
        };
        let Some(guard) = pair.channel.relay_guard() else {
            return true;
        };
        if !pair.accepts(&video) {
            // Delayed regions must never displace a pending full frame.
            return true;
        }
        // A full JPEG, a patch against a confirmed JPEG, or an AVC IDR
        // supersedes every pending picture. Only dependent AVC pictures
        // need FIFO delivery. Never let a slow receiver build a long queue.
        let append = matches!(video, Video::Avc { key: false });
        if append
            && (pair.frames.len() >= MAX_QUEUED_FRAMES
                || pair.frames.iter().map(|(_, b)| b.len() - 36).sum::<usize>() + bytes.len()
                    > MAX_FRAME)
        {
            return true;
        }
        // Reuse outstanding notices when a repair replaces the entire queue.
        let notify = pair.notices <= if append { pair.frames.len() } else { 0 };
        if notify {
            let Some(viewer) = self.peers.get(&pair.viewer) else {
                return true;
            };
            if viewer
                .sender
                .try_send(Packet::FrameReady(sid.into(), guard))
                .is_err()
            {
                return true;
            }
        }
        if let Some(pair) = self.pairs.get_mut(sid) {
            pair.notices += usize::from(notify);
            if !append {
                pair.frames.clear();
                pair.room = None;
            }
            pair.frames.push_back((video, bytes));
            // Only a successful P can fill the last slot. A timed-out
            // writer won't wait again until a slot actually opens.
            if pair.frames.len() == MAX_QUEUED_FRAMES {
                let (ready, receiver) = oneshot::channel();
                pair.room = Some(ready);
                *wait = Some(receiver);
            }
        }
        true
    }
}
