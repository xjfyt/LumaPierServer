use super::*;

fn avc(sid: &Value, seq: u32, key: bool) -> Vec<u8> {
    let mut bytes = sid.as_str().unwrap().as_bytes().to_vec();
    bytes.extend(b"LPH1");
    bytes.extend(seq.to_be_bytes());
    bytes.push(key.into());
    for n in [1920u16, 1080, 1920, 1080] {
        bytes.extend(n.to_be_bytes());
    }
    bytes.extend([0, 0, 0, 1, if key { 0x65 } else { 0x41 }]);
    bytes
}

fn setup(viewer: bool, host: bool, same: bool) -> (Hub, Desk, Desk, Value) {
    negotiation((viewer, false), (host, false), same)
}

fn negotiation(viewer: (bool, bool), host: (bool, bool), same: bool) -> (Hub, Desk, Desk, Value) {
    let mut h = Hub::default();
    let mut join = |id, owner, (avc, avc_recovery)| {
        Desk::extended(
            &mut h,
            id,
            owner,
            true,
            false,
            VideoMode::Full,
            Extensions {
                avc,
                avc_recovery,
                ..Default::default()
            },
        )
    };
    let mut a = join("1000000001", 1, viewer);
    let mut b = join("1000000002", if same { 1 } else { 2 }, host);
    a.send(&mut h, json!({"type":"call","id":b.0.id,"watch":true}));
    let sid = a.recv()["sid"].clone();
    assert_eq!(b.recv()["sid"], sid);
    a.send(&mut h, json!({"type":"avc_stop","sid":sid}));
    assert!(h.frame(&b.0, avc(&sid, 1, true)));
    assert!(a.1.is_empty() && b.1.is_empty());
    b.send(&mut h, json!({"type":"accept","sid":sid}));
    let mut started = json!({"type":"started","sid":sid,"v":2,"same":same});
    if viewer.0 && host.0 {
        if viewer.1 && host.1 {
            started["avc_recovery"] = json!(true);
        }
        started["avc"] = json!(true);
    }
    assert_eq!(a.recv(), started);
    assert_eq!(b.recv(), started);
    (h, a, b, sid)
}

fn next(h: &mut Hub, a: &mut Desk) -> Option<Message> {
    let packet = a.1.try_recv().unwrap();
    h.take(&a.0, packet)
}

#[test]
fn avc_requires_exactly_one_header_and_both_peers_on_v2() {
    use super::super::super::transport_extensions;
    let mut headers = axum::http::HeaderMap::new();
    let avc_header = "x-lumapier-avc";
    headers.insert(avc_header, "1".parse().unwrap());
    assert!(!transport_extensions(&headers).avc);
    headers.insert("x-lumapier-desktop", "2".parse().unwrap());
    assert!(transport_extensions(&headers).avc);
    let recovery = "x-lumapier-avc-recovery";
    headers.insert(recovery, "1".parse().unwrap());
    assert!(transport_extensions(&headers).avc_recovery);
    headers.append(recovery, "1".parse().unwrap());
    assert!(!transport_extensions(&headers).avc_recovery);
    headers.insert(recovery, "1".parse().unwrap());
    headers.append(avc_header, "1".parse().unwrap());
    assert!(!transport_extensions(&headers).avc_recovery);
    assert!(!transport_extensions(&headers).avc);
    headers.insert(avc_header, "2".parse().unwrap());
    assert!(!transport_extensions(&headers).avc);
    for (viewer, host) in [(false, false), (true, false), (false, true)] {
        let (mut h, a, b, sid) = setup(viewer, host, true);
        a.send(&mut h, json!({"type":"avc_stop","sid":sid}));
        assert!(h.frame(&b.0, avc(&sid, 1, true)));
        assert!(a.1.is_empty() && b.1.is_empty());
    }
}

