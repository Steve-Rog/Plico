//! Core for direct clipboard sharing over the local link.
//!
//! An installation key identifies a device. Sharing requires mutual authentication against keys
//! explicitly paired by the user. Discovery, device names, and addresses confer no trust.
//! See the LAN security rules in `.claude/skills/cs-security/SKILL.md`.

mod authorization;
mod delivery;
mod frame;
mod hex_bytes;
mod identity;
mod keystore;
mod pairing;
mod peers;
mod receive;
mod tls;
mod wire;

use peers::PeerRecord;

/// Validates archived attribution independently from the installation's trusted peer list.
pub(crate) fn sanitize_history_provenance(
    device_id: &mut Option<String>,
    device_name: &mut Option<String>,
) {
    *device_id = device_id
        .take()
        .and_then(|id| identity::DeviceId::parse(id).ok())
        .map(identity::DeviceId::into_string);
    *device_name = device_name
        .take()
        .and_then(|name| wire::DeviceName::try_from(name).ok())
        .map(wire::DeviceName::into_string);
}
