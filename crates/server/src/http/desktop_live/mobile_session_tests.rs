use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};

const DESK: &str = "1000000001";
const PHONE: &str = "1000000002";
const CONTROL: MobileCaps = MobileCaps {
    control: true,
    display: true,
    ..MobileCaps::NONE
};
const HOST: MobileCaps = MobileCaps {
    android_host: true,
    ..MobileCaps::NONE
};

fn join(h: &mut Hub, id: &str, owner: i32, role: Role, mobile: MobileCaps) -> Desk {
    let (link, rx) = h
        .join(
            Identity {
                id: id.into(),
                name: "Example".into(),
                owner,
                role,
                session: 1,
            },
            true,
            true,
            VideoMode::Atlas,
            Extensions {
                mobile,
                avc: true,
                avc_recovery: true,
                tailnet: true,
                feedback: true,
            },
        )
        .unwrap();
    let mut device = Desk(link, rx);
    let ready = device.recv();
    assert_eq!(ready["id"], id);
    assert_eq!(ready["android_host"] == true, mobile.android_host);
    assert_eq!(ready["android_authorizing"] == true, mobile.android_host);
    assert_eq!(
        ready["viewer"] == true,
        role.mobile() && !mobile.android_host
    );
    assert_eq!(ready["tools"] == true, !role.mobile());
    assert_eq!(ready["catalog"] == true, !role.mobile());
    if role != Role::OtherDesktop {
        assert_eq!(ready["mobile_control"] == true, mobile.control);
        assert_eq!(ready["display"] == true, mobile.display);
        assert_eq!(ready["mobile_lan"] == true, mobile.lan);
    }
    device
}

fn request(h: &mut Hub, src: &mut Desk, dest: &mut Desk, watch: bool, display: bool) -> Value {
    src.send(
        h,
        json!({"type":"call","id":dest.0.id,"watch":watch,"display":display}),
    );
    let wait = src.recv();
    assert_eq!(wait["type"], "waiting");
    let offer = dest.recv();
    assert_eq!(offer["sid"], wait["sid"]);
    assert_eq!(offer["watch"], watch);
    assert_eq!(offer["mobile"], true);
    assert_eq!(offer["display"] == true, display);
    assert_eq!(offer["same"], true);
    offer
}

fn session(reverse: bool, watch: bool, display: bool, lan: bool) -> (Hub, Desk, Desk, Value) {
    let mut h = Hub::default();
    let desktop = join(
        &mut h,
        DESK,
        1,
        Role::Windows,
        MobileCaps { lan, ..CONTROL },
    );
    let mobile = join(
        &mut h,
        PHONE,
        1,
        if reverse { Role::Android } else { Role::Ios },
        MobileCaps {
            lan,
            ..if reverse { HOST } else { CONTROL }
        },
    );
    let (mut a, mut b) = if reverse {
        (desktop, mobile)
    } else {
        (mobile, desktop)
    };
    let offer = request(&mut h, &mut a, &mut b, watch, display);
    assert_eq!(offer["mobile_lan"] == true, lan);
    let sid = offer["sid"].clone();
    a.send(&mut h, json!({"type":"accept","sid":sid}));
    a.send(&mut h, input(&sid));
    assert!(h.frame(&b.0, frame(&sid)));
    assert!(a.1.is_empty() && b.1.is_empty());
    b.send(&mut h, json!({"type":"accept","sid":sid}));
    let mut expected = json!({"type":"started","sid":sid,"same":true,"v":2,"mobile":true});
    if !watch {
        expected["control"] = json!(true);
    }
    if display {
        expected["display"] = json!(true);
    }
    if lan {
        expected["mobile_lan"] = json!(true);
    }
    assert_eq!(a.recv(), expected);
    assert_eq!(b.recv(), expected);
    if !lan {
        let pc = if reverse { &mut a } else { &mut b };
        assert_eq!(pc.recv(), json!({"type":"relay","sid":sid}));
    }
    (h, a, b, sid)
}

