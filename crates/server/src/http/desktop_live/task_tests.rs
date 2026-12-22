use super::*;

fn idle(owner: i32, v2: bool) -> (Hub, Desk, Desk) {
    let mut h = Hub::default();
    let a = Desk::connect(&mut h, "1000000001", 1, true);
    let b = Desk::connect(&mut h, "1000000002", owner, v2);
    (h, a, b)
}

fn file_offer(b: &Desk, size: u64) -> Value {
    json!({"type":"file_offer","id":b.0.id,"name":"报告.pdf","size":size,"sha256":"a".repeat(64)})
}

fn transfer(size: u64) -> (Hub, Desk, Desk, Value) {
    let (mut h, mut a, mut b) = idle(1, true);
    a.send(&mut h, file_offer(&b, size));
    let waiting = a.recv();
    let sid = waiting["sid"].clone();
    assert_eq!(waiting["type"], "file_waiting");
    assert_eq!(
        b.recv(),
        json!({"type":"file_offer","id":a.0.id,"peer":"Laptop","sid":sid,"name":"报告.pdf","size":size,"sha256":"a".repeat(64)})
    );
    (h, a, b, sid)
}

fn accept_file(h: &mut Hub, a: &mut Desk, b: &mut Desk, sid: &Value) {
    b.send(h, json!({"type":"file_accept","sid":sid}));
    let started = json!({"type":"file_started","sid":sid});
    assert_eq!(a.recv(), started);
    assert_eq!(b.recv(), started);
}

fn chunk(sid: &Value, offset: u64, len: usize) -> Vec<u8> {
    [
        b"LPF1".as_slice(),
        sid.as_str().unwrap().as_bytes(),
        &offset.to_be_bytes(),
        &vec![0x42; len],
    ]
    .concat()
}

#[test]
fn only_one_allowed_app_and_matching_response_per_accepted_same_account_control() {
    for app in ["a".repeat(32), "0".repeat(32)] {
        for (same, watch) in [(true, false), (false, false), (true, true)] {
            let (mut h, mut a, mut b, sid) = offer(same, watch, true, true);
            let launch = json!({"type":"app","sid":sid,"app":app});
            let result = json!({"type":"app_result","sid":sid,"app":app,"ok":true});
            a.send(&mut h, launch.clone());
            start_stream(&mut h, &mut a, &mut b, &sid, same);
            b.send(&mut h, launch.clone());
            b.send(&mut h, result.clone());
            a.send(&mut h, json!({"type":"app","sid":sid,"app":"shell"}));
            a.send(&mut h, launch.clone());
            if same && !watch {
                assert_eq!(b.recv(), launch);
                a.send(&mut h, result.clone());
                b.send(&mut h, result.clone());
                assert_eq!(a.recv(), result);
            }
            a.send(&mut h, launch);
            b.send(&mut h, result);
            assert!(a.1.is_empty() && b.1.is_empty());
        }
    }
    for bad in [
        json!({"type":"app","sid":"s","app":"notes","path":"input.txt"}),
        json!({"type":"power_request","id":"id","action":"custom"}),
    ] {
        assert!(serde_json::from_value::<Command>(bad).is_err());
    }
}

#[test]
fn tasks_require_matching_owner_version_and_valid_metadata() {
    for (owner, v2) in [(2, true), (1, false)] {
        for file in [false, true] {
            let (mut h, mut a, b) = idle(owner, v2);
            let command = if file {
                file_offer(&b, 4)
            } else {
                json!({"type":"power_request","id":b.0.id,"action":"shutdown"})
            };
            a.send(&mut h, command);
            assert_eq!(a.recv()["reason"], "unavailable");
            assert!(h.tasks.is_empty() && b.1.is_empty());
        }
    }
    for (field, value) in [
        ("name", json!("../outside.txt")),
        ("name", json!("D:\\data")),
        ("name", json!("\u{202e}name")),
        ("name", json!("a".repeat(241))),
        ("size", json!(0)),
        ("size", json!(67108865)),
        ("sha256", json!("f".repeat(63))),
        ("sha256", json!("g".repeat(64))),
    ] {
        let (mut h, mut a, b) = idle(1, true);
        let mut cmd = file_offer(&b, 2);
        cmd[field] = value;
        a.send(&mut h, cmd);
        assert_eq!(a.recv(), json!({"type":"file_ended","reason":"invalid"}));
        assert!(h.tasks.is_empty() && b.1.is_empty());
    }
}

