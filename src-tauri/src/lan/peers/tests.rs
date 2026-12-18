use super::*;
use crate::lan::tls::tests::identity;

fn test_name(name: &str) -> DeviceName {
    DeviceName::try_from(name.to_owned()).unwrap()
}

#[test]
fn store_persists_replaces_and_removes_a_peer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let peer = identity()?;
    let store = PeerStore::open(dir.path())?;
    store.save(PeerRecord::paired(*peer.spki(), test_name("First name")))?;
    assert!(store.set_receive_enabled(peer.device_id(), false)?);
    let repaired = PeerRecord::paired(*peer.spki(), test_name("Second name"));
    let repaired_at = repaired.paired_at;
    store.save(repaired)?;

    let path = dir.path().join("lan").join("peers.json");
    let records = PeerStore::read(&path)?;
    assert_eq!(records.len(), 1);
    assert_eq!(&records[0].device_id, peer.device_id());
    assert_eq!(&records[0].spki, peer.spki());
    let json = serde_json::to_value(&records[0])?;
    assert_eq!(json["spki"], hex::encode(peer.spki().as_bytes()));
    assert_eq!(records[0].name.as_str(), "Second name");
    assert!(!records[0].receive_enabled);
    assert_eq!(records[0].paired_at, repaired_at);
    assert!(PeerStore::open(dir.path())?
        .trusted_spkis()
        .read()
        .unwrap()
        .contains(peer.spki()));
    assert!(!store.remove(&DeviceId::parse("ff".repeat(32)).unwrap())?);
    assert!(store.remove(peer.device_id())?);
    assert!(!store.remove(peer.device_id())?);
    assert!(store.trusted_spkis().read().unwrap().is_empty());
    assert!(PeerStore::read(&path)?.is_empty());
    Ok(())
}

#[test]
fn auto_send_starts_off_and_only_saves_paired_ids_separately_from_peers() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let peer = identity()?;
    let unknown = identity()?;
    let store = PeerStore::open(dir.path())?;
    store.save(PeerRecord::paired(*peer.spki(), test_name("Test peer")))?;
    let saved_peers = fs::read(&store.path)?;
    assert!(store.auto_send_devices().is_empty());
    assert!(!store.set_auto_send(unknown.device_id(), true)?);
    assert!(!store.auto_send_path.exists());

    auto_send_store::write(
        &store.auto_send_path,
        HashMap::from([(unknown.device_id().clone(), Utc::now())]),
    )?;
    let store = PeerStore::open(dir.path())?;
    assert!(store.auto_send_devices().is_empty());
    assert!(store.set_auto_send(peer.device_id(), true)?);
    let expected = HashSet::from([peer.device_id().clone()]);
    assert_eq!(
        auto_send_store::read(&store.auto_send_path)?
            .into_keys()
            .collect::<HashSet<_>>(),
        expected
    );
    assert_eq!(PeerStore::open(dir.path())?.auto_send_devices(), expected);
    assert_eq!(fs::read(&store.path)?, saved_peers);

    assert!(store.set_auto_send(peer.device_id(), false)?);
    assert!(PeerStore::open(dir.path())?.auto_send_devices().is_empty());
    store.reset()?;
    assert!(!store.auto_send_path.exists());
    Ok(())
}

#[test]
fn bad_auto_send_file_preserves_pairing_and_cannot_be_overwritten() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let peer = identity()?;
    let store = PeerStore::open(dir.path())?;
    store.save(PeerRecord::paired(*peer.spki(), test_name("Test peer")))?;
    for bad_bytes in [br#"{"version":42,"devices":[]}"#.as_slice(), b"broken"] {
        fs::write(&store.auto_send_path, bad_bytes)?;
        let loaded = PeerStore::open(dir.path())?;
        assert!(loaded.find(peer.device_id()).is_some());
        assert!(loaded.auto_send_devices().is_empty());
        assert!(loaded.set_auto_send(peer.device_id(), true).is_err());
        assert_eq!(fs::read(&store.auto_send_path)?, bad_bytes);
    }
    Ok(())
}

#[test]
fn pairing_again_in_an_older_version_does_not_restore_automatic_sharing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let peer = identity()?;
    let store = PeerStore::open(dir.path())?;
    let mut record = PeerRecord::paired(*peer.spki(), test_name("Test peer"));
    store.save(record.clone())?;
    assert!(store.set_auto_send(peer.device_id(), true)?);

    record.paired_at += chrono::TimeDelta::seconds(1);
    write_lan_file(
        &store.path,
        &PeerFile {
            version: STORE_VERSION,
            peers: vec![record],
        },
        MAX_PEER_FILE_BYTES,
    )?;
    assert!(PeerStore::open(dir.path())?.auto_send_devices().is_empty());
    Ok(())
}