#[test]
fn host_requires_one_v2_android_socket_with_no_viewer_extensions() {
    use super::super::super::transport_extensions;
    use axum::http::HeaderMap;
    let mut headers = HeaderMap::new();
    headers.insert("x-lumapier-android-host", "1".parse().unwrap());
    assert!(!transport_extensions(&headers).mobile.android_host);
    headers.insert("x-lumapier-desktop", "2".parse().unwrap());
    headers.insert("x-lumapier-mobile-lan", "1".parse().unwrap());
    let caps = transport_extensions(&headers).mobile;
    assert!(caps.android_host && caps.lan);
    assert!(caps.valid_for(Role::Android, true));
    for role in [Role::Windows, Role::OtherDesktop, Role::Ios] {
        assert!(!caps.valid_for(role, true));
    }
    headers.insert("x-lumapier-mobile-control", "1".parse().unwrap());
    headers.insert("x-lumapier-display", "1".parse().unwrap());
    let mixed = transport_extensions(&headers).mobile;
    assert!(mixed.control && mixed.display && !mixed.valid_for(Role::Android, true));
    headers.append("x-lumapier-android-host", "1".parse().unwrap());
    assert!(!transport_extensions(&headers).mobile.android_host);
    let mut h = Hub::default();
    let phone = join(&mut h, PHONE, 1, Role::Android, CONTROL);
    assert!(h
        .join(
            Identity {
                id: phone.0.id.clone(),
                name: "Phone".into(),
                owner: 1,
                role: Role::Android,
                session: 2
            },
            true,
            false,
            VideoMode::Full,
            Extensions {
                mobile: HOST,
                ..Default::default()
            }
        )
        .is_none());
}

#[test]
fn unnegotiated_control_display_and_reverse_are_never_downgraded() {
    let plain = MobileCaps::NONE;
    for (viewer, host, a_caps, b_caps, owner, watch, display) in [
        (
            Role::Android,
            Role::Windows,
            plain,
            CONTROL,
            1,
            false,
            false,
        ),
        (Role::Ios, Role::Windows, CONTROL, plain, 1, false, false),
        (
            Role::Android,
            Role::Windows,
            CONTROL,
            CONTROL,
            2,
            false,
            false,
        ),
        (
            Role::Android,
            Role::Windows,
            CONTROL,
            CONTROL,
            1,
            false,
            true,
        ),
        (Role::Android, Role::Windows, plain, CONTROL, 1, true, true),
        (Role::Ios, Role::Windows, CONTROL, plain, 1, true, true),
        (
            Role::Windows,
            Role::Windows,
            CONTROL,
            CONTROL,
            1,
            true,
            true,
        ),
        (
            Role::Windows,
            Role::Android,
            CONTROL,
            CONTROL,
            1,
            true,
            false,
        ),
        (Role::Windows, Role::Android, plain, HOST, 1, false, false),
        (Role::Windows, Role::Android, CONTROL, HOST, 2, false, false),
        (
            Role::OtherDesktop,
            Role::Android,
            CONTROL,
            HOST,
            1,
            true,
            false,
        ),
        (Role::Ios, Role::Android, CONTROL, HOST, 1, true, false),
        (Role::Windows, Role::Android, CONTROL, HOST, 1, true, true),
    ] {
        let mut h = Hub::default();
        let mut a = join(&mut h, DESK, 1, viewer, a_caps);
        let b = join(&mut h, PHONE, owner, host, b_caps);
        a.send(
            &mut h,
            json!({"type":"call","id":PHONE,"watch":watch,"display":display}),
        );
        assert_eq!(a.recv()["reason"], "unavailable");
        assert!(h.pairs.is_empty() && b.1.is_empty());
    }
}

