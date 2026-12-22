use super::*;

fn session(viewer: bool, host: bool, watch: bool) -> (Hub, Desk, Desk, Value) {
    let mode = |enabled| {
        if enabled {
            VideoMode::Regions
        } else {
            VideoMode::Full
        }
    };
    let mut h = Hub::default();
    let mut a = Desk::with_video(&mut h, "1000000001", 1, true, false, mode(viewer));
    let mut b = Desk::with_video(&mut h, "1000000002", 2, true, false, mode(host));
    a.send(&mut h, json!({"type":"call","id":b.0.id,"watch":watch}));
    let sid = a.recv()["sid"].clone();
    assert_eq!(b.recv()["sid"], sid);
    (h, a, b, sid)
}

fn ack(sid: &Value, base: u32) -> Value {
    json!({"type":"frame_ack","sid":sid,"base":base})
}

fn region(sid: &Value, base: u32, coords: [u16; 4]) -> Vec<u8> {
    let mut bytes = sid.as_str().unwrap().as_bytes().to_vec();
    bytes.extend_from_slice(b"LPR1");
    bytes.extend_from_slice(&base.to_be_bytes());
    for n in coords {
        bytes.extend_from_slice(&n.to_be_bytes());
    }
    bytes.extend_from_slice(&[0xff, 0xd8, 0xff, 0xd9]);
    bytes
}

#[test]
fn unique_extension_and_v2_headers_required() {
    use super::super::super::supports_extension;
    use axum::http::HeaderMap;
    let mut headers = HeaderMap::new();
    let name = "x-lumapier-regions";
    headers.insert(name, "1".parse().unwrap());
    assert!(!supports_extension(&headers, name));
    headers.insert("x-lumapier-desktop", "2".parse().unwrap());
    assert!(supports_extension(&headers, name));
    headers.append(name, "1".parse().unwrap());
    assert!(!supports_extension(&headers, name));
    headers.insert(name, "2".parse().unwrap());
    assert!(!supports_extension(&headers, name));
}

#[test]
fn old_viewer_or_host_retains_full_frame_protocol() {
    for (viewer, host) in [(false, true), (true, false), (false, false)] {
        let (mut h, mut a, mut b, sid) = session(viewer, host, false);
        start_stream(&mut h, &mut a, &mut b, &sid, false);
        a.send(&mut h, ack(&sid, 5));
        assert!(h.frame(&b.0, region(&sid, 5, [0, 0, 1, 1])));
        assert!(a.1.is_empty() && b.1.is_empty());
        assert!(h.frame(&b.0, frame(&sid)));
        assert_eq!(
            h.take(&a.0, a.1.try_recv().unwrap()),
            Some(Message::Binary(frame(&sid)))
        );
    }
}

#[test]
fn only_authorized_viewer_acknowledges_and_only_matching_host_region_is_delivered() {
    let (mut h, mut a, mut b, sid) = session(true, true, true);
    let c = Desk::join(&mut h, "1000000003", 1);
    let patch = region(&sid, 9, [3800, 2100, 40, 60]);
    a.send(&mut h, ack(&sid, 9));
    assert!(h.frame(&b.0, patch.clone()));
    assert!(a.1.is_empty() && b.1.is_empty());
    b.send(&mut h, json!({"type":"accept","sid":sid}));
    let expected = json!({"type":"started","v":2,"sid":sid,"same":false,"regions":true});
    assert_eq!(a.recv(), expected);
    assert_eq!(b.recv(), expected);
    a.send(&mut h, input(&sid));
    c.send(&mut h, ack(&sid, 9));
    b.send(&mut h, ack(&sid, 9));
    assert!(h.frame(&b.0, patch.clone()));
    assert!(a.1.is_empty() && b.1.is_empty());
    a.send(&mut h, ack(&sid, 9));
    assert_eq!(b.recv(), ack(&sid, 9));
    for wrong in [&c, &a] {
        assert!(h.frame(&wrong.0, patch.clone()));
    }
    assert!(a.1.is_empty() && b.1.is_empty());
    assert!(h.frame(&b.0, region(&sid, 9, [0, 0, 1, 1])));
    assert!(h.frame(&b.0, patch.clone()));
    assert!(h.frame(&b.0, region(&sid, 8, [0, 0, 1, 1])));
    assert_eq!(a.1.len(), 1);
    assert_eq!(
        h.take(&a.0, a.1.try_recv().unwrap()),
        Some(Message::Binary(patch.clone()))
    );
    assert!(h.frame(&b.0, patch.clone()));
    for n in 10..=18 {
        a.send(&mut h, ack(&sid, n));
        assert_eq!(b.recv(), ack(&sid, n));
    }
    assert!(h.take(&a.0, a.1.try_recv().unwrap()).is_none());
    a.send(&mut h, ack(&sid, 19));
    assert!(b.1.is_empty());
    assert!(h.frame(&b.0, frame(&sid)));
    assert!(h.frame(&b.0, patch));
    assert_eq!(
        h.take(&a.0, a.1.try_recv().unwrap()),
        Some(Message::Binary(frame(&sid)))
    );
    assert!(h.frame(&b.0, region(&sid, 18, [0, 0, 1, 1])));
    b.send(&mut h, json!({"type":"end","sid":sid}));
    assert!(h.take(&a.0, a.1.try_recv().unwrap()).is_none());
}

#[test]
fn invalid_envelopes_are_rejected_before_queueing() {
    let (mut h, mut a, b, sid) = session(true, true, false);
    b.send(&mut h, json!({"type":"accept","sid":sid}));
    a.recv();
    for cmd in [
        ack(&sid, 0),
        json!({"type":"frame_ack","sid":sid,"base":4294967296u64}),
        json!({"type":"frame_ack","sid":sid,"base":1,"extra":2}),
    ] {
        assert!(serde_json::from_value::<Command>(cmd).is_err());
    }
    a.send(&mut h, ack(&sid, 1));
    for coords in [
        [0, 0, 0, 1],
        [0, 0, 1, 0],
        [3840, 0, 1, 1],
        [0, 2160, 1, 1],
        [1, 0, u16::MAX, 1],
        [0, u16::MAX, 1, 1],
    ] {
        assert!(!h.frame(&b.0, region(&sid, 1, coords)));
    }
    assert!(!h.frame(&b.0, region(&sid, 0, [0, 0, 1, 1])));
    let mut patch = region(&sid, 1, [0, 0, 1, 1]);
    for len in 36..patch.len() {
        assert!(!h.frame(&b.0, patch[..len].to_vec()));
    }
    for invalid in [36, 39, 52, 55] {
        patch[invalid] ^= 1;
        assert!(!h.frame(&b.0, patch.clone()));
        patch[invalid] ^= 1;
    }
    patch.resize(MAX_FRAME + 1, 0xff);
    patch[MAX_FRAME] = 0xd9;
    assert!(!h.frame(&b.0, patch.clone()));
    assert!(a.1.is_empty());
    patch.remove(54);
    assert!(h.frame(&b.0, patch));
    assert_eq!(a.1.len(), 1);
}
