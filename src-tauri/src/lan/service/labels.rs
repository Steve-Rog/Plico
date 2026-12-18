//! Tells apart paired devices that share a name, the same way in Preferences, the card menu and
//! the outcome of a send.

use std::collections::HashSet;

use super::PairedDevice;

/// The first paired device keeps its name, later ones become "Name (2)", "Name (3)". Only what is
/// shown changes: saved pairings and received cards keep the name confirmed during pairing.
pub(super) fn number_repeated_names(peers: &mut [PairedDevice]) {
    let key = |peer: &PairedDevice| peer.name.as_str().to_lowercase();
    let mut taken: HashSet<_> = peers.iter().map(key).collect();
    if taken.len() == peers.len() {
        return;
    }

    let mut by_age: Vec<_> = peers.iter_mut().collect();
    by_age.sort_by(|left, right| {
        let age = left.paired_at.cmp(&right.paired_at);
        age.then_with(|| left.device_id.as_str().cmp(right.device_id.as_str()))
    });

    let mut seen = HashSet::new();
    for peer in by_age {
        if seen.insert(key(peer)) {
            continue;
        }
        let free = (2..)
            .map(|number| peer.name.numbered(number))
            .find(|name| taken.insert(name.as_str().to_lowercase()));
        if let Some(name) = free {
            peer.name = name;
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};

    use super::*;
    use crate::lan::identity::DeviceId;
    use crate::lan::wire::DeviceName;

    /// `id` is one hex digit, `minute` the age of the pairing.
    fn peer(id: &str, name: &str, minute: i64) -> PairedDevice {
        PairedDevice {
            device_id: DeviceId::parse(id.repeat(64)).unwrap(),
            name: DeviceName::try_from(name.to_owned()).unwrap(),
            paired_at: DateTime::<Utc>::from_timestamp(minute * 60, 0).unwrap(),
            receive_enabled: true,
            auto_send: false,
            online: false,
            recognized: true,
        }
    }

    fn labels(mut peers: Vec<PairedDevice>) -> Vec<String> {
        number_repeated_names(&mut peers);
        peers
            .into_iter()
            .map(|peer| peer.name.into_string())
            .collect()
    }

    #[test]
    fn different_names_stay_as_they_are() {
        assert_eq!(
            labels(vec![peer("a", "Mac", 2), peer("b", "PC", 1)]),
            ["Mac", "PC"]
        );
    }

    #[test]
    fn the_first_paired_keeps_its_name_whatever_the_order_and_case() {
        assert_eq!(
            labels(vec![
                peer("a", "Mac", 3),
                peer("b", "mac", 1),
                peer("c", "Mac", 2),
                peer("d", "PC", 4),
            ]),
            ["Mac (3)", "mac", "Mac (2)", "PC"]
        );
    }

    #[test]
    fn pairings_of_the_same_moment_have_a_stable_order() {
        let (first, second) = (peer("a", "Mac", 1), peer("b", "Mac", 1));
        assert_eq!(
            labels(vec![first.clone(), second.clone()]),
            ["Mac", "Mac (2)"]
        );
        assert_eq!(labels(vec![second, first]), ["Mac (2)", "Mac"]);
    }

    #[test]
    fn a_number_already_used_as_a_name_is_skipped() {
        assert_eq!(
            labels(vec![
                peer("a", "Mac", 1),
                peer("b", "Mac", 2),
                peer("c", "Mac (2)", 3),
            ]),
            ["Mac", "Mac (3)", "Mac (2)"]
        );
    }
}
