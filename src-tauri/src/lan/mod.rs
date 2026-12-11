//! Core for direct clipboard sharing over the local link.
//!
//! An installation key identifies a device. Sharing requires mutual authentication against keys
//! explicitly paired by the user. Discovery, device names, and addresses confer no trust.
//! See the LAN security rules in `.claude/skills/cs-security/SKILL.md`.

mod identity;
mod keystore;
mod pairing;
mod peers;
mod receive;
mod tls;
mod wire;
