use super::super::tests::{bind_loopback, load, test_service_with};
use super::super::LanChange;
use super::*;
use crate::db::items::insert_item;
use crate::db::models::{ClipboardItem, ClipboardKind};
use crate::db::test_support::memory_pool;
use crate::db::DatabaseState;
use crate::lan::firewall::{Access, Firewall};
use crate::lan::identity::DeviceIdentity;
use crate::lan::keystore::memory::MemoryKeyStore;
use crate::lan::text::MAX_TEXT_BYTES;
use crate::lan::PeerRecord;

async fn set_enabled(service: &LanService, enabled: bool) {
    let mut lifecycle = service.0.lifecycle.lock().await;
    lifecycle
        .apply(&LanChange::Enabled(enabled), &service.0.discovery)
        .await
        .1
        .unwrap();
}

#[tokio::test]
async fn send_menu_follows_the_lan_state_and_the_card_policy() {
    let dir = tempfile::tempdir().unwrap();
    let firewall = Firewall {
        check: || Access::Open,
        allow: |_| Ok(()),
        remove: |_| Ok(()),
    };
    let service = test_service_with(firewall, bind_loopback);
    let pool = memory_pool().await;
    let db = DatabaseState::new(pool.clone());
    let loaded = load(dir.path(), &service, db, &MemoryKeyStore::default());
    let trust = loaded.authorization().unwrap().clone();
    for name in ["beta", "Alpha", "Alpha"] {
        let key = DeviceIdentity::load_or_create(&MemoryKeyStore::default()).unwrap();
        let name = DeviceName::try_from(name.to_owned()).unwrap();
        let peer = PeerRecord::paired(*key.spki(), name);
        trust.save_peer(peer).await.unwrap();
    }
    service.finish_initialization(loaded, async |_| {}).await;

    let limit = MAX_TEXT_BYTES as usize;
    let card = |id: &str, content: String| ClipboardItem {
        content_hash: id.to_owned(),
        content,
        ..ClipboardItem::fixture(id)
    };
    let cards = [
        card("text", "synthetic text".to_owned()),
        card("longest", "a ".repeat(limit / 2)),
        card("too-long", "a ".repeat(limit / 2) + "a"),
        ClipboardItem {
            is_sensitive: true,
            ..card("protected", "synthetic private text".to_owned())
        },
        card("secret", "-----BEGIN PRIVATE KEY-----".to_owned()),
        ClipboardItem {
            kind: ClipboardKind::Image,
            ..card("image", "synthetic.png".to_owned())
        },
    ];
    for card in &cards {
        insert_item(&pool, card).await.unwrap();
    }

    assert!(service.send_menu("text").await.is_none(), "LAN off");
    set_enabled(&service, true).await;

    let menu = service.send_menu("text").await.unwrap();
    assert_eq!(menu.hint, None);
    let names: Vec<_> = menu.devices.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "Alpha (2)", "beta"]);
    // The outcome of a send names the device as the menu did.
    for device in &menu.devices {
        let (_, name) = service.names(&device.id).await;
        assert_eq!(name.unwrap().as_str(), device.name.as_str());
    }
    assert!(menu.devices.iter().all(|device| !device.online));
    for (id, hint) in [
        ("longest", None),
        ("too-long", Some(SendHint::TooLarge)),
        ("protected", Some(SendHint::Protected)),
        ("secret", Some(SendHint::SensitiveOff)),
    ] {
        assert_eq!(service.send_menu(id).await.unwrap().hint, hint, "{id}");
    }

    let mut lifecycle = service.0.lifecycle.lock().await;
    let allow = LanChange::AllowSensitive(true);
    let (_, saved) = lifecycle.apply(&allow, &service.0.discovery).await;
    saved.unwrap();
    assert!(lifecycle.status().allow_sensitive);
    drop(lifecycle);
    for (id, hint) in [
        ("protected", SendHint::Protected),
        ("secret", SendHint::Sensitive),
    ] {
        assert_eq!(service.send_menu(id).await.unwrap().hint, Some(hint));
    }
    for id in ["image", "missing"] {
        assert!(service.send_menu(id).await.is_none(), "{id}");
    }

    let editing = service.0.lifecycle.lock().await;
    assert!(service.send_menu("text").await.is_none(), "LAN edit");
    drop(editing);

    set_enabled(&service, false).await;
    assert!(service.send_menu("text").await.is_none(), "LAN off again");

    // Turning sharing off and a new launch both keep the choice.
    let db = DatabaseState::new(pool);
    let restarted = load(dir.path(), &service, db, &MemoryKeyStore::default());
    assert!(restarted.status().allow_sensitive && !restarted.status().enabled);
    assert!(restarted.authorization().unwrap().allows_sensitive());
}