#[test]
fn android_waiter_cannot_originate_tasks_and_must_accept_every_invitation() {
    let mut h = Hub::default();
    let mut pc = join(&mut h, DESK, 1, Role::Windows, CONTROL);
    let mut phone = join(&mut h, PHONE, 1, Role::Android, HOST);
    phone.send(&mut h, json!({"type":"call","id":DESK,"watch":false}));
    for (src, dest) in [(&pc, &phone), (&phone, &pc)] {
        src.send(
            &mut h,
            json!({"type":"power_request","id":dest.0.id,"action":"restart"}),
        );
        src.send(
            &mut h,
            json!({"type":"catalog_request","peer":dest.0.id,"rid":"c".repeat(32)}),
        );
    }
    assert!(h.pairs.is_empty() && h.tasks.is_empty() && h.catalogs.is_empty());
    assert!(phone.1.is_empty());
    assert_eq!(pc.recv()["reason"], "unavailable");
    assert_eq!(pc.recv()["type"], "catalog_error");
    for _ in 0..2 {
        h.peers.get_mut(DESK).unwrap().last_call = None;
        let sid = request(&mut h, &mut pc, &mut phone, false, false)["sid"].clone();
        assert!(h.active(sid.as_str().unwrap()).is_none());
        phone.send(&mut h, json!({"type":"end","sid":sid}));
        assert_eq!(pc.recv()["reason"], "declined");
        assert_eq!(phone.recv()["reason"], "declined");
    }
}

#[test]
fn android_system_confirmation_has_one_separate_window_but_no_grant() {
    let mut h = Hub::default();
    let mut pc = join(&mut h, DESK, 1, Role::Windows, CONTROL);
    let mut phone = join(&mut h, PHONE, 1, Role::Android, HOST);
    let sid = request(&mut h, &mut pc, &mut phone, false, false)["sid"].clone();
    let id = sid.as_str().unwrap();
    let authorizing = json!({"type":"authorizing","sid":sid});
    pc.send(&mut h, authorizing.clone());
    phone.send(&mut h, json!({"type":"authorizing","sid":"old"}));
    assert!(pc.1.is_empty() && phone.1.is_empty());
    h.pairs.get_mut(id).unwrap().consent =
        Consent::Offered(Instant::now() - Duration::from_secs(30));
    phone.send(&mut h, authorizing.clone());
    let ack = h.take(&phone.0, phone.1.try_recv().unwrap());
    assert_eq!(ack, Some(Message::Text(authorizing.to_string())));
    pc.send(&mut h, input(&sid));
    assert!(h.frame(&phone.0, frame(&sid)));
    assert!(pc.1.is_empty() && phone.1.is_empty());
    h.pairs.get_mut(id).unwrap().consent =
        Consent::Authorizing(Instant::now() - Duration::from_secs(40));
    phone.send(&mut h, authorizing.clone());
    assert!(phone.1.is_empty());
    phone.send(&mut h, json!({"type":"accept","sid":sid}));
    assert_eq!(pc.recv()["type"], "started");
    assert_eq!(phone.recv()["type"], "started");
    phone.send(&mut h, authorizing);
    assert!(phone.1.is_empty());
}

#[test]
fn expired_or_cancelled_authorization_cannot_be_extended_or_accepted() {
    for reason in ["offer", "expiry", "cancel", "closed"] {
        let mut h = Hub::default();
        let mut pc = join(&mut h, DESK, 1, Role::Windows, CONTROL);
        let mut phone = join(&mut h, PHONE, 1, Role::Android, HOST);
        let sid = request(&mut h, &mut pc, &mut phone, true, false)["sid"].clone();
        let id = sid.as_str().unwrap();
        let authorizing = json!({"type":"authorizing","sid":sid});
        if reason == "offer" {
            h.pairs.get_mut(id).unwrap().consent = Consent::Offered(Instant::now() - OFFER);
        }
        phone.send(&mut h, authorizing.clone());
        if reason != "offer" {
            match reason {
                "expiry" => {
                    h.pairs.get_mut(id).unwrap().consent =
                        Consent::Authorizing(Instant::now() - Duration::from_secs(45));
                    assert!(h.tick(&pc.0, true));
                }
                "cancel" => pc.send(&mut h, json!({"type":"end","sid":sid})),
                _ => h.leave(&pc.0),
            }
            assert!(h.take(&phone.0, phone.1.try_recv().unwrap()).is_none());
        }
        phone.send(&mut h, authorizing);
        phone.send(&mut h, json!({"type":"accept","sid":sid}));
        let expected = if matches!(reason, "offer" | "expiry") {
            "timeout"
        } else {
            "closed"
        };
        assert_eq!(phone.recv()["reason"], expected);
        assert!(phone.1.is_empty() && h.pairs.is_empty());
    }
}

