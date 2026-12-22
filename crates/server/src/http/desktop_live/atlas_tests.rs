use super::*;
use VideoMode::{Atlas, Full, Regions};

fn atlas(sid: &Value, size: [u16; 2], rects: &[[u16; 6]]) -> Vec<u8> {
    let mut bytes = sid.as_str().unwrap().as_bytes().to_vec();
    bytes.extend_from_slice(b"LPA1");
    bytes.extend_from_slice(&7u32.to_be_bytes());
    for word in size {
        bytes.extend_from_slice(&word.to_be_bytes());
    }
    bytes.push(rects.len() as u8);
    for word in rects.iter().flatten() {
        bytes.extend_from_slice(&word.to_be_bytes());
    }
    bytes.extend_from_slice(&[0xff, 0xd8, 0xff, 0xd9]);
    bytes
}

fn scroll(sid: &Value, copy: [u16; 6], tiles: &[[u16; 6]]) -> Vec<u8> {
    let mut packet = atlas(sid, [32, 32], tiles);
    packet[36..40].copy_from_slice(b"LPS1");
    packet.splice(44..44, copy.into_iter().flat_map(u16::to_be_bytes));
    packet
}

fn profile_mbps(sid: &Value, mbps: u16) -> Value {
    let mut msg = profile(sid);
    msg["mbps"] = json!(mbps);
    msg
}

#[test]
fn atlas_requires_both_extension_headers_and_desktop_v2() {
    use super::super::super::video_mode;
    use axum::http::HeaderMap;
    let mut h = HeaderMap::new();
    let atlas_name = "x-lumapier-atlas";
    h.insert(atlas_name, "1".parse().unwrap());
    assert_eq!(video_mode(&h), Full);
    h.insert("x-lumapier-desktop", "2".parse().unwrap());
    assert_eq!(video_mode(&h), Full);
    h.insert("x-lumapier-regions", "1".parse().unwrap());
    assert_eq!(video_mode(&h), Atlas);
    h.append(atlas_name, "1".parse().unwrap());
    assert_eq!(video_mode(&h), Regions);
    h.insert(atlas_name, "2".parse().unwrap());
    assert_eq!(video_mode(&h), Regions);
    h.insert(atlas_name, "1".parse().unwrap());
    h.append("x-lumapier-regions", "1".parse().unwrap());
    assert_eq!(video_mode(&h), Full);
}

#[test]
fn atlas_and_manual_bitrate_never_reach_legacy_viewers_or_hosts() {
    for (viewer, host) in [
        (Full, Atlas),
        (Atlas, Full),
        (Regions, Atlas),
        (Atlas, Regions),
        (Atlas, Atlas),
    ] {
        let mut h = Hub::default();
        let mut a = Desk::with_video(&mut h, "1000000001", 1, true, false, viewer);
        let mut b = Desk::with_video(&mut h, "1000000002", 1, true, false, host);
        a.send(&mut h, json!({"type":"call","id":b.0.id,"watch":true}));
        let sid = a.recv()["sid"].clone();
        assert_eq!(b.recv()["sid"], sid);
        let patch = atlas(
            &sid,
            [2, 1],
            &[[0, 0, 1, 1, 0, 0], [3839, 2159, 1, 1, 1, 0]],
        );
        let shifted = scroll(&sid, [0, 1, 3840, 2159, 0, 0], &[[0, 0, 32, 1, 0, 0]]);
        let ack = json!({"type":"frame_ack","sid":sid,"base":7});
        a.send(&mut h, ack.clone());
        a.send(&mut h, profile_mbps(&sid, 5));
        assert!(h.frame(&b.0, shifted.clone()));
        assert!(h.frame(&b.0, patch.clone()));
        assert!(a.1.is_empty() && b.1.is_empty());
        b.send(&mut h, json!({"type":"accept","sid":sid}));
        let expected = match (viewer, host) {
            (Atlas, Atlas) => {
                json!({"type":"started","v":2,"sid":sid,"same":true,"regions":true,"atlas":true})
            }
            (Regions, _) | (_, Regions) => {
                json!({"type":"started","v":2,"sid":sid,"same":true,"regions":true})
            }
            _ => json!({"type":"started","v":2,"sid":sid,"same":true}),
        };
        assert_eq!(a.recv(), expected);
        assert_eq!(b.recv(), expected);
        a.send(&mut h, profile_mbps(&sid, 0));
        assert_eq!(b.recv(), profile(&sid));
        a.send(&mut h, profile_mbps(&sid, 101));
        b.send(&mut h, profile_mbps(&sid, 5));
        assert!(h.frame(&b.0, shifted.clone()));
        assert!(h.frame(&b.0, patch.clone()));
        assert!(a.1.is_empty() && b.1.is_empty());
        a.send(&mut h, ack.clone());
        if viewer != Full && host != Full {
            assert_eq!(b.recv(), ack);
        }
        for rate in [1, 100] {
            a.send(&mut h, profile_mbps(&sid, rate));
            if viewer == Atlas && host == Atlas {
                assert_eq!(b.recv(), profile_mbps(&sid, rate));
            }
        }
        assert!(h.frame(&a.0, shifted.clone()));
        assert!(h.frame(&a.0, patch.clone()));
        assert!(a.1.is_empty() && b.1.is_empty());
        assert!(h.frame(&b.0, patch.clone()));
        if viewer == Atlas && host == Atlas {
            assert_eq!(
                h.take(&a.0, a.1.try_recv().unwrap()),
                Some(Message::Binary(patch.clone()))
            );
        }
        assert!(a.1.is_empty());
        assert!(h.frame(&b.0, shifted.clone()));
        if viewer == Atlas && host == Atlas {
            assert_eq!(
                h.take(&a.0, a.1.try_recv().unwrap()),
                Some(Message::Binary(shifted.clone()))
            );
            assert!(h.frame(&b.0, shifted.clone()));
            a.send(&mut h, json!({"type":"frame_ack","sid":sid,"base":8}));
            assert!(h.take(&a.0, a.1.try_recv().unwrap()).is_none());
            assert!(h.frame(&b.0, patch));
            assert!(h.frame(&b.0, shifted));
        }
        assert!(a.1.is_empty());
    }
}

