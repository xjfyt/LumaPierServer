use super::*;

#[path = "atlas_tests.rs"]
mod atlas_tests;
#[path = "avc_tests.rs"]
mod avc_tests;
#[path = "catalog_tests.rs"]
mod catalog_tests;
#[path = "mobile_session_tests.rs"]
mod mobile_session_tests;
#[path = "mobile_tests.rs"]
mod mobile_tests;
#[path = "overview_tests.rs"]
mod overview_tests;
#[path = "regions_tests.rs"]
mod regions_tests;
#[path = "task_tests.rs"]
mod task_tests;
#[path = "transport_tests.rs"]
mod transport_tests;

struct Desk(Link, mpsc::Receiver<Packet>);

impl Desk {
    fn join(hub: &mut Hub, id: &str, owner: i32) -> Self {
        Self::connect(hub, id, owner, false)
    }

    fn connect(hub: &mut Hub, id: &str, owner: i32, v2: bool) -> Self {
        Self::negotiated(hub, id, owner, v2, v2)
    }

    fn negotiated(hub: &mut Hub, id: &str, owner: i32, v2: bool, catalog: bool) -> Self {
        Self::with_video(hub, id, owner, v2, catalog, VideoMode::Full)
    }
    fn with_video(
        hub: &mut Hub,
        id: &str,
        owner: i32,
        v2: bool,
        catalog: bool,
        video: VideoMode,
    ) -> Self {
        Self::extended(hub, id, owner, v2, catalog, video, Extensions::default())
    }
    fn extended(
        hub: &mut Hub,
        id: &str,
        owner: i32,
        v2: bool,
        catalog: bool,
        video: VideoMode,
        extensions: Extensions,
    ) -> Self {
        let (link, rx) = hub
            .join(
                Identity {
                    role: Role::Windows,
                    id: id.into(),
                    owner,
                    session: 1,
                    name: "Laptop".into(),
                },
                v2,
                catalog,
                video,
                extensions,
            )
            .unwrap();
        let mut desk = Desk(link, rx);
        let mut ready = json!({"type":"ready","id":id});
        if v2 {
            ready["tools"] = json!(true);
            if catalog {
                ready["catalog"] = json!(true);
            }
        }
        assert_eq!(desk.recv(), ready);
        desk
    }

    fn recv(&mut self) -> Value {
        let Packet::Control { text, .. } = self.1.try_recv().unwrap() else {
            panic!("expected control packet")
        };
        serde_json::from_str(&text).unwrap()
    }

    fn send(&self, hub: &mut Hub, value: Value) {
        assert!(hub.command(&self.0, serde_json::from_value(value).unwrap()));
    }
}

fn invite(same: bool, watch: bool) -> (Hub, Desk, Desk, Value) {
    offer(same, watch, false, false)
}

fn offer(same: bool, watch: bool, viewer_v2: bool, host_v2: bool) -> (Hub, Desk, Desk, Value) {
    let mut h = Hub::default();
    let mut a = Desk::connect(&mut h, "1000000001", 1, viewer_v2);
    let mut b = Desk::connect(&mut h, "1000000002", if same { 1 } else { 2 }, host_v2);
    a.send(&mut h, json!({"type":"call","id":b.0.id,"watch":watch}));
    let waiting = a.recv();
    assert_eq!(waiting["type"], "waiting");
    let sid = waiting["sid"].clone();
    assert_eq!(
        b.recv(),
        json!({"type":"offer","sid":sid,"id":a.0.id,"name":"Laptop","same":same,"watch":watch})
    );
    (h, a, b, sid)
}

fn start(h: &mut Hub, a: &mut Desk, b: &mut Desk, sid: &Value) {
    b.send(h, json!({"type":"accept","sid":sid}));
    let expected = json!({"type":"started","sid":sid});
    assert_eq!(a.recv(), expected);
    assert_eq!(b.recv(), expected);
}

fn frame(sid: &Value) -> Vec<u8> {
    [sid.as_str().unwrap().as_bytes(), &[0xff, 0xd8, 0xff, 0xd9]].concat()
}

fn input(sid: &Value) -> Value {
    json!({"type":"input","sid":sid,"event":{"kind":"button","x":65535,"y":4,"button":0,"down":true}})
}