#[test]
fn refresh_needs_both_extensions_and_an_active_viewer() {
    let both = (true, true);
    for old in [(false, true), (true, false)] {
        for (viewer, host) in [(both, old), (old, both)] {
            let (mut h, a, b, sid) = negotiation(viewer, host, true);
            a.send(&mut h, json!({"type":"avc_refresh","sid":sid}));
            assert!(a.1.is_empty() && b.1.is_empty());
        }
    }
    for same in [true, false] {
        let (mut h, mut a, mut b, sid) = negotiation(both, both, same);
        let refresh = json!({"type":"avc_refresh","sid":sid});
        b.send(&mut h, refresh.clone());
        a.send(&mut h, json!({"type":"avc_refresh","sid":"stale"}));
        assert!(a.1.is_empty() && b.1.is_empty());
        // Overflow the four slots, then drain a frame. A gap after the
        // retained prefix must be repairable with an independent picture.
        for n in 1..=5 {
            assert!(h.frame(&b.0, avc(&sid, n, n == 1)));
        }
        assert_eq!(
            next(&mut h, &mut a),
            Some(Message::Binary(avc(&sid, 1, true)))
        );
        assert!(h.frame(&b.0, avc(&sid, 6, false)));
        for n in [2, 3, 4, 6] {
            assert_eq!(
                next(&mut h, &mut a),
                Some(Message::Binary(avc(&sid, n, false)))
            );
        }
        for _ in 0..2 {
            a.send(&mut h, refresh.clone());
        }
        assert_eq!(b.recv(), refresh);
        assert!(b.1.is_empty());
        assert!(h.frame(&b.0, avc(&sid, 7, false)));
        assert!(h.frame(&b.0, avc(&sid, 8, true)));
        assert_eq!(
            next(&mut h, &mut a),
            Some(Message::Binary(avc(&sid, 8, true)))
        );
        let stream = h
            .pairs
            .get_mut(sid.as_str().unwrap())
            .unwrap()
            .stream
            .as_mut()
            .unwrap();
        stream.avc_recovery.as_mut().unwrap().start = Some(Instant::now() - Duration::from_secs(1));
        a.send(&mut h, refresh.clone());
        assert_eq!(b.recv(), refresh);
        a.send(&mut h, json!({"type":"avc_stop", "sid":sid}));
        assert_eq!(b.recv()["type"], "avc_stop");
        a.send(&mut h, refresh);
        assert!(b.1.is_empty());
    }
}

#[test]
fn only_viewer_can_stop_avc_and_stop_does_not_interrupt_jpeg() {
    for same in [true, false] {
        let (mut h, mut a, mut b, sid) = setup(true, true, same);
        let outsider = Desk::join(&mut h, "1000000003", 1);
        let stop = json!({"type":"avc_stop","sid":sid});
        for x in [&b, &outsider] {
            x.send(&mut h, stop.clone());
        }
        for x in [&a, &outsider] {
            assert!(h.frame(&x.0, avc(&sid, 1, true)));
        }
        assert!(a.1.is_empty() && b.1.is_empty());
        assert!(h.frame(&b.0, avc(&sid, 1, true)));
        assert_eq!(
            next(&mut h, &mut a),
            Some(Message::Binary(avc(&sid, 1, true)))
        );
        assert!(h.frame(&b.0, avc(&sid, 2, false)));
        a.send(&mut h, stop.clone());
        a.send(&mut h, stop.clone());
        assert_eq!(b.recv(), stop);
        assert!(b.1.is_empty());
        assert_eq!(next(&mut h, &mut a), None);
        assert!(h.frame(&b.0, avc(&sid, 3, true)));
        assert!(a.1.is_empty());
        assert!(h.frame(&b.0, frame(&sid)));
        assert_eq!(next(&mut h, &mut a), Some(Message::Binary(frame(&sid))));
    }
}

#[test]
fn ordered_avc_bursts_are_bounded_and_repair_replaces_backlog() {
    let (mut h, mut a, b, sid) = setup(true, true, true);
    for n in 1..=10 {
        assert!(h.frame(&b.0, avc(&sid, n, n == 1)));
    }
    assert_eq!(a.1.len(), 4);
    for n in 1..=4 {
        assert_eq!(
            next(&mut h, &mut a),
            Some(Message::Binary(avc(&sid, n, n == 1)))
        );
    }
    let mut key = avc(&sid, 11, true);
    key.resize(MAX_FRAME, 0);
    assert!(h.frame(&b.0, key));
    assert!(h.frame(&b.0, avc(&sid, 12, false)));
    assert_eq!(a.1.len(), 1);
    for n in 13..=16 {
        assert!(h.frame(&b.0, avc(&sid, n, n == 13)));
    }
    assert_eq!(a.1.len(), 4);
    assert!(h.frame(&b.0, frame(&sid)));
    assert_eq!(next(&mut h, &mut a), Some(Message::Binary(frame(&sid))));
    for _ in 0..3 {
        assert_eq!(next(&mut h, &mut a), None);
    }
    assert!(a.1.is_empty());
}

