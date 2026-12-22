use super::*;

#[test]
fn optional_transport_headers_are_independent_and_require_v2() {
    use super::super::super::transport_extensions;
    use axum::http::HeaderMap;
    let mut h = HeaderMap::new();
    h.insert("x-lumapier-tailnet", "1".parse().unwrap());
    h.insert("x-lumapier-feedback", "1".parse().unwrap());
    let legacy = transport_extensions(&h);
    assert!(!legacy.feedback && !legacy.tailnet);
    h.insert("x-lumapier-desktop", "2".parse().unwrap());
    let ok = transport_extensions(&h);
    assert!(ok.feedback && ok.tailnet);
    h.append("x-lumapier-tailnet", "1".parse().unwrap());
    assert!(!transport_extensions(&h).tailnet && transport_extensions(&h).feedback);
    h.insert("x-lumapier-feedback", "2".parse().unwrap());
    assert!(!transport_extensions(&h).feedback);
}

#[test]
fn tailnet_candidates_exclude_reserved_addresses_and_keep_port_and_count_rules() {
    for ip in [
        "100.64.0.1",
        "100.127.255.254",
        "100.115.91.255",
        "100.115.94.0",
        "100.100.1.1",
        "100.100.101.0",
    ] {
        let mixed = ["192.168.2.3:40000".into(), format!("{ip}:1024")];
        assert!(valid_candidate("AQID", &mixed, true));
        assert!(!valid_candidate("AQID", &mixed, false));
    }
    for ip in [
        "100.63.255.255",
        "100.64.0.0",
        "100.127.255.255",
        "100.128.0.0",
        "100.100.0.1",
        "100.100.100.100",
        "100.100.100.255",
        "100.115.92.0",
        "100.115.93.255",
        "100.101.102.103",
        "127.0.0.1",
        "192.0.2.1",
    ] {
        assert!(!valid_candidate(
            "AQID",
            &["10.0.1.2:41000".into(), format!("{ip}:5000")],
            true
        ));
    }
    assert!(!valid_candidate("AQID", &["100.64.0.1:1023".into()], true));
    let peers: Vec<_> = (1..=5).map(|n| format!("100.64.0.{n}:65535")).collect();
    assert!(!valid_candidate("AQID", &peers, true));
    assert!(valid_candidate("AQID", &peers[..4], true));
}

fn report(sid: &Value) -> Value {
    json!({"type":"feedback","sid":sid,"kbps":1000000,"received":240,"decoded":240,"decode_ms":5000})
}

#[test]
fn optional_transport_flags_use_both_clients_and_keep_candidates_same_account() {
    let both = Extensions {
        tailnet: true,
        feedback: true,
        ..Default::default()
    };
    for (viewer, host, same) in [
        (both, Extensions::default(), true),
        (Extensions::default(), both, true),
        (
            Extensions {
                feedback: true,
                tailnet: false,
                ..Default::default()
            },
            both,
            true,
        ),
        (
            both,
            Extensions {
                feedback: false,
                tailnet: true,
                ..Default::default()
            },
            true,
        ),
        (both, both, true),
        (both, both, false),
    ] {
        let mut h = Hub::default();
        let mut a = Desk::extended(
            &mut h,
            "1000000001",
            1,
            true,
            false,
            VideoMode::Full,
            viewer,
        );
        let mut b = Desk::extended(
            &mut h,
            "1000000002",
            if same { 1 } else { 2 },
            true,
            false,
            VideoMode::Full,
            host,
        );
        a.send(&mut h, json!({"type":"call","id":b.0.id,"watch":true}));
        let sid = a.recv()["sid"].clone();
        assert_eq!(b.recv()["sid"], sid);
        let mut mixed = candidate(&sid);
        mixed["addrs"] = json!(["192.168.1.1:50100", "100.86.5.1:51002"]);
        a.send(&mut h, mixed.clone());
        a.send(&mut h, report(&sid));
        assert!(b.1.is_empty());
        b.send(&mut h, json!({"type":"accept","sid":sid}));
        let tailnet = same && viewer.tailnet && host.tailnet;
        let feedback = viewer.feedback && host.feedback;
        let mut started = json!({"type":"started","sid":sid,"same":same,"v":2});
        if feedback {
            started["feedback"] = json!(true);
        }
        if tailnet {
            started["tailnet"] = json!(true);
        }
        assert_eq!(a.recv(), started);
        assert_eq!(b.recv(), started);
        {
            a.send(&mut h, mixed.clone());
            a.send(&mut h, candidate(&sid));
            if same {
                assert_eq!(
                    b.recv(),
                    if tailnet {
                        mixed.clone()
                    } else {
                        candidate(&sid)
                    }
                );
            }
        }
        b.send(&mut h, mixed.clone());
        if tailnet {
            assert_eq!(a.recv(), mixed);
        }
        a.send(&mut h, report(&sid));
        if feedback {
            assert_eq!(b.recv(), report(&sid));
        }
        assert!(a.1.is_empty() && b.1.is_empty());
    }
}

#[test]
fn bounded_feedback_is_viewer_only_and_rate_limited_per_stream() {
    let mut stream = Stream {
        feedback: Some(Rate::default()),
        ..Default::default()
    };
    let max = report(&json!("sid"));
    let sample: Command = serde_json::from_value(max.clone()).unwrap();
    assert!(!stream.allow(false, &sample));
    let mut zero = max.clone();
    for field in ["kbps", "received", "decoded", "decode_ms"] {
        let mut invalid = max.clone();
        invalid[field] = json!(max[field].as_u64().unwrap() + 1);
        assert!(!stream.allow(true, &serde_json::from_value(invalid).unwrap()));
        zero[field] = json!(0);
    }
    assert!(stream.allow(true, &serde_json::from_value(zero).unwrap()));
    assert!(stream.allow(true, &sample));
    assert!(stream.allow(true, &sample));
    assert!(!stream.allow(true, &sample));
    stream.feedback.as_mut().unwrap().start = Some(Instant::now() - Duration::from_secs(1));
    assert!(stream.allow(true, &sample));
}