#[test]
fn host_must_accept_before_frames_or_input_even_for_same_owner() {
    let (mut h, mut a, mut b, sid) = invite(true, false);
    let c = Desk::join(&mut h, "1000000003", 1);
    a.send(&mut h, json!({"type":"accept","sid":sid}));
    c.send(&mut h, json!({"type":"accept","sid":sid}));
    c.send(&mut h, json!({"type":"end","sid":sid}));
    a.send(&mut h, input(&sid));
    assert!(h.frame(&b.0, frame(&sid)));
    assert!(a.1.is_empty() && b.1.is_empty());
    start(&mut h, &mut a, &mut b, &sid);
    c.send(&mut h, input(&sid));
    b.send(&mut h, input(&sid));
    assert!(h.frame(&a.0, frame(&sid)));
    assert!(h.frame(&c.0, frame(&sid)));
    assert!(a.1.is_empty() && b.1.is_empty());
    a.send(&mut h, input(&sid));
    assert_eq!(b.recv(), input(&sid));
    assert!(h.frame(&b.0, frame(&sid)));
    assert_eq!(
        h.take(&a.0, a.1.try_recv().unwrap()).unwrap(),
        Message::Binary(frame(&sid))
    );
}

#[test]
fn watch_forbids_input_and_end_discards_stale_video() {
    let (mut h, mut a, mut b, sid) = invite(false, true);
    start(&mut h, &mut a, &mut b, &sid);
    a.send(&mut h, input(&sid));
    assert!(b.1.is_empty());
    for _ in 0..6 {
        assert!(h.frame(&b.0, frame(&sid)));
    }
    assert_eq!(a.1.len(), 1);
    a.send(&mut h, json!({"type":"end","sid":sid}));
    assert!(h.take(&a.0, a.1.try_recv().unwrap()).is_none());
    assert_eq!(a.recv()["reason"], "closed");
    assert_eq!(b.recv()["reason"], "closed");
    assert!(h.frame(&b.0, frame(&sid)));
    assert!(a.1.is_empty());
}

#[test]
fn replacement_invalidates_old_socket_and_ends_active_session() {
    let (mut h, mut a, mut b, sid) = invite(true, false);
    start(&mut h, &mut a, &mut b, &sid);
    assert!(h
        .join(
            Identity {
                role: Role::Windows,
                id: b.0.id.clone(),
                owner: 1,
                session: 2,
                name: "Laptop".into()
            },
            false,
            false,
            VideoMode::Full,
            Extensions::default()
        )
        .is_none());
    assert!(h.active(sid.as_str().unwrap()).is_some());
    h.peers.get_mut(&b.0.id).unwrap().last_ping -= HEARTBEAT;
    let mut new = Desk::join(&mut h, &b.0.id, 1);
    assert_eq!(a.recv()["reason"], "closed");
    h.leave(&b.0);
    assert!(h.online(&new.0.id));
    assert!(!h.frame(&b.0, frame(&sid)));
    new.send(&mut h, json!({"type":"ping"}));
    assert_eq!(new.recv()["type"], "pong");
    assert!(h.pairs.is_empty());
}

#[test]
fn late_accept_busy_denial_offline_and_self_are_closed() {
    let (mut h, mut a, mut b, sid) = invite(false, false);
    let mut c = Desk::join(&mut h, "1000000003", 2);
    c.send(&mut h, json!({"type":"call","id":b.0.id,"watch":false}));
    assert_eq!(c.recv()["reason"], "busy");
    h.pairs.get_mut(sid.as_str().unwrap()).unwrap().consent =
        Consent::Offered(Instant::now() - OFFER);
    b.send(&mut h, json!({"type":"accept","sid":sid}));
    assert_eq!(a.recv()["reason"], "timeout");
    assert_eq!(b.recv()["reason"], "timeout");
    b.send(&mut h, json!({"type":"call","id":b.0.id,"watch":false}));
    assert_eq!(b.recv()["reason"], "unavailable");
    h.peers.get_mut(&b.0.id).unwrap().last_ping -= HEARTBEAT;
    assert!(!h.online(&b.0.id));
    h.peers.get_mut(&a.0.id).unwrap().checked -= AUTH_TTL;
    assert!(!h.tick(&a.0, true));
    let (mut h, mut a, b, sid) = invite(false, false);
    b.send(&mut h, json!({"type":"end","sid":sid}));
    assert_eq!(a.recv()["reason"], "declined");
}