#[test]
fn both_directions_keep_jpeg_and_require_control_for_input() {
    for (reverse, watch, display) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (true, true, false),
        (false, true, true),
    ] {
        let (mut h, mut a, mut b, sid) = session(reverse, watch, display, false);
        assert!(h.frame(&b.0, frame(&sid)));
        assert_eq!(
            h.take(&a.0, a.1.try_recv().unwrap()),
            Some(Message::Binary(frame(&sid)))
        );
        a.send(&mut h, json!({"type":"input","sid":sid,"event":{"kind":"button","button":9,"x":0,"y":0,"down":true}}));
        a.send(&mut h, json!({"type":"app","sid":sid,"app":"a".repeat(32)}));
        a.send(&mut h, candidate(&sid));
        b.send(&mut h, input(&sid));
        assert!(a.1.is_empty() && b.1.is_empty());
        a.send(&mut h, input(&sid));
        if !watch {
            assert_eq!(b.recv(), input(&sid));
        }
        assert!(b.1.is_empty());
        h.leave(&a.0);
        assert_eq!(b.recv()["reason"], "closed");
    }
}

#[test]
fn committed_text_is_bounded_and_only_from_mobile_in_a_control_session() {
    for (reverse, watch, display) in [
        (false, true, true),
        (true, false, false),
        (false, false, false),
    ] {
        let (mut h, a, mut b, sid) = session(reverse, watch, display, false);
        let text = |s: &str| json!({"type":"text","text":s,"sid":sid});
        for invalid in [
            "",
            "a\nb",
            "b\u{202e}c",
            "\u{061c}",
            "\u{200e}",
            "\u{200f}",
            &"中".repeat(86),
        ] {
            a.send(&mut h, text(invalid));
        }
        b.send(&mut h, text("你好"));
        assert!(a.1.is_empty() && b.1.is_empty());
        for _ in 0..9 {
            a.send(&mut h, text("你好"));
        }
        if !reverse && !watch {
            for _ in 0..8 {
                assert_eq!(b.recv(), text("你好"));
            }
        }
        assert!(b.1.is_empty());
    }
}

#[test]
fn legacy_phones_and_windows_receive_only_the_watch_fields_they_understand() {
    let old = MobileCaps::NONE;
    let display = MobileCaps {
        display: true,
        ..old
    };
    let lan = MobileCaps { lan: true, ..old };
    for (mobile, windows, mark_host) in [
        (CONTROL, old, false),
        (old, CONTROL, true),
        (old, display, true),
        (old, lan, true),
    ] {
        let mut h = Hub::default();
        let mut a = join(&mut h, PHONE, 1, Role::Android, mobile);
        let mut b = join(&mut h, DESK, 1, Role::Windows, windows);
        a.send(&mut h, json!({"type":"call","id":DESK,"watch":true}));
        let sid = a.recv()["sid"].clone();
        let offer = b.recv();
        assert_eq!(offer["watch"], true);
        assert_eq!(offer["mobile"] == true, mark_host);
        b.send(&mut h, json!({"type":"accept","sid":sid}));
        let mut started = json!({"type":"started","sid":sid,"same":true,"v":2});
        assert_eq!(a.recv(), started);
        if mark_host {
            started["mobile"] = json!(true);
        }
        assert_eq!(b.recv(), started);
        assert_eq!(b.recv(), json!({"type":"relay","sid":sid}));
        a.send(&mut h, input(&sid));
        a.send(&mut h, json!({"type":"text","sid":sid,"text":"你好"}));
        assert!(b.1.is_empty());
    }
}

