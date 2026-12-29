use super::*;

fn mobile_identity() -> Identity {
    Identity {
        id: "1000000001".into(),
        name: "Phone".into(),
        owner: 1,
        session: 1,
        role: Role::Android,
    }
}

const ALL: Extensions = Extensions {
    avc: true,
    avc_recovery: true,
    tailnet: true,
    feedback: true,
    mobile: MobileCaps::NONE,
};

fn phone(h: &mut Hub) -> Desk {
    assert!(h
        .join(mobile_identity(), false, false, VideoMode::Full, ALL)
        .is_none());
    let (link, out) = h
        .join(mobile_identity(), true, true, VideoMode::Atlas, ALL)
        .unwrap();
    let mut mobile = Desk(link, out);
    assert_eq!(
        mobile.recv(),
        json!({"type":"ready","id":mobile.0.id,"viewer":true})
    );
    mobile
}

#[test]
fn only_owned_v2_windows_targets_can_receive_mobile_watch_requests() {
    for (owner, v2, role, watch) in [
        (2, true, Role::Windows, true),
        (1, false, Role::Windows, true),
        (1, true, Role::OtherDesktop, true),
        (1, true, Role::Windows, false),
    ] {
        let mut h = Hub::default();
        let mut a = phone(&mut h);
        let b = Desk::connect(&mut h, "1000000002", owner, v2);
        h.peers.get_mut(&b.0.id).unwrap().role = role;
        a.send(&mut h, json!({"type":"call","id":b.0.id,"watch":watch}));
        assert_eq!(a.recv(), json!({"type":"ended","reason":"unavailable"}));
        assert!(b.1.is_empty() && h.pairs.is_empty());
    }
}

#[test]
fn mobile_viewers_neither_receive_calls_nor_participate_in_other_tasks() {
    let mut h = Hub::default();
    let a = phone(&mut h);
    let mut b = Desk::connect(&mut h, "1000000002", 1, true);
    b.send(&mut h, json!({"type":"call","id":a.0.id,"watch":true}));
    assert_eq!(b.recv()["reason"], "unavailable");
    for (source, target) in [(&a, &b), (&b, &a)] {
        for task in [
            json!({"type":"file_offer","id":target.0.id,"name":"doc.txt","size":1,"sha256":"a".repeat(64)}),
            json!({"type":"power_request","id":target.0.id,"action":"restart"}),
            json!({"type":"catalog_request","peer":target.0.id,"rid":"a".repeat(32)}),
        ] {
            h.peers.get_mut(&source.0.id).unwrap().last_call = None;
            source.send(&mut h, task);
            assert!(h.tasks.is_empty() && h.catalogs.is_empty() && a.1.is_empty());
        }
    }
}

#[test]
fn mobile_watch_waits_for_acceptance_relays_only_full_jpeg_and_discards_late_media() {
    let mut h = Hub::default();
    let mut a = phone(&mut h);
    let mut b = Desk::extended(&mut h, "1000000002", 1, true, true, VideoMode::Atlas, ALL);
    a.send(&mut h, json!({"type":"ping"}));
    assert_eq!(a.recv()["type"], "pong");
    a.send(&mut h, json!({"type":"call","id":b.0.id,"watch":true}));
    let sid = a.recv()["sid"].clone();
    assert_eq!(
        b.recv(),
        json!({"type":"offer","sid":sid,"id":a.0.id,"name":"Phone","same":true,"watch":true})
    );
    a.send(&mut h, json!({"type":"accept","sid":sid}));
    assert!(h.frame(&b.0, frame(&sid)));
    assert!(a.1.is_empty() && b.1.is_empty());
    b.send(&mut h, json!({"type":"accept","sid":sid}));
    let started = json!({"type":"started","sid":sid,"v":2,"same":true});
    assert_eq!(a.recv(), started);
    assert_eq!(b.recv(), started);
    assert_eq!(b.recv(), json!({"type":"relay","sid":sid}));
    let profile =
        json!({"type":"profile","sid":sid,"height":720,"fps":15,"quality":65,"auto":true});
    a.send(&mut h, profile.clone());
    assert_eq!(b.recv(), profile);
    for (field, value) in [("fps", 60), ("height", 1080), ("mbps", 4)] {
        let mut unsupported = profile.clone();
        unsupported[field] = json!(value);
        a.send(&mut h, unsupported);
    }
    a.send(&mut h, input(&sid));
    a.send(&mut h, json!({"type":"app","sid":sid,"app":"a".repeat(32)}));
    a.send(&mut h, candidate(&sid));
    b.send(&mut h, candidate(&sid));
    assert!(a.1.is_empty() && b.1.is_empty());
    let pair = h.active(sid.as_str().unwrap()).unwrap();
    assert!(!pair.accepts(&Video::Avc { key: true }));
    assert!(!pair.accepts(&Video::Patch {
        mode: VideoMode::Regions,
        base: std::num::NonZeroU32::new(1).unwrap()
    }));
    assert!(h.frame(&b.0, frame(&sid)));
    assert_eq!(
        h.take(&a.0, a.1.try_recv().unwrap()).unwrap(),
        Message::Binary(frame(&sid))
    );
    assert!(h.frame(&b.0, frame(&sid)));
    a.send(&mut h, json!({"type":"end","sid":sid}));
    assert!(h.take(&a.0, a.1.try_recv().unwrap()).is_none());
    assert_eq!(a.recv()["reason"], "closed");
    assert_eq!(b.recv()["reason"], "closed");
}