#[test]
fn file_dialog_never_grants_control_or_power_and_checks_direction() {
    let (mut h, mut a, mut b, sid) = transfer(65537);
    let c = Desk::connect(&mut h, "1000000003", 1, true);
    for desk in [&a, &c] {
        desk.send(&mut h, json!({"type":"accept","sid":sid}));
        desk.send(&mut h, json!({"type":"file_accept","sid":sid}));
        desk.send(&mut h, json!({"type":"power_end","sid":sid}));
    }
    assert!(h.frame(&a.0, chunk(&sid, 0, 2)));
    assert!(a.1.is_empty() && b.1.is_empty());
    accept_file(&mut h, &mut a, &mut b, &sid);
    a.send(&mut h, input(&sid));
    a.send(&mut h, json!({"type":"app","app":"notes","sid":sid}));
    assert!(h.frame(&b.0, frame(&sid)));
    b.send(&mut h, json!({"type":"power_result","sid":sid,"ok":true}));
    c.send(&mut h, json!({"type":"file_end","sid":sid}));
    assert!(h.frame(&c.0, chunk(&sid, 0, 1)));
    assert!(h.frame(&b.0, chunk(&sid, 0, 1)));
    assert!(a.1.is_empty() && b.1.is_empty());
    b.send(&mut h, json!({"type":"call","id":c.0.id,"watch":true}));
    assert_eq!(b.recv()["reason"], "busy");
    for (offset, size) in [(0, 65536), (65536, 1)] {
        let packet = chunk(&sid, offset, size);
        assert!(h.frame(&a.0, packet.clone()));
        assert_eq!(
            h.take(&b.0, b.1.try_recv().unwrap()),
            Some(Message::Binary(packet))
        );
        let ack = json!({"type":"file_ack","sid":sid,"offset":offset+size as u64});
        a.send(&mut h, ack.clone());
        b.send(&mut h, ack.clone());
        assert_eq!(a.recv(), ack);
    }
    let done = json!({"type":"file_ended","sid":sid,"reason":"completed"});
    assert_eq!(a.recv(), done);
    assert_eq!(b.recv(), done);
    assert!(h.tasks.is_empty() && h.peers.values().all(|p| p.sid.is_none()));
}

#[test]
fn transfer_rejects_overflow_wrong_offsets_duplicate_data_and_premature_ack() {
    for (offset, len) in [(1, 2), (0, 0), (0, 65537), (0, 5), (0, 4)] {
        let (mut h, mut a, mut b, sid) = transfer(4);
        accept_file(&mut h, &mut a, &mut b, &sid);
        assert!(h.frame(&a.0, chunk(&sid, offset, len)));
        if len == 4 {
            let pending = b.1.try_recv().unwrap();
            assert!(h.frame(&a.0, chunk(&sid, 0, len)));
            assert!(h.take(&b.0, pending).is_none());
        }
        assert_eq!(a.recv()["reason"], "invalid");
        assert_eq!(b.recv()["reason"], "invalid");
    }
    for early in [true, false] {
        let (mut h, mut a, mut b, sid) = transfer(4);
        accept_file(&mut h, &mut a, &mut b, &sid);
        assert!(h.frame(&a.0, chunk(&sid, 0, 4)));
        let pending = b.1.try_recv().unwrap();
        if !early {
            assert!(h.take(&b.0, pending).is_some());
        }
        b.send(
            &mut h,
            json!({"type":"file_ack","sid":sid,"offset":if early {4} else {3}}),
        );
        assert_eq!(a.recv()["reason"], "invalid");
    }
}

#[test]
fn timeout_cancel_or_peer_departure_discard_in_flight_bytes() {
    for reason in ["timeout", "closed", "cancel"] {
        let (mut h, mut a, mut b, sid) = transfer(67108864);
        accept_file(&mut h, &mut a, &mut b, &sid);
        assert!(h.frame(&a.0, chunk(&sid, 0, 65536)));
        let pending = b.1.try_recv().unwrap();
        match reason {
            "timeout" => {
                h.tasks.get_mut(sid.as_str().unwrap()).unwrap().expire();
                assert!(h.tick(&a.0, true));
            }
            "closed" => h.leave(&a.0),
            _ => a.send(&mut h, json!({"type":"file_end","sid":sid})),
        }
        assert!(h.take(&b.0, pending).is_none());
        assert!(h.tasks.is_empty());
        assert_eq!(
            b.recv()["reason"],
            if reason == "timeout" {
                "timeout"
            } else {
                "closed"
            }
        );
    }
}

#[test]
fn power_only_accepts_target_response_and_has_no_desktop_or_file_grant() {
    for reason in ["declined", "completed", "failed"] {
        let (mut h, mut a, mut b) = idle(1, true);
        let c = Desk::connect(&mut h, "1000000003", 1, true);
        a.send(
            &mut h,
            json!({"type":"power_request","id":b.0.id,"action":"restart"}),
        );
        let waiting = a.recv();
        assert_eq!(waiting["type"], "power_waiting");
        let sid = waiting["sid"].clone();
        assert_eq!(
            b.recv(),
            json!({"type":"power_offer","id":a.0.id,"peer":"Laptop","sid":sid,"action":"restart"})
        );
        for desk in [&a, &c] {
            desk.send(&mut h, json!({"type":"power_result","sid":sid,"ok":true}));
        }
        b.send(&mut h, json!({"type":"file_accept","sid":sid}));
        b.send(&mut h, json!({"type":"file_end","sid":sid}));
        b.send(&mut h, json!({"type":"accept","sid":sid}));
        a.send(&mut h, input(&sid));
        assert!(h.frame(&a.0, chunk(&sid, 0, 1)));
        assert!(a.1.is_empty() && b.1.is_empty());
        if reason == "declined" {
            b.send(&mut h, json!({"type":"power_end","sid":sid}));
        } else {
            b.send(
                &mut h,
                json!({"type":"power_result","sid":sid,"ok":reason=="completed"}),
            );
        }
        let done = json!({"type":"power_ended","sid":sid,"reason":reason});
        assert_eq!(a.recv(), done);
        assert_eq!(b.recv(), done);
        assert!(h.tasks.is_empty());
    }
}
