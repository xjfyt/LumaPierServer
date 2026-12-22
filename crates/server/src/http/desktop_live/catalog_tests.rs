use super::super::super::{protocol, supports_catalog};
use super::*;

const RID: &str = "00000000aabbccdd00000000aabbccdd";

fn request(a: &Desk, b: &Desk, h: &mut Hub) {
    a.send(h, json!({"type":"catalog_request","peer":b.0.id,"rid":RID}));
}

fn idle(owner: i32, catalog: bool) -> (Hub, Desk, Desk) {
    let mut h = Hub::default();
    let a = Desk::connect(&mut h, "1000000001", 1, true);
    let b = Desk::negotiated(&mut h, "1000000002", owner, true, catalog);
    (h, a, b)
}

fn catalog() -> (Hub, Desk, Desk) {
    let (mut h, a, mut b) = idle(1, true);
    request(&a, &b, &mut h);
    let offer = b.1.try_recv().unwrap();
    let Some(Message::Text(text)) = h.take(&b.0, offer) else {
        panic!("missing offer")
    };
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap(),
        json!({"type":"catalog_offer","peer":a.0.id,"rid":RID})
    );
    (h, a, b)
}

fn error() -> Value {
    json!({"type":"catalog_error","rid":RID})
}

#[test]
fn catalog_negotiation_owner_and_idle_checks() {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("x-lumapier-catalog", "1".parse().unwrap());
    assert!(!supports_catalog(&headers));
    headers.insert("x-lumapier-desktop", "2".parse().unwrap());
    assert!(supports_catalog(&headers));
    headers.append("x-lumapier-catalog", "1".parse().unwrap());
    assert!(!supports_catalog(&headers));
    for (owner, capable) in [(1, false), (2, true)] {
        let (mut h, mut a, b) = idle(owner, capable);
        request(&a, &b, &mut h);
        assert_eq!(a.recv(), error());
        assert!(h.catalogs.is_empty() && b.1.is_empty());
    }
    let (mut h, mut a, mut b) = catalog();
    a.send(&mut h, json!({"type":"call","id":b.0.id,"watch":false}));
    assert_eq!(a.recv()["reason"], "busy");
    b.send(
        &mut h,
        json!({"type":"power_request","id":a.0.id,"action":"restart"}),
    );
    assert_eq!(b.recv()["reason"], "busy");
    assert!(h.pairs.is_empty() && h.tasks.is_empty());
}

#[test]
fn results_only_from_intended_peer_and_immediate_followup_call() {
    let (mut h, mut a, mut b) = catalog();
    let c = Desk::connect(&mut h, "1000000003", 1, true);
    let result = json!({"type":"catalog_result","rid":RID,"apps":[{"id":"a".repeat(32),"name":"图片","icon":""}]});
    assert!(h.expects_catalog(&b.0, RID));
    assert!(!h.expects_catalog(&b.0, &"b".repeat(32)));
    for d in [&a, &c] {
        assert!(!h.expects_catalog(&d.0, RID));
        d.send(&mut h, result.clone());
        d.send(&mut h, error());
    }
    b.send(&mut h, json!({"type":"catalog_cancel","rid":RID}));
    assert!(a.1.is_empty() && b.1.is_empty());
    b.send(&mut h, result.clone());
    b.send(&mut h, result.clone());
    assert_eq!(a.recv(), result);
    assert!(a.1.is_empty() && b.1.is_empty() && h.catalogs.is_empty());
    a.send(&mut h, json!({"type":"call","id":b.0.id,"watch":false}));
    assert_eq!(a.recv()["type"], "waiting");
    assert_eq!(b.recv()["type"], "offer");
}

#[test]
fn catalog_releases_both_slots_on_cancel_decline_timeout_and_disconnect() {
    for reason in ["cancel", "decline", "timeout", "closed"] {
        let (mut h, mut a, mut b) = catalog();
        match reason {
            "cancel" => a.send(&mut h, json!({"type":"catalog_cancel","rid":RID})),
            "decline" => b.send(&mut h, error()),
            "timeout" => {
                h.catalogs.values_mut().next().unwrap().expire();
                assert!(h.tick(&b.0, true));
            }
            _ => h.leave(&b.0),
        }
        assert_eq!(a.recv(), error());
        if reason != "closed" {
            assert_eq!(b.recv(), error());
        }
        assert!(h.catalogs.is_empty() && h.peers.values().all(|p| p.sid.is_none()));
        assert!(!h.expects_catalog(&b.0, RID));
    }
}

fn icon(width: u32) -> String {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut data = Vec::new();
    let mut writer = png::Encoder::new(&mut data, width, 1)
        .write_header()
        .unwrap();
    writer.write_image_data(&vec![255; width as usize]).unwrap();
    writer.finish().unwrap();
    STANDARD.encode(data)
}

fn valid(apps: Value) -> bool {
    let msg = json!({"type":"catalog_result","rid":RID,"apps":apps});
    let Some(Command::CatalogResult { apps, .. }) = protocol::parse(&msg.to_string(), 1280) else {
        return false;
    };
    protocol::valid_catalog(&apps)
}

#[test]
fn larger_message_budget_only_for_bounded_path_free_catalogs() {
    let row = json!({"id":RID,"name":"文".repeat(64),"icon":icon(128)});
    assert!(valid(json!([row])));
    assert!(!valid(json!([row, row])));
    let mut rows = Vec::new();
    for i in 0..48 {
        rows.push(json!({"id":format!("{i:032x}"),"name":"测试","icon":""}));
    }
    assert!(valid(json!(rows)));
    rows.push(row.clone());
    assert!(!valid(json!(rows)));
    for (field, bad) in [
        ("id", json!("A".repeat(32))),
        ("id", json!("a".repeat(33))),
        ("icon", json!("AAAA")),
        ("icon", json!(icon(129))),
        ("icon", json!("a".repeat(8193))),
        ("name", json!("a".repeat(65))),
        ("name", json!("../a")),
        ("name", json!("a\n")),
        ("path", json!("path")),
    ] {
        let mut invalid = row.clone();
        invalid[field] = bad;
        assert!(!valid(json!([invalid])));
    }
    let other = json!({"type":"catalog_cancel","rid":"f".repeat(1281)});
    assert!(protocol::parse(&other.to_string(), 1280).is_none());
}
