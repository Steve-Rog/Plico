//! macOS engine: Vision `VNRecognizeTextRequest` (accurate level, language correction), on the
//! OCR worker thread. Everything stays on the device.

use std::panic::AssertUnwindSafe;

use anyhow::anyhow;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyClass, NSObjectProtocol};
use objc2::{sel, AllocAnyThread};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSLocale, NSString};
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
};

use super::Unavailable;
use crate::settings::Language;

/// `QOS_CLASS_UTILITY` from `<sys/qos.h>`: long-running work the user is not waiting for.
const QOS_CLASS_UTILITY: u32 = 0x11;

extern "C" {
    fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
}

/// Lowers the worker thread's priority: macOS runs it on efficiency cores when it can.
pub(super) fn prepare_worker_thread() {
    // SAFETY: plain libc call on the current thread with a valid QoS class.
    let status = unsafe { pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0) };
    if status != 0 {
        log::debug!("ocr: lowering the worker priority failed ({status})");
    }
}

/// Vision text recognition with the languages picked once for the app language.
pub(super) struct Engine {
    languages: Vec<String>,
}

impl Engine {
    /// Checks that Vision text recognition exists (macOS 10.15+) and picks the languages.
    pub(super) fn new(language: Language) -> Result<Self, Unavailable> {
        if AnyClass::get(c"VNRecognizeTextRequest").is_none() {
            return Err(Unavailable(
                "Vision text recognition needs macOS 10.15".to_owned(),
            ));
        }

        let supported = autoreleasepool(|_| supported_languages());
        let preferred = autoreleasepool(|_| {
            NSLocale::preferredLanguages()
                .iter()
                .map(|tag| tag.to_string())
                .collect::<Vec<_>>()
        });
        let languages = pick_languages(language, &preferred, &supported);
        log::info!("ocr: Vision languages {languages:?}");
        Ok(Self { languages })
    }

