//! Core for direct clipboard sharing over the local link.
//!
//! An installation key identifies a device. Sharing requires mutual authentication against keys
//! explicitly paired by the user. Discovery, device names, and addresses confer no trust.
//! See the LAN security rules in `.claude/skills/cs-security/SKILL.md`.

mod delivery;
mod identity;
mod keystore;
mod pairing;
mod peers;
mod receive;
mod tls;
mod wire;

/// Validates archived attribution independently from the installation's trusted peer list.
pub(crate) fn sanitize_history_provenance(
    device_id: &mut Option<String>,
    device_name: &mut Option<String>,
) {
    if device_id.as_deref().is_some_and(|id| {
        id.len() != 64
            || !id
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    }) {
        *device_id = None;
    }
    *device_name = device_name
        .take()
        .and_then(|name| wire::DeviceName::try_from(name).ok())
        .map(wire::DeviceName::into_string);
}