#[test]
fn rejects_unrecognized_payloads_and_invalid_values() {
    let (mut h, mut a, mut b, sid) = invite(true, false);
    start(&mut h, &mut a, &mut b, &sid);
    assert!(!h.frame(&b.0, vec![0; MAX_FRAME + 1]));
    assert!(!h.frame(&b.0, vec![0; 39]));
    for event in [
        json!({"kind":"key","key":"unknown","down":true}),
        json!({"kind":"scroll","x":1,"y":2,"delta":-11}),
        json!({"kind":"button","x":1,"y":2,"button":3,"down":true}),
    ] {
        a.send(&mut h, json!({"type":"input","sid":sid,"event":event}));
    }
    assert!(b.1.is_empty());
    assert!(serde_json::from_value::<Command>(
        json!({"type":"call","id":a.0.id,"watch":false,"same":true})
    )
    .is_err());
    assert!(serde_json::from_value::<Command>(
        json!({"type":"input","sid":sid,"event":{"kind":"paste","text":"text"}})
    )
    .is_err());
}
fn start_stream(h: &mut Hub, viewer: &mut Desk, host: &mut Desk, sid: &Value, same: bool) {
    host.send(h, json!({"type":"accept","sid":sid}));
    let started = json!({"type":"started","v":2,"sid":sid,"same":same});
    assert_eq!(host.recv(), started);
    assert_eq!(viewer.recv(), started);
}

fn profile(sid: &Value) -> Value {
    json!({"type":"profile","sid":sid,"height":1080,"quality":75,"fps":30,"auto":false})
}

fn candidate(sid: &Value) -> Value {
    json!({"type":"lan","sid":sid,"cert":"AQIDBA==","addrs":["192.168.33.2:55230"]})
}

#[test]
fn negotiation_needs_two_upgraded_desktops() {
    use super::super::supports_v2;
    use axum::http::HeaderMap;
    let mut headers = HeaderMap::new();
    assert!(!supports_v2(&headers));
    headers.insert("x-lumapier-desktop", "3".parse().unwrap());
    assert!(!supports_v2(&headers));
    headers.insert("x-lumapier-desktop", "2".parse().unwrap());
    assert!(supports_v2(&headers));
    headers.append("x-lumapier-desktop", "2".parse().unwrap());
    assert!(!supports_v2(&headers));
    for (x, y) in [(true, false), (false, true), (false, false)] {
        let (mut h, mut a, mut b, sid) = offer(true, false, x, y);
        start(&mut h, &mut a, &mut b, &sid);
        a.send(&mut h, profile(&sid));
        b.send(&mut h, candidate(&sid));
        assert!(a.1.is_empty() && b.1.is_empty());
        a.send(&mut h, input(&sid));
        assert_eq!(b.recv(), input(&sid));
        assert!(h.frame(&b.0, frame(&sid)));
        assert_eq!(
            h.take(&a.0, a.1.try_recv().unwrap()).unwrap(),
            Message::Binary(frame(&sid))
        );
    }
}

#[test]
fn viewer_can_change_stream_and_measure_delay_without_input_grant() {
    let (mut h, mut a, mut b, sid) = offer(false, true, true, true);
    let probe = json!({"type":"probe","sid":sid,"seq":27});
    let echo = json!({"type":"echo","sid":sid,"seq":27});
    for msg in [probe.clone(), profile(&sid), candidate(&sid)] {
        a.send(&mut h, msg);
    }
    assert!(a.1.is_empty() && b.1.is_empty());
    start_stream(&mut h, &mut a, &mut b, &sid, false);
    for msg in [
        candidate(&sid),
        input(&sid),
        echo.clone(),
        json!({"type":"relay","sid":sid}),
    ] {
        a.send(&mut h, msg);
    }
    for msg in [candidate(&sid), profile(&sid), probe.clone()] {
        b.send(&mut h, msg);
    }
    assert!(a.1.is_empty() && b.1.is_empty());
    a.send(&mut h, profile(&sid));
    assert_eq!(b.recv(), profile(&sid));
    a.send(&mut h, probe.clone());
    assert_eq!(b.recv(), probe);
    b.send(&mut h, echo.clone());
    assert_eq!(a.recv(), echo);
}

