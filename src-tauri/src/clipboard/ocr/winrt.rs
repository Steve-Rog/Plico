//! Windows engine: `Windows.Media.Ocr` (WinRT), on the OCR worker thread. Everything stays on the
//! device; recognition needs an installed language with OCR (most Windows 11 display languages
//! have it).

use anyhow::bail;
use windows::core::HSTRING;
use windows::Globalization::Language as WinLanguage;
use windows::Graphics::Imaging::{
    BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform,
    ColorManagementMode, ExifOrientationMode,
};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Storage::Streams::InMemoryRandomAccessStream;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};

use super::Unavailable;
use crate::settings::Language;

/// Same pixel bound as the files the worker hands over; checked again on the decoded size.
const MAX_PIXELS: u64 = 40_000_000;

/// Joins the multithreaded apartment (WinRT calls block on `.get()` here) and lowers this
/// thread's priority. The decoding and recognition themselves run on the system thread pool at
/// normal priority, so on Windows the worker's pauses are what keeps the backfill light.
pub(super) fn prepare_worker_thread() {
    // SAFETY: called once at the start of the worker thread, before any COM / WinRT call on it.
    if let Err(err) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) } {
        log::debug!("ocr: CoInitializeEx failed: {err}");
    }
    // SAFETY: the pseudo handle of the current thread is always valid.
    if let Err(err) = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) }
    {
        log::debug!("ocr: lowering the worker priority failed: {err}");
    }
}

/// One `OcrEngine` for the app language, or the user's profile languages.
pub(super) struct Engine {
    engine: OcrEngine,
}

impl Engine {
    /// The engine for the app language when Windows has OCR for it, else for the first of the
    /// user's profile languages that has it.
    pub(super) fn new(language: Language) -> Result<Self, Unavailable> {
        let tag = match language {
            Language::ItIT => "it-IT",
            Language::EnUS => "en-US",
            Language::ZhCN => "zh-Hans-CN",
        };
        let from_app_language = WinLanguage::CreateLanguage(&HSTRING::from(tag))
            .ok()
            .filter(|lang| OcrEngine::IsLanguageSupported(lang).unwrap_or(false))
            .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang).ok());
        let engine = match from_app_language {
            Some(engine) => engine,
            // A null engine comes back as an error with no useful message.
            None => OcrEngine::TryCreateFromUserProfileLanguages()
                .map_err(|_| Unavailable("no Windows OCR language installed".to_owned()))?,
        };
        if let Ok(lang) = engine
            .RecognizerLanguage()
            .and_then(|lang| lang.LanguageTag())
        {
            log::info!("ocr: Windows OCR language {lang}");
        }
        Ok(Self { engine })
    }

    /// Recognizes the text of one PNG, scaled down to the engine's largest size first; one line
    /// of text per line.
    pub(super) fn recognize(&self, png: &[u8]) -> anyhow::Result<String> {
        let stream = InMemoryRandomAccessStream::new()?;
        let buffer = CryptographicBuffer::CreateFromByteArray(png)?;
        stream.WriteAsync(&buffer)?.get()?;
        stream.Seek(0)?;
        let decoder = BitmapDecoder::CreateAsync(&stream)?.get()?;

        let (width, height) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
        if u64::from(width) * u64::from(height) > MAX_PIXELS {
            bail!("image too large ({width} x {height})");
        }
        let transform = BitmapTransform::new()?;
        let max = OcrEngine::MaxImageDimension()?;
        if let Some((scaled_width, scaled_height)) = scaled_size(width, height, max) {
            transform.SetScaledWidth(scaled_width)?;
            transform.SetScaledHeight(scaled_height)?;
            transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
        }
        let bitmap = decoder
            .GetSoftwareBitmapTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
                &transform,
                ExifOrientationMode::RespectExifOrientation,
                ColorManagementMode::DoNotColorManage,
            )?
            .get()?;

        let result = self.engine.RecognizeAsync(&bitmap)?.get()?;
        let mut lines = Vec::new();
        for line in result.Lines()? {
            lines.push(line.Text()?.to_string_lossy());
        }
        Ok(lines.join("\n"))
    }
}

/// The size to scale an image to so its longer side fits `max`; `None` when it already fits.
fn scaled_size(width: u32, height: u32, max: u32) -> Option<(u32, u32)> {
    let longest = width.max(height);
    if longest <= max || longest == 0 {
        return None;
    }
    let scale = f64::from(max) / f64::from(longest);
    let scaled = |side: u32| ((f64::from(side) * scale).round() as u32).clamp(1, max);
    Some((scaled(width), scaled(height)))
}

#[cfg(test)]
mod tests {
    use super::scaled_size;

    #[test]
    fn scaled_size_fits_the_longer_side() {
        assert_eq!(scaled_size(2000, 1000, 2600), None);
        assert_eq!(scaled_size(5200, 2600, 2600), Some((2600, 1300)));
        assert_eq!(scaled_size(1000, 10_400, 2600), Some((250, 2600)));
    }
}
