use super::*;

#[test]
fn overview_only_counts_accepted_sessions_with_two_live_peers() {
    for watch in [false, true] {
        let (mut hub, mut viewer, mut host, sid) = invite(true, watch);
        let pending = hub.overview();
        assert_eq!(pending.online_devices, 2);
        assert_eq!(pending.used_slots, 1);
        assert_eq!(pending.active_sessions, 0);
        assert_eq!(pending.watch_sessions, 0);

        start(&mut hub, &mut viewer, &mut host, &sid);
        let live = hub.overview();
        assert_eq!(live.active_sessions, 1);
        assert_eq!(live.watch_sessions, usize::from(watch));

        // A dropped receiver is no longer online even before registration cleanup.
        drop(viewer);
        let disconnected = hub.overview();
        assert_eq!(disconnected.online_devices, 1);
        assert_eq!(disconnected.active_sessions, 0);
        assert_eq!(disconnected.watch_sessions, 0);
        hub.leave(&host.0);
        assert_eq!(hub.overview().used_slots, 0);
    }
}

#[test]
fn overview_counts_file_offers_against_capacity_only() {
    let mut hub = Hub::default();
    let sender = Desk::connect(&mut hub, "1000000001", 1, true);
    let receiver = Desk::connect(&mut hub, "1000000002", 1, true);
    sender.send(
        &mut hub,
        json!({"type":"file_offer","id":receiver.0.id,"name":"report.pdf","size":1,"sha256":"a".repeat(64)}),
    );
    let snapshot = hub.overview();
    assert_eq!(snapshot.used_slots, 1);
    assert_eq!(snapshot.slot_limit, MAX_PAIRS);
    assert_eq!(snapshot.active_sessions, 0);
}
