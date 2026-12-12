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
mod text;
mod tls;
mod wire;

use std::path::{Path, PathBuf};
use std::time::Duration;

use self::peers::PeerRecord;

/// Deadline for each side of the mutual TLS handshake.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

fn lan_dir(bootstrap: &Path) -> PathBuf {
    bootstrap.join("lan")
}

/// Validates archived attribution independently from the installation's trusted peer list.
pub(crate) fn history_device_id(value: String) -> Option<String> {
    identity::DeviceId::parse(value)
        .ok()
        .map(identity::DeviceId::into_string)
}

/// Normalizes an archived device label using the same rules as pairing.
pub(crate) fn history_device_name(value: String) -> Option<String> {
    wire::DeviceName::try_from(value)
        .ok()
        .map(wire::DeviceName::into_string)
}