    /// Recognizes the text of one PNG; lines in Vision's reading order, one per line.
    pub(super) fn recognize(&self, png: &[u8]) -> anyhow::Result<String> {
        autoreleasepool(|_| {
            let request = VNRecognizeTextRequest::new();
            request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
            request.setUsesLanguageCorrection(true);
            if !self.languages.is_empty() {
                let tags: Vec<Retained<NSString>> = self
                    .languages
                    .iter()
                    .map(|tag| NSString::from_str(tag))
                    .collect();
                request.setRecognitionLanguages(&NSArray::from_retained_slice(&tags));
            }
            // Picks Latin or CJK models by itself (macOS 13+); older versions use the list.
            if request.respondsToSelector(sel!(setAutomaticallyDetectsLanguage:)) {
                request.setAutomaticallyDetectsLanguage(true);
            }

            let data = NSData::with_bytes(png);
            let options = NSDictionary::new();
            let handler = VNImageRequestHandler::initWithData_options(
                VNImageRequestHandler::alloc(),
                &data,
                &options,
            );
            let base: &VNRequest = &request;
            let requests = NSArray::from_slice(&[base]);
            // An Objective-C exception must not unwind into Rust (that aborts the app).
            objc2::exception::catch(AssertUnwindSafe(|| {
                handler.performRequests_error(&requests)
            }))
            .map_err(|_| anyhow!("Vision raised an exception"))?
            .map_err(|err| anyhow!("Vision failed: {}", err.localizedDescription()))?;

            let lines = request
                .results()
                .map(|observations| {
                    observations
                        .iter()
                        .filter_map(|observation| {
                            observation
                                .topCandidates(1)
                                .firstObject()
                                .map(|candidate| candidate.string().to_string())
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Ok(lines.join("\n"))
        })
    }
}

/// Languages Vision's accurate level supports on this Mac (empty when the call is missing,
/// before macOS 12: then the default list is used).
fn supported_languages() -> Vec<String> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    if !request.respondsToSelector(sel!(supportedRecognitionLanguagesAndReturnError:)) {
        return Vec::new();
    }
    // SAFETY: the selector exists (checked above) and takes only the error out-pointer.
    match unsafe { request.supportedRecognitionLanguagesAndReturnError() } {
        Ok(tags) => tags.iter().map(|tag| tag.to_string()).collect(),
        Err(err) => {
            log::debug!(
                "ocr: Vision supported languages failed: {}",
                err.localizedDescription()
            );
            Vec::new()
        }
    }
}

/// Vision tags for the app language, first in the list.
fn app_language_tags(language: Language) -> &'static [&'static str] {
    match language {
        Language::ItIT => &["it-IT"],
        Language::EnUS => &["en-US"],
        Language::ZhCN => &["zh-Hans", "zh-Hant"],
    }
}

/// Recognition languages in priority order: the app language, then the system's preferred
/// languages, then English; each mapped to a tag Vision supports (`it` → `it-IT`,
/// `zh-Hans-CN` → `zh-Hans`). Without a supported list (before macOS 12) only English.
fn pick_languages(language: Language, preferred: &[String], supported: &[String]) -> Vec<String> {
    let mut wanted: Vec<String> = app_language_tags(language)
        .iter()
        .map(|tag| (*tag).to_owned())
        .collect();
    wanted.extend(preferred.iter().cloned());
    wanted.push("en-US".to_owned());

    let mut picked: Vec<String> = Vec::new();
    for tag in wanted {
        let matched = if supported.is_empty() {
            Some(tag)
        } else {
            match_supported(&tag, supported)
        };
        if let Some(matched) = matched {
            if !picked.contains(&matched) {
                picked.push(matched);
            }
        }
    }
    if supported.is_empty() {
        // No list before macOS 12, where the first Vision versions only read English.
        picked.retain(|tag| tag == "en-US");
    }
    picked
}

/// The supported tag for a BCP 47 tag: exact match, then same language + script (`zh-Hans-CN`),
/// then same language (`it` / `it-CH` → `it-IT`).
fn match_supported(tag: &str, supported: &[String]) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    if let Some(found) = supported.iter().find(|s| s.eq_ignore_ascii_case(tag)) {
        return Some(found.clone());
    }
    if let Some(found) = supported
        .iter()
        .find(|s| s.contains('-') && lower.starts_with(&format!("{}-", s.to_ascii_lowercase())))
    {
        return Some(found.clone());
    }
    let primary = lower.split(['-', '_']).next()?;
    if primary == "zh" {
        // A bare `zh` or `zh-CN` means Simplified Chinese, `zh-TW` / `zh-HK` Traditional.
        let script = if lower.contains("tw") || lower.contains("hk") || lower.contains("hant") {
            "zh-Hant"
        } else {
            "zh-Hans"
        };
        return supported.iter().find(|s| s.as_str() == script).cloned();
    }
    supported
        .iter()
        .find(|s| s.to_ascii_lowercase().split('-').next() == Some(primary))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    const SUPPORTED: &[&str] = &[
        "en-US", "fr-FR", "it-IT", "de-DE", "es-ES", "pt-BR", "zh-Hans", "zh-Hant", "ja-JP",
    ];

    #[test]
    fn app_language_comes_first_then_system_then_english() {
        let picked = pick_languages(Language::ItIT, &tags(&["de-CH", "en-GB"]), &tags(SUPPORTED));
        assert_eq!(picked, tags(&["it-IT", "de-DE", "en-US"]));
    }

    #[test]
    fn chinese_maps_scripts_and_regions() {
        let picked = pick_languages(
            Language::ZhCN,
            &tags(&["zh-Hans-CN", "zh-TW"]),
            &tags(SUPPORTED),
        );
        assert_eq!(picked, tags(&["zh-Hans", "zh-Hant", "en-US"]));
    }

    #[test]
    fn unsupported_system_languages_are_dropped() {
        let picked = pick_languages(Language::EnUS, &tags(&["fi-FI"]), &tags(SUPPORTED));
        assert_eq!(picked, tags(&["en-US"]));
    }

    /// Runs Vision on a real image or every PNG under a folder: `PLICO_OCR_PROBE=/path/shot.png
    /// cargo test --lib vision_reads_a_real_image -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs an image with text in PLICO_OCR_PROBE"]
    fn vision_reads_a_real_image() {
        let path = std::env::var("PLICO_OCR_PROBE").expect("PLICO_OCR_PROBE not set");
        let engine = Engine::new(Language::ItIT).expect("Vision available");
        let paths: Vec<std::path::PathBuf> = if std::path::Path::new(&path).is_dir() {
            walkdir::WalkDir::new(&path)
                .into_iter()
                .flatten()
                .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "png"))
                .map(|entry| entry.into_path())
                .collect()
        } else {
            vec![path.into()]
        };
        for path in paths {
            let started = std::time::Instant::now();
            match engine.recognize(&std::fs::read(&path).expect("read probe image")) {
                Ok(text) => println!("{} chars in {:?}", text.chars().count(), started.elapsed()),
                Err(err) => println!("failed in {:?}: {err:#}", started.elapsed()),
            }
        }
    }

    #[test]
    fn without_a_supported_list_only_english_stays() {
        let picked = pick_languages(Language::ItIT, &tags(&["fr-FR"]), &[]);
        assert_eq!(picked, tags(&["en-US"]));
    }
}