#[test]
fn broken_auto_send_storage_cannot_prevent_trust_revocation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let peer = identity()?;
    let store = PeerStore::open(dir.path())?;
    let record = PeerRecord::paired(*peer.spki(), test_name("Test peer"));
    store.save(record.clone())?;
    assert!(store.set_auto_send(peer.device_id(), true)?);
    fs::remove_file(&store.auto_send_path)?;
    fs::create_dir(&store.auto_send_path)?;

    assert!(store.remove(peer.device_id())?);
    assert!(store.auto_send_devices().is_empty());
    assert!(store.trusted_spkis().read().unwrap().is_empty());
    store.save(record)?;
    store.reset()?;
    assert!(store.trusted_spkis().read().unwrap().is_empty());
    Ok(())
}

#[test]
fn unknown_version_refuses_open_and_mutations_without_replacing_the_file() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let existing = PeerStore::open(dir.path())?;
    let peer = identity()?;
    fs::create_dir(dir.path().join("lan"))?;
    let path = dir.path().join("lan").join("peers.json");
    let future = br#"{"version":42,"other":"a future schema"}"#;
    fs::write(&path, future)?;
    let result = PeerStore::open(dir.path());
    assert_eq!(
        result.err().unwrap().to_string(),
        "unsupported LAN peer store version"
    );
    assert!(existing
        .save(PeerRecord::paired(*peer.spki(), test_name("Test peer")))
        .is_err());
    assert!(existing.remove(peer.device_id()).is_err());
    assert_eq!(fs::read(path)?, future);
    assert!(existing.trusted_spkis().read().unwrap().is_empty());
    Ok(())
}

#[test]
fn only_canonical_ed25519_spki_is_accepted() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = PeerStore::open(dir.path())?;
    let peer = identity()?;
    let mut noncanonical = peer.spki().as_bytes().to_vec();
    noncanonical[0] = 0x31;
    let mut longer = peer.spki().as_bytes().to_vec();
    longer.push(0);

    let path = &store.path;
    fs::create_dir_all(path.parent().unwrap())?;
    let record = PeerRecord::paired(*peer.spki(), test_name("Test peer"));

    for bad_spki in [&peer.spki().as_bytes()[..43], &noncanonical, &longer] {
        assert!(Spki::parse(bad_spki).is_err());
        let mut invalid = serde_json::to_value(&record)?;
        invalid["spki"] = hex::encode(bad_spki).into();

        let bytes = serde_json::to_vec(&serde_json::json!({
            "version": STORE_VERSION,
            "peers": [invalid],
        }))?;
        fs::write(path, &bytes)?;
        assert!(PeerStore::open(dir.path()).is_err());
        assert!(store.save(record.clone()).is_err());
        assert_eq!(fs::read(path)?, bytes);
        assert!(store.trusted_spkis().read().unwrap().is_empty());
    }

    fs::remove_file(path)?;
    let unrelated = identity()?;
    let mismatched = PeerRecord {
        device_id: unrelated.device_id().clone(),
        ..record
    };
    assert!(store.save(mismatched).is_err());
    assert!(store.trusted_spkis().read().unwrap().is_empty());
    assert!(!path.exists());
    Ok(())
}

#[test]
fn simultaneous_writes_keep_both_records_and_trusted_keys() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = PeerStore::open(dir.path())?;
    let a = identity()?;
    let b = identity()?;
    let a_record = PeerRecord::paired(*a.spki(), test_name("Test peer"));
    let b_record = PeerRecord::paired(*b.spki(), test_name("Test peer"));
    std::thread::scope(|scope| {
        let first = scope.spawn(|| store.save(a_record));
        let second = scope.spawn(|| store.save(b_record));
        first.join().unwrap()?;
        second.join().unwrap()
    })?;

    let expected = HashSet::from([*a.spki(), *b.spki()]);
    assert_eq!(*store.trusted_spkis().read().unwrap(), expected);
    assert_eq!(
        *PeerStore::open(dir.path())?.trusted_spkis().read().unwrap(),
        expected
    );
    Ok(())
}

#[test]
fn windows_replace_retries_the_same_staged_file_with_bounded_wait() {
    let dir = tempfile::tempdir().unwrap();
    let staged = NamedTempFile::new_in(dir.path()).unwrap();
    fs::write(staged.path(), b"synthetic new records").unwrap();
    let path = dir.path().join(PEERS_FILE);
    fs::write(&path, b"synthetic old records").unwrap();
    let mut calls = 0;
    let mut delays = Vec::new();

    retry_persist(
        staged,
        |file| {
            calls += 1;
            if calls < 3 {
                assert_eq!(fs::read(&path).unwrap(), b"synthetic old records");
                return Err(tempfile::PersistError {
                    error: io::Error::from_raw_os_error(32),
                    file,
                });
            }
            file.persist(&path)
        },
        |delay| delays.push(delay.as_millis()),
    )
    .unwrap();
    assert_eq!(calls, 3);
    assert_eq!(delays, [75, 150]);
    assert_eq!(fs::read(path).unwrap(), b"synthetic new records");
}
