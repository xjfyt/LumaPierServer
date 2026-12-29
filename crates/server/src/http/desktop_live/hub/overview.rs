use super::{Hub, MAX_PAIRS};
use crate::services::overview::DesktopOverview;

impl Hub {
    pub(in crate::http::desktop_live) fn overview(&self) -> DesktopOverview {
        let mut snapshot = DesktopOverview {
            online_devices: self.peers.values().filter(|peer| peer.available()).count(),
            active_sessions: 0,
            watch_sessions: 0,
            // Admission reserves a slot even while waiting for an answer.
            used_slots: self.pairs.len() + self.tasks.len() + self.catalogs.len(),
            slot_limit: MAX_PAIRS,
        };
        for pair in self.pairs.keys().filter_map(|sid| self.active(sid)) {
            snapshot.active_sessions += 1;
            snapshot.watch_sessions += usize::from(pair.watch);
        }
        snapshot
    }
}