#[test]
fn direct_candidates_are_scoped_one_shot_and_fallback_is_final() {
    let (mut h, mut a, mut b, sid) = offer(true, false, true, true);
    let c = Desk::connect(&mut h, "1000000003", 1, true);
    a.send(&mut h, candidate(&sid));
    start_stream(&mut h, &mut a, &mut b, &sid, true);
    let relay = json!({"type":"relay","sid":sid});
    for msg in [candidate(&sid), relay.clone(), profile(&sid)] {
        c.send(&mut h, msg);
    }
    let mut invalid = candidate(&sid);
    invalid["cert"] = json!("not valid");
    a.send(&mut h, invalid);
    for _ in 0..2 {
        a.send(&mut h, candidate(&sid));
        b.send(&mut h, candidate(&sid));
    }
    assert_eq!(a.recv(), candidate(&sid));
    assert_eq!(b.recv(), candidate(&sid));
    a.send(&mut h, relay.clone());
    assert_eq!(b.recv(), relay);
    b.send(&mut h, relay);
    assert!(a.1.is_empty() && b.1.is_empty());
    a.send(&mut h, profile(&sid));
    let queued = b.1.try_recv().unwrap();
    a.send(&mut h, json!({"type":"end","sid":sid}));
    assert!(h.take(&b.0, queued).is_none());

    let (mut h, mut a, mut b, sid) = offer(true, false, true, true);
    start_stream(&mut h, &mut a, &mut b, &sid, true);
    b.send(&mut h, json!({"type":"relay","sid":sid}));
    assert_eq!(a.recv()["type"], "relay");
    a.send(&mut h, candidate(&sid));
    assert!(b.1.is_empty());
}

#[test]
fn stream_bounds_are_checked_and_probes_do_not_exhaust_controls() {
    let (mut h, mut a, mut b, sid) = offer(true, false, true, true);
    start_stream(&mut h, &mut a, &mut b, &sid, true);
    for (key, value) in [
        ("height", 1000),
        ("quality", 29),
        ("quality", 96),
        ("fps", 4),
        ("fps", 61),
    ] {
        let mut msg = profile(&sid);
        msg[key] = json!(value);
        a.send(&mut h, msg);
    }
    assert!(b.1.is_empty());
    for seq in 1..=24 {
        a.send(&mut h, json!({"type":"probe","sid":sid,"seq":seq}));
    }
    assert_eq!(b.1.len(), 10);
    for _ in 0..10 {
        assert_eq!(b.recv()["type"], "probe");
    }
    for height in [540, 720, 900, 1080, 1440, 2160] {
        let mut msg = profile(&sid);
        msg["height"] = json!(height);
        a.send(&mut h, msg.clone());
        assert_eq!(b.recv(), msg);
    }
    a.send(&mut h, input(&sid));
    assert_eq!(b.recv(), input(&sid));
}

#[test]
fn negotiation_only_accepts_bounded_private_endpoints() {
    let valid_candidate = |cert: &str, addrs: &[String]| super::valid_candidate(cert, addrs, false);
    for bad in [
        "localhost:5000",
        "10.1.1.1:0",
        "10.0.0.1:1023",
        "192.0.2.1:4000",
        "127.0.0.1:8000",
        "[::1]:8000",
        "169.254.1.1:8000",
    ] {
        assert!(!valid_candidate("AQID", &[bad.into()]));
    }
    let private = [
        "10.1.2.3:32000".into(),
        "172.31.0.3:65535".into(),
        "192.168.10.1:1024".into(),
    ];
    assert!(valid_candidate("AQID", &private));
    assert!(!valid_candidate("", &private));
    assert!(!valid_candidate(&"A".repeat(904), &private));
    assert!(!valid_candidate("AQID", &[]));
    assert!(!valid_candidate(
        "AQID",
        &[private[0].clone(), private[0].clone()]
    ));
    assert!(!valid_candidate(
        "AQID",
        &(0..5)
            .map(|x| format!("10.1.2.3:3000{x}"))
            .collect::<Vec<_>>()
    ));
}

#[test]
fn slow_viewer_gets_latest_frame_and_controls_in_order() {
    let (mut h, mut a, mut b, sid) = invite(true, false);
    start(&mut h, &mut a, &mut b, &sid);
    let mut last = Vec::new();
    for number in 1..=64 {
        last = frame(&sid);
        last.insert(38, number);
        assert!(h.frame(&b.0, last.clone()));
        if number == 7 {
            a.send(&mut h, json!({"type":"ping"}));
        }
    }
    assert_eq!(a.1.len(), 2);
    assert_eq!(
        h.take(&a.0, a.1.try_recv().unwrap()),
        Some(Message::Binary(last))
    );
    assert_eq!(a.recv(), json!({"type":"pong"}));
    assert!(h.frame(&b.0, frame(&sid)));
    assert_eq!(
        h.take(&a.0, a.1.try_recv().unwrap()),
        Some(Message::Binary(frame(&sid)))
    );
    assert!(a.1.is_empty());
}
