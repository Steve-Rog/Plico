//! Keeps macOS's own text in Plico's language.
//!
//! AppKit picks the language of the UI it draws (open panels, the items it adds to the menu bar)
//! once, at launch, from the app's `AppleLanguages` default. Plico writes its language there, in
//! its own defaults domain only, so after a restart the whole app speaks one language. This also
//! replaces a per-app language picked in System Settings → Language & Region: Plico's own setting
//! is the one source of truth.
//!
//! The app-domain value also hides the Mac's language from the usual locale APIs, so
//! [`mac_language`] reads it from the global domain.

use objc2::rc::autoreleasepool;
use objc2_foundation::{ns_string, NSArray, NSBundle, NSString, NSUserDefaults};

use crate::settings::Language;

/// The localization name in `Info.plist` (`CFBundleLocalizations`) for a language.
fn localization(lang: Language) -> &'static str {
    match lang {
        Language::ItIT => "it",
        Language::EnUS => "en",
        Language::ZhCN => "zh-Hans",
    }
}

/// Whether macOS's own text in this process is in another language than `lang`: a restart
/// would align it.
pub fn needs_restart(lang: Language) -> bool {
    autoreleasepool(|_| {
        let running = NSBundle::mainBundle()
            .preferredLocalizations()
            .firstObject();
        running.is_some_and(|running| running.to_string() != localization(lang))
    })
}

/// Writes `lang` as Plico's `AppleLanguages`, used from the next launch. Does nothing when it is
/// already there.
pub fn sync(lang: Language) {
    autoreleasepool(|_| {
        let defaults = NSUserDefaults::standardUserDefaults();
        let key = ns_string!("AppleLanguages");
        let wanted = NSString::from_str(localization(lang));

        let already = defaults.stringArrayForKey(key).is_some_and(|languages| {
            languages.count() == 1 && languages.objectAtIndex(0).isEqualToString(&wanted)
        });
        if already {
            return;
        }

        let languages = NSArray::from_retained_slice(&[wanted]);
        // SAFETY: an NSArray of NSString is a valid property-list value for a defaults key.
        unsafe { defaults.setObject_forKey(Some(&languages), key) };
    });
}

/// The Mac's preferred language (first of the global `AppleLanguages`), e.g. `it-IT`, ignoring
/// the value Plico keeps in its own domain.
pub fn mac_language() -> Option<String> {
    autoreleasepool(|_| {
        let global = NSUserDefaults::standardUserDefaults()
            .persistentDomainForName(ns_string!("NSGlobalDomain"))?;
        let languages = global.objectForKey(ns_string!("AppleLanguages"))?;
        let languages = languages.downcast::<NSArray>().ok()?;
        let first = languages.firstObject()?.downcast::<NSString>().ok()?;
        Some(first.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_a_bundle_localization() {
        assert_eq!(localization(Language::ItIT), "it");
        assert_eq!(localization(Language::EnUS), "en");
        assert_eq!(localization(Language::ZhCN), "zh-Hans");
    }

    #[test]
    fn mac_languages_map_to_plico_languages() {
        assert_eq!(Language::from_system_locale("it-IT"), Language::ItIT);
        assert_eq!(Language::from_system_locale("zh-Hans-CN"), Language::ZhCN);
        assert_eq!(Language::from_system_locale("de-DE"), Language::EnUS);
    }
}
