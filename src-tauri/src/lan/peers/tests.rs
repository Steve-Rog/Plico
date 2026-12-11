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
    store.save(PeerRecord::paired(peer.spki(), test_name("First name"))?)?;
    store.save(PeerRecord::paired(peer.spki(), test_name("Second name"))?)?;

    let path = dir.path().join("lan").join("peers.json");
    let records = PeerStore::read(&path)?;
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].device_id, peer.device_id());
    assert_eq!(records[0].spki, hex::encode(peer.spki()));
    assert_eq!(records[0].name.as_str(), "Second name");
    assert!(records[0].receive_enabled);
    assert!(PeerStore::open(dir.path())?
        .trusted_spkis()
        .read()
        .unwrap()
        .contains(peer.spki()));
    assert!(!store.remove("missing")?);
    assert!(store.remove(peer.device_id())?);
    assert!(!store.remove(peer.device_id())?);
    assert!(store.trusted_spkis().read().unwrap().is_empty());
    assert!(PeerStore::read(&path)?.is_empty());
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
        .save(PeerRecord::paired(peer.spki(), test_name("Test peer"))?)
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
    let mut noncanonical = peer.spki().to_vec();
    noncanonical[0] = 0x31;
    let mut longer = peer.spki().to_vec();
    longer.push(0);

    for bad_spki in [&peer.spki()[..43], &noncanonical, &longer] {
        assert!(PeerRecord::paired(bad_spki, test_name("Test peer")).is_err());
        let mut record = PeerRecord::paired(peer.spki(), test_name("Test peer"))?;
        record.spki = hex::encode(bad_spki);
        record.device_id = device_id_for_spki(bad_spki);
        assert!(store.save(record).is_err());
    }
    assert!(store.trusted_spkis().read().unwrap().is_empty());
    assert!(!dir.path().join("lan").join("peers.json").exists());
    Ok(())
}

#[test]
fn simultaneous_writes_keep_both_records_and_trusted_keys() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = PeerStore::open(dir.path())?;
    let a = identity()?;
    let b = identity()?;
    let a_record = PeerRecord::paired(a.spki(), test_name("Test peer"))?;
    let b_record = PeerRecord::paired(b.spki(), test_name("Test peer"))?;
    std::thread::scope(|scope| {
        let first = scope.spawn(|| store.save(a_record));
        let second = scope.spawn(|| store.save(b_record));
        first.join().unwrap()?;
        second.join().unwrap()
    })?;

    let expected = HashSet::from([a.spki().to_vec(), b.spki().to_vec()]);
    assert_eq!(*store.trusted_spkis().read().unwrap(), expected);
    assert_eq!(
        *PeerStore::open(dir.path())?.trusted_spkis().read().unwrap(),
        expected
    );
    Ok(())
}
