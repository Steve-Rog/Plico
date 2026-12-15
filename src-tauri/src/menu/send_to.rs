//! Rows of the "Send to" submenu, shared by the native menu and the Windows menu window.

use crate::i18n::clipboard_menu::{label, Key};
use crate::lan::{SendDevice, SendHint, SendMenu};
use crate::settings::Language;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SendRow {
    /// Why this card cannot be sent; never picked.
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
pub(super) fn rows(menu: &SendMenu, lang: Language) -> Vec<SendRow> {
    if menu.devices.is_empty() {
        return vec![
            SendRow::NoDevices(label(lang, Key::NoPairedDevices)),
            SendRow::Separator,
            SendRow::AddDevice(label(lang, Key::AddDevice)),
        ];
    }

    let device = |device: &SendDevice| SendRow::Device {
        id: device.id.as_str().to_owned(),
        name: device.name.as_str().to_owned(),
        offline: (menu.hint.is_none() && !device.online).then(|| label(lang, Key::DeviceOffline)),
        enabled: menu.hint.is_none(),
    };
    let devices = menu.devices.iter().map(device);

    match menu.hint {
        Some(hint) => {
            let key = match hint {
                SendHint::Sensitive => Key::SendHintSensitive,
                SendHint::TooLarge => Key::SendHintTooLarge,
            };
            [SendRow::Hint(label(lang, key)), SendRow::Separator]
                .into_iter()
                .chain(devices)
                .collect()
        }
        None => devices
            .chain([
                SendRow::Separator,
                SendRow::AddDevice(label(lang, Key::AddDevice)),
            ])
            .collect(),
    }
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
                SendHint::Sensitive,
                "Card riservata: Plico non invia password e dati sensibili.",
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
    fn without_devices_only_add_device_can_be_picked() {
        for hint in [None, Some(SendHint::Sensitive)] {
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
