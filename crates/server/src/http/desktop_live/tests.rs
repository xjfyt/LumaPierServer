use super::*;

struct Desk(Link, mpsc::Receiver<Packet>);

impl Desk {
    fn join(hub: &mut Hub, id: &str, owner: i32) -> Self {
        let (link, rx) = hub
            .join(Identity {
                id: id.into(),
                owner,
                session: 1,
                name: "Laptop".into(),
            })
            .unwrap();
        let mut desk = Desk(link, rx);
        assert_eq!(desk.recv(), json!({"type":"ready","id":id}));
        desk
    }

    fn recv(&mut self) -> Value {
        let Message::Text(text) = self.1.try_recv().unwrap().message else {
            panic!("expected control packet")
        };
        serde_json::from_str(&text).unwrap()
    }

    fn send(&self, hub: &mut Hub, value: Value) {
        assert!(hub.command(&self.0, serde_json::from_value(value).unwrap()));
    }
}

fn invite(same: bool, watch: bool) -> (Hub, Desk, Desk, Value) {
    let mut h = Hub::default();
    let mut a = Desk::join(&mut h, "1000000001", 1);
    let mut b = Desk::join(&mut h, "1000000002", if same { 1 } else { 2 });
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
        a.1.try_recv().unwrap().message,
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
    assert_eq!(a.1.len(), 2);
    a.send(&mut h, json!({"type":"end","sid":sid}));
    for _ in 0..2 {
        assert!(!h.deliverable(&a.0, &a.1.try_recv().unwrap()));
    }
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
        .join(Identity {
            id: b.0.id.clone(),
            owner: 1,
            session: 2,
            name: "Laptop".into()
        })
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
    h.pairs.get_mut(sid.as_str().unwrap()).unwrap().offered -= OFFER;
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