#[test]
fn avc_envelope_bounds_sequence_dimensions_and_annex_b() {
    let sid = json!("00000000-0000-0000-0000-000000000001");
    let valid = avc(&sid, 1, true);
    let ok = |p: &[u8]| matches!(Video::parse(&p[36..]), Some(Video::Avc { .. }));
    for end in 36..valid.len() {
        assert!(!ok(&valid[..end]));
    }
    assert!(!ok(&avc(&sid, 0, true)));
    for (offset, n) in [
        (45, 63u16),
        (45, 4098),
        (47, 1079),
        (47, 4098),
        (49, 0),
        (51, 0),
    ] {
        let mut bad = valid.clone();
        bad[offset..offset + 2].copy_from_slice(&n.to_be_bytes());
        assert!(!ok(&bad));
    }
    let mut oversize = valid.clone();
    oversize[45..49].copy_from_slice(&[16, 0, 16, 0]);
    assert!(!ok(&oversize));
    for i in [44, 53, 54, 55, 56] {
        let mut bad = valid.clone();
        bad[i] = 2;
        assert!(!ok(&bad));
    }
    let mut short = valid;
    short.remove(53);
    assert!(ok(&short));
}

fn fill(h: &mut Hub, b: &Desk, sid: &Value) -> oneshot::Receiver<()> {
    let mut room = None;
    for n in 1..=4 {
        assert!(h.enqueue(&b.0, avc(sid, n, n == 1), &mut room));
        assert_eq!(room.is_some(), n == 4);
    }
    room.unwrap()
}

#[tokio::test]
async fn one_wait_per_full_fifo_even_if_the_viewer_does_not_read() {
    let (mut h, mut viewer, host, sid) = setup(true, true, true);
    let room = fill(&mut h, &host, &sid);
    assert!(tokio::time::timeout(Duration::from_millis(2), room)
        .await
        .is_err());
    // A blocked sink must not make us wait for every dropped picture.
    let mut wait = None;
    for n in 5..=12 {
        assert!(h.enqueue(&host.0, avc(&sid, n, false), &mut wait));
        assert!(wait.is_none());
    }
    assert_eq!(viewer.1.len(), 4);
    assert_eq!(
        next(&mut h, &mut viewer),
        Some(Message::Binary(avc(&sid, 1, true)))
    );
    assert!(h.enqueue(&host.0, avc(&sid, 13, false), &mut wait));
    let mut wait = wait.unwrap();
    assert_eq!(
        next(&mut h, &mut viewer),
        Some(Message::Binary(avc(&sid, 2, false)))
    );
    assert!(wait.try_recv().is_ok());
    for n in [3, 4, 13] {
        assert_eq!(
            next(&mut h, &mut viewer),
            Some(Message::Binary(avc(&sid, n, false)))
        );
    }
    assert!(viewer.1.is_empty());
}

#[test]
fn a_wait_cannot_outlive_its_grant_or_override_stop_or_recheck() {
    use oneshot::error::TryRecvError;
    let (mut h, mut viewer, host, sid) = setup(true, true, false);
    let mut room = fill(&mut h, &host, &sid);
    let stop = json!({"type":"avc_stop","sid":sid});
    host.send(&mut h, stop.clone());
    assert_eq!(room.try_recv(), Err(TryRecvError::Empty));
    viewer.send(&mut h, stop);
    assert_eq!(room.try_recv(), Err(TryRecvError::Closed));
    for _ in 0..4 {
        assert!(next(&mut h, &mut viewer).is_none());
    }
    assert!(h.frame(&host.0, frame(&sid)));
    assert_eq!(
        next(&mut h, &mut viewer),
        Some(Message::Binary(frame(&sid)))
    );

    for expire in [false, true] {
        let (mut h, mut viewer, host, sid) = setup(true, true, true);
        let mut room = fill(&mut h, &host, &sid);
        if expire {
            h.peers.get_mut(&host.0.id).unwrap().checked = Instant::now() - AUTH_TTL;
            assert!(!h.tick(&host.0, false));
            assert!(next(&mut h, &mut viewer).is_none());
            h.leave(&host.0);
        } else {
            viewer.send(&mut h, json!({"type":"end","sid":sid}));
        }
        assert_eq!(room.try_recv(), Err(TryRecvError::Closed));
        assert!(next(&mut h, &mut viewer).is_none());
        assert!(!h.pairs.contains_key(sid.as_str().unwrap()));
    }
}