#[test]
fn atlas_validates_each_rectangle_both_coordinate_spaces_area_and_size() {
    let mut h = Hub::default();
    let host = Desk::join(&mut h, "1000000001", 1);
    let sid = json!("00000000-0000-0000-0000-000000000001");
    let item = [0, 0, 1, 1, 0, 0];
    for count in [0, 1, 33, 255] {
        assert!(!h.frame(&host.0, atlas(&sid, [100, 100], &vec![item; count])));
    }
    for size in [[0, 1], [1, 0], [3841, 1], [1, 2161], [1, 1]] {
        assert!(!h.frame(&host.0, atlas(&sid, size, &[item, item])));
    }
    for rect in [
        [0, 0, 0, 1, 0, 0],
        [0, 0, 1, 0, 0, 0],
        [3840, 0, 1, 1, 0, 0],
        [0, 2160, 1, 1, 0, 0],
        [0, 0, 1, 1, 32, 0],
        [0, 0, 1, 1, 0, 32],
        [0, 0, 1, 1, u16::MAX, 0],
        [0, 0, 1, 1, 0, u16::MAX],
        [0, 0, 32, 32, 0, 0],
    ] {
        assert!(!h.frame(&host.0, atlas(&sid, [32, 32], &[item, rect])));
    }
    let rects: Vec<_> = (0..32).map(|x| [x, 0, 1, 1, x, 0]).collect();
    let mut patch = atlas(&sid, [3840, 2160], &rects);
    for n in 36..patch.len() {
        assert!(!h.frame(&host.0, patch[..n].to_vec()));
    }
    for n in [36, 43, patch.len() - 3, patch.len() - 1] {
        let mut bad = patch.clone();
        bad[n] = 0;
        assert!(!h.frame(&host.0, bad));
    }
    assert!(h.frame(&host.0, patch.clone()));
    patch.resize(MAX_FRAME + 1, 0xff);
    patch[MAX_FRAME] = 0xd9;
    assert!(!h.frame(&host.0, patch.clone()));
    patch.remove(MAX_FRAME - 2);
    assert!(h.frame(&host.0, patch));
}

#[test]
fn scroll_requires_a_bounded_vertical_copy_and_a_valid_overlay() {
    let sid = json!("00000000-0000-0000-0000-000000000001");
    let valid = [0, 0, 3840, 2159, 0, 1];
    let tile = [0, 2159, 32, 1, 0, 0];
    let packet = scroll(&sid, valid, &[tile]);
    let parses = |packet: &[u8]| {
        matches!(
            Video::parse(&packet[36..]),
            Some(Video::Patch { mode: Atlas, .. })
        )
    };
    assert!(parses(&packet));
    for n in 36..packet.len() {
        assert!(!parses(&packet[..n]));
    }
    for copy in [
        [1, 1, 32, 32, 0, 0],
        [0, 0, 20, 20, 0, 0],
        [0, 0, 0, 1, 0, 1],
        [0, 1, 1, 0, 0, 0],
        [1, 0, 3840, 1, 1, 1],
        [0, 2, 3840, 2159, 0, 0],
        [0, 0, 3840, 2159, 0, 2],
        [0, 0, 1, 1, 0, u16::MAX],
    ] {
        assert!(!parses(&scroll(&sid, copy, &[tile])));
    }
    let tiles: Vec<_> = (0..32).map(|i| [i, 0, 1, 32, i, 0]).collect();
    assert!(parses(&scroll(&sid, valid, &tiles)));
    assert!(!parses(&scroll(&sid, valid, &[])));
    assert!(!parses(&scroll(&sid, valid, &[tile; 33])));
    assert!(!parses(&scroll(&sid, valid, &[[0, 0, 1, 1, 32, 0]])));
    assert!(!parses(&scroll(&sid, valid, &[[0, 0, 1, 1, 0, 32]])));
    assert!(!parses(&scroll(&sid, valid, &[[0, 0, 32, 32, 0, 0], tile])));
}
