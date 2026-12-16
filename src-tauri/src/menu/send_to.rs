//! Rows of the "Send to" submenu, shared by the native menu and the Windows menu window.

use crate::i18n::clipboard_menu::{label, Key};
use crate::lan::{SendDevice, SendHint, SendMenu};
use crate::settings::Language;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SendRow {
    /// Why this card cannot be sent, or a warning about its content; never picked.
    Hint(&'static str),
    Separator,
    NoDevices(&'static str),
    Device {
        id: String,
        name: String,
        /// Follows the name of a device that looks offline; the row can still be picked.
        offline: Option<&'static str>,
        enabled: bool,
    },
    AddDevice(&'static str),
}

/// A card that cannot leave lists its devices disabled under the reason, with nothing to pick.
/// An allowed sensitive card keeps a warning above devices that can be picked.
pub(super) fn rows(menu: &SendMenu, lang: Language) -> Vec<SendRow> {
    if menu.devices.is_empty() {
        return vec![
            SendRow::NoDevices(label(lang, Key::NoPairedDevices)),
            SendRow::Separator,
            SendRow::AddDevice(label(lang, Key::AddDevice)),
        ];
    }

    let blocked = menu.hint.is_some_and(SendHint::blocks);
    let device = |device: &SendDevice| SendRow::Device {
        id: device.id.as_str().to_owned(),
        name: device.name.as_str().to_owned(),
        offline: (!blocked && !device.online).then(|| label(lang, Key::DeviceOffline)),
        enabled: !blocked,
    };

    let mut rows = Vec::new();
    if let Some(hint) = menu.hint {
        let key = match hint {
            SendHint::Sensitive => Key::SendHintSensitive,
            SendHint::SensitiveOff => Key::SendHintSensitiveOff,
            SendHint::Protected => Key::SendHintProtected,
            SendHint::TooLarge => Key::SendHintTooLarge,
        };
        rows.extend([SendRow::Hint(label(lang, key)), SendRow::Separator]);
    }
    rows.extend(menu.devices.iter().map(device));
    if !blocked {
        rows.extend([
            SendRow::Separator,
            SendRow::AddDevice(label(lang, Key::AddDevice)),
        ]);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(hint: Option<SendHint>, devices: Vec<SendDevice>) -> SendMenu {
        SendMenu { hint, devices }
    }

    fn device_row(name: &str, offline: Option<&'static str>, enabled: bool) -> SendRow {
        SendRow::Device {
            id: SendDevice::fixture(name, true).id.as_str().to_owned(),
            name: name.to_owned(),
            offline,
            enabled,
        }
    }

    #[test]
    fn devices_come_before_add_device_and_offline_ones_stay_enabled() {
        let menu = menu(
            None,
            vec![
                SendDevice::fixture("A", true),
                SendDevice::fixture("B", false),
            ],
        );

        assert_eq!(
            rows(&menu, Language::ItIT),
            [
                device_row("A", None, true),
                device_row("B", Some("— non in linea"), true),
                SendRow::Separator,
                SendRow::AddDevice("Aggiungi dispositivo…"),
            ]
        );
    }

    #[test]
    fn a_card_that_cannot_leave_disables_every_device() {
        for (hint, text) in [
            (
                SendHint::SensitiveOff,
                "Per inviarla attiva \"Consenti contenuti sensibili\" in Preferenze → Dispositivi.",
            ),
            (
                SendHint::Protected,
                "Card protetta: viene da un gestore di password o da un'app esclusa.",
            ),
            (
                SendHint::TooLarge,
                "Testo troppo lungo da inviare (massimo 256 KB)",
            ),
        ] {
            let menu = menu(Some(hint), vec![SendDevice::fixture("A", false)]);

            assert_eq!(
                rows(&menu, Language::ItIT),
                [
                    SendRow::Hint(text),
                    SendRow::Separator,
                    device_row("A", None, false),
                ]
            );
        }
    }

    #[test]
    fn an_allowed_sensitive_card_warns_above_devices_that_can_be_picked() {
        let menu = menu(
            Some(SendHint::Sensitive),
            vec![SendDevice::fixture("A", true)],
        );

        assert_eq!(
            rows(&menu, Language::ItIT),
            [
                SendRow::Hint(
                    "Card riservata: sembra contenere una chiave, un token o un link di accesso."
                ),
                SendRow::Separator,
                device_row("A", None, true),
                SendRow::Separator,
                SendRow::AddDevice("Aggiungi dispositivo…"),
            ]
        );
    }

    #[test]
    fn without_devices_only_add_device_can_be_picked() {
        for hint in [None, Some(SendHint::SensitiveOff)] {
            assert_eq!(
                rows(&menu(hint, Vec::new()), Language::ItIT),
                [
                    SendRow::NoDevices("Nessun dispositivo abbinato"),
                    SendRow::Separator,
                    SendRow::AddDevice("Aggiungi dispositivo…"),
                ]
            );
        }
    }
}
