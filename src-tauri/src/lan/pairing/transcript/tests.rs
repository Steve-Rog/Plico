use super::*;

fn spki(byte: u8) -> [u8; 44] {
    let mut spki = [byte; 44];
    spki[..12].copy_from_slice(b"\x30\x2a\x30\x05\x06\x03\x2b\x65\x70\x03\x21\x00");
    spki
}

#[test]
fn v1_commitment_matches_vector_and_binds_the_key_name_and_nonce() {
    let initiator = spki(1);
    let nonce = HexBytes([3; 32]);
    let commitment = commit(&initiator, "Initiator", nonce);
    assert_eq!(
        hex::encode(commitment.0),
        "ca43657385b4dd0eb6d1f84a77142cfc81ab77afc5519968d6d590e2511c4855"
    );
    assert!(verifies(commitment, &initiator, "Initiator", nonce));
    assert!(!verifies(commitment, &initiator, "Changed name", nonce));
    assert!(!verifies(commitment, &spki(5), "Initiator", nonce));
    assert!(!verifies(
        commitment,
        &initiator,
        "Initiator",
        HexBytes([4; 32])
    ));
}

#[test]
fn v1_sas_matches_vector_and_changes_when_responder_key_is_substituted() {
    let mut exporter = [0; 32];
    exporter[31] = 3;
    let compute = |responder_spki: &[u8]| {
        sas(
            &exporter,
            Participant {
                spki: &spki(1),
                name: "Initiator",
                nonce: HexBytes([3; 32]),
            },
            Participant {
                spki: responder_spki,
                name: "Responder",
                nonce: HexBytes([4; 32]),
            },
        )
    };
    assert_eq!(compute(&spki(2)), "004261");
    assert_eq!(compute(&spki(5)), "846781");
}