#[test]
fn only_a_direct_second_display_accepts_a_larger_mobile_profile() {
    for (watch, display) in [(true, true), (true, false), (false, false)] {
        let (mut h, mut phone, mut pc, sid) = session(false, watch, display, true);
        let profile = |height: u16, fps: u8| json!({"type":"profile","sid":sid,"height":height,"quality":80,"fps":fps,"auto":true});
        let mut offer = candidate(&sid);
        offer["type"] = json!("mobile_lan");
        offer["nonce"] = json!(STANDARD.encode([7; 32]));
        pc.send(&mut h, offer.clone());
        assert_eq!(phone.recv(), offer);
        phone.send(&mut h, profile(1080, 15));
        assert!(pc.1.is_empty());
        phone.send(&mut h, json!({"type":"mobile_connected","sid":sid}));
        assert_eq!(pc.recv()["type"], "mobile_connected");
        for (height, fps) in [(900, 5), (1080, 20)] {
            phone.send(&mut h, profile(height, fps));
            if display {
                assert_eq!(pc.recv(), profile(height, fps));
            }
        }
        let mut custom = profile(1080, 15);
        custom["mbps"] = json!(1);
        for invalid in [
            custom,
            profile(900, 4),
            profile(1080, 21),
            profile(1440, 15),
        ] {
            phone.send(&mut h, invalid);
        }
        assert!(pc.1.is_empty());
        phone.send(&mut h, profile(1080, 15));
        let inflight = pc.1.try_recv().ok();
        assert_eq!(inflight.is_some(), display);
        phone.send(&mut h, json!({"type":"relay","sid":sid}));
        assert_eq!(pc.recv()["type"], "relay");
        if let Some(packet) = inflight {
            assert!(h.take(&pc.0, packet).is_none());
        }
        phone.send(&mut h, profile(1080, 15));
        phone.send(&mut h, profile(720, 30));
        assert_eq!(pc.recv(), profile(720, 30));
        assert!(pc.1.is_empty());
    }
}

#[test]
fn mobile_lan_is_windows_offered_one_shot_and_relay_does_not_replay_old_packets() {
    for reverse in [false, true] {
        let (mut h, mut a, mut b, sid) = session(reverse, false, false, true);
        let (windows, phone) = if reverse {
            (&mut a, &mut b)
        } else {
            (&mut b, &mut a)
        };
        let mut offer = candidate(&sid);
        offer["type"] = json!("mobile_lan");
        offer["nonce"] = json!(STANDARD.encode([7; 32]));
        let connected = json!({"type":"mobile_connected","sid":sid});
        let relay = json!({"type":"relay","sid":sid});
        let mut invalid = offer.clone();
        invalid["nonce"] = json!(STANDARD.encode([0; 31]));
        windows.send(&mut h, invalid);
        let mut public = offer.clone();
        public["addrs"] = json!(["192.0.2.2:50000"]);
        windows.send(&mut h, public);
        phone.send(&mut h, offer.clone());
        phone.send(&mut h, connected.clone());
        assert!(windows.1.is_empty() && phone.1.is_empty());
        windows.send(&mut h, offer.clone());
        windows.send(&mut h, offer.clone());
        assert_eq!(phone.recv(), offer);
        assert!(phone.1.is_empty());
        windows.send(&mut h, connected.clone());
        assert!(phone.1.is_empty());
        a.send(&mut h, input(&sid));
        assert!(h.frame(&b.0, frame(&sid)));
        let prior_input = b.1.try_recv().unwrap();
        let prior_frame = a.1.try_recv().unwrap();
        let (windows, phone) = if reverse {
            (&mut a, &mut b)
        } else {
            (&mut b, &mut a)
        };
        phone.send(&mut h, connected.clone());
        assert_eq!(windows.recv(), connected);
        a.send(&mut h, input(&sid));
        assert!(h.frame(&b.0, frame(&sid)));
        assert!(a.1.is_empty() && b.1.is_empty());
        if !reverse {
            let msg = json!({"type":"text","sid":sid,"text":"你好"});
            a.send(&mut h, msg.clone());
            assert_eq!(b.recv(), msg);
        }
        a.send(&mut h, relay.clone());
        assert_eq!(b.recv(), relay);
        let (windows, phone) = if reverse {
            (&mut a, &mut b)
        } else {
            (&mut b, &mut a)
        };
        phone.send(&mut h, connected);
        windows.send(&mut h, offer);
        assert!(a.1.is_empty() && b.1.is_empty());
        a.send(&mut h, input(&sid));
        assert!(h.frame(&b.0, frame(&sid)));
        assert!(h.take(&b.0, prior_input).is_none());
        assert!(h.take(&a.0, prior_frame).is_none());
        assert_eq!(b.recv(), input(&sid));
        assert_eq!(
            h.take(&a.0, a.1.try_recv().unwrap()),
            Some(Message::Binary(frame(&sid)))
        );
    }
}
