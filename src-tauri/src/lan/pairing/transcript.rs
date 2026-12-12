use ring::digest::{Context, SHA256};
use subtle::ConstantTimeEq;

use crate::lan::hex_bytes::HexBytes;
use crate::lan::tls::PAIRING_ALPN;

const COMMIT_LABEL: &[u8] = b"plico-pair-commit-v1";
const SAS_TRANSCRIPT_VERSION: u8 = 1;
const SAS_LABEL: &[u8] = b"plico-pair-sas-v1";

/// Binds the client's key, name and nonce before it sees nonce B.
/// The name is part of the SAS and must be fixed at the same time as the nonce.
pub(super) fn commit(
    initiator_spki: &[u8],
    initiator_name: &str,
    nonce_a: HexBytes<32>,
) -> HexBytes<32> {
    let mut digest = Context::new(&SHA256);
    digest.update(COMMIT_LABEL);
    field(&mut digest, initiator_spki);
    field(&mut digest, initiator_name.as_bytes());
    digest.update(&nonce_a.0);
    let mut result = [0; 32];
    result.copy_from_slice(digest.finish().as_ref());
    HexBytes(result)
}

/// Verifies a reveal using a constant-time comparison of the two fixed-length digests.
pub(super) fn verifies(
    commitment: HexBytes<32>,
    initiator_spki: &[u8],
    initiator_name: &str,
    nonce_a: HexBytes<32>,
) -> bool {
    bool::from(
        commitment
            .0
            .ct_eq(&commit(initiator_spki, initiator_name, nonce_a).0),
    )
}

pub(super) struct Participant<'a> {
    pub(super) spki: &'a [u8],
    pub(super) name: &'a str,
    pub(super) nonce: HexBytes<32>,
}

/// Derives the numeric comparison code in TLS client/server order on both endpoints.
pub(super) fn sas(
    exporter: &[u8; 32],
    initiator: Participant<'_>,
    responder: Participant<'_>,
) -> String {
    let mut digest = Context::new(&SHA256);
    for input in [
        SAS_LABEL,
        &[SAS_TRANSCRIPT_VERSION],
        PAIRING_ALPN,
        exporter,
        initiator.spki,
        responder.spki,
        initiator.name.as_bytes(),
        responder.name.as_bytes(),
        &initiator.nonce.0,
        &responder.nonce.0,
    ] {
        field(&mut digest, input);
    }
    let mut first_eight = [0; 8];
    first_eight.copy_from_slice(&digest.finish().as_ref()[..8]);
    let code = u64::from_be_bytes(first_eight) % 1_000_000;
    format!("{code:06}")
}

/// V1 field lengths are four-byte unsigned big-endian integers. Inputs are bounded by TLS or V1.
fn field(digest: &mut Context, bytes: &[u8]) {
    digest.update(&(bytes.len() as u32).to_be_bytes());
    digest.update(bytes);
}

#[cfg(test)]
mod tests;
