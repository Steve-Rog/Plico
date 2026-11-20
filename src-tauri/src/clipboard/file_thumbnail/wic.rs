//! HEIC / HEIF / AVIF thumbnails made by the system decoder (WIC, the Windows Imaging Component),
//! which has the codecs the `image` crate lacks.
//!
//! WIC decodes these files only with Store extensions: "HEIF Image Extensions" for the container,
//! plus "HEVC Video Extensions" for HEIC and "AV1 Video Extension" for AVIF. They are probed once
//! per launch; when one is missing the files keep their icon and it is logged once.
//!
//! The bytes come from the one open handle of the caller; WIC never opens the file. A file must
//! carry a still HEIF / AVIF `ftyp` brand and goes only to Microsoft's HEIF decoder (checked by
//! class id), so a JPEG, PNG or TIFF renamed `.heic` never reaches WIC's other decoders. Inside a
//! HEIF file the decoder still picks the codec of its image item, and WIC's metadata readers run.
//!
//! Those parsers run in Plico's process. When Plico runs elevated ("run as administrator") none
//! of this runs and the files keep their icon: a parser bug must not hand a copied file a
//! high-integrity process.

use std::sync::OnceLock;

use anyhow::{anyhow, bail, Context};
use image::metadata::Orientation;
use image::{DynamicImage, ImageFormat, RgbaImage};
use windows::core::{w, HRESULT};
use windows::Win32::Foundation::{REGDB_E_CLASSNOTREG, WINCODEC_ERR_COMPONENTNOTFOUND};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICHeifDecoder, CLSID_WICImagingFactory, GUID_ContainerFormatHeif,
    GUID_WICPixelFormat32bppBGRA, IWICBitmapDecoder, IWICBitmapFrameDecode, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, MFMediaType_Video, MFTEnumEx, MFVideoFormat_AV1, MFVideoFormat_HEVC,
    MFT_CATEGORY_VIDEO_DECODER, MFT_ENUM_FLAG_ALL, MFT_REGISTER_TYPE_INFO,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PROPVARIANT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Variant::{VT_UI1, VT_UI2};

use super::super::storage::THUMBNAIL_MAX;
use super::{CodecUnavailable, MAX_PIXELS};

/// HEIC from phones and cameras stays far below; a bigger file is not read.
pub(super) const MAX_SOURCE_BYTES: u64 = 64 * 1024 * 1024;

/// `ftyp` major brands of still HEVC images. Image sequences (`msf1`, `hevc`, `hevx`, `avis`)
/// are not accepted: they keep the file icon.
const HEVC_BRANDS: &[&[u8; 4]] = &[b"heic", b"heix"];

/// Generic still-HEIF major brands: AVIF when a compatible brand says so, else any codec.
const GENERIC_BRANDS: &[&[u8; 4]] = &[b"mif1", b"mif2"];

/// Media Foundation's "no suitable decoder" result, which the HEIF decoder may pass on when a
/// video codec is missing.
const MF_E_TOPO_CODEC_NOT_FOUND: HRESULT = HRESULT(0xC00D_5212_u32 as i32);

/// The video codec a HEIF file needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    Hevc,
    Av1,
    /// A generic HEIF (`.heif`, brand `mif1`): the container says nothing of its codec, so only
    /// the HEIF decoder is required up front; a missing codec shows when that file is decoded.
    Any,
}

impl Family {
    /// The family a file with the lowercase `extension` is expected to be.
    fn of_extension(extension: &str) -> Self {
        match extension {
            "avif" => Self::Av1,
            "heif" => Self::Any,
            _ => Self::Hevc,
        }
    }
}

/// What this launch can decode, probed once.
#[derive(Clone, Copy, Debug)]
struct Codecs {
    /// Plico runs elevated: nothing is decoded.
    elevated: bool,
    /// Microsoft's HEIF decoder ("HEIF Image Extensions").
    heif: bool,
    /// A Media Foundation HEVC decoder ("HEVC Video Extensions" or the GPU's).
    hevc: bool,
    /// A Media Foundation AV1 decoder ("AV1 Video Extension" or the GPU's).
    av1: bool,
}

impl Codecs {
    fn decodes(self, family: Family) -> bool {
        let codec = match family {
            Family::Hevc => self.hevc,
            Family::Av1 => self.av1,
            Family::Any => true,
        };

        !self.elevated && self.heif && codec
    }
}

/// Whether WIC can decode files with the lowercase `extension` (`heic`, `heif` or `avif`) on this
/// PC. Blocking the first time: the probe joins a short-lived thread ([`super::warm_up`] runs it
/// at startup).
pub(super) fn available(extension: &str) -> bool {
    codecs().decodes(Family::of_extension(extension))
}

/// The codecs of this launch, probed once on a thread of its own so the caller's COM apartment is
/// never touched; what is missing is logged once.
fn codecs() -> Codecs {
    static CODECS: OnceLock<Codecs> = OnceLock::new();

    *CODECS.get_or_init(|| {
        let elevated = crate::admin::is_running_as_admin();
        if elevated {
            log::info!(
                "file thumbnail: Plico runs elevated; HEIC / AVIF files keep their icon (the \
                 system decoders are not run in an elevated process)"
            );
            return Codecs {
                elevated,
                heif: false,
                hevc: false,
                av1: false,
            };
        }

        let probe = std::thread::Builder::new()
            .name("wic-probe".into())
            .spawn(|| {
                let _com = ComScope::enter();
                // Calls of their own, so every COM object is released before COM is left.
                let heif = creates_heif_decoder();
                let hevc = has_video_decoder(MFVideoFormat_HEVC);
                let av1 = has_video_decoder(MFVideoFormat_AV1);
                (heif, hevc, av1)
            });
        let (heif, hevc, av1) = probe
            .ok()
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default();
        let codecs = Codecs {
            elevated,
            heif,
            hevc,
            av1,
        };
        if !codecs.decodes(Family::Hevc) || !codecs.decodes(Family::Av1) {
            log::info!(
                "file thumbnail: system decoders {codecs:?}; files without one keep their icon \
                 (Store: HEIF Image Extensions, HEVC Video Extensions, AV1 Video Extension)"
            );
        }
        codecs
    })
}

/// Whether WIC creates Microsoft's HEIF decoder; COM must be joined on this thread.
fn creates_heif_decoder() -> bool {
    factory().and_then(|factory| heif_decoder(&factory)).is_ok()
}

/// Whether Media Foundation has a decoder for the video `subtype`; COM must be joined on this
/// thread.
fn has_video_decoder(subtype: windows::core::GUID) -> bool {
    let input = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: subtype,
    };
    let mut activates: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    // SAFETY: MF fills an array of `count` activation objects allocated with CoTaskMemAlloc; each
    // is released by reading it out once, then the array is freed.
    unsafe {
        let found = MFTEnumEx(
            MFT_CATEGORY_VIDEO_DECODER,
            MFT_ENUM_FLAG_ALL,
            Some(&input),
            None,
            &mut activates,
            &mut count,
        );
        if activates.is_null() {
            return false;
        }
        for index in 0..count as usize {
            drop(std::ptr::read(activates.add(index)));
        }
        CoTaskMemFree(Some(activates.cast_const().cast()));

        found.is_ok() && count > 0
    }
}

/// A new HEIF decoder, refused unless it is Microsoft's: another codec pack registered for the
/// HEIF container could otherwise be picked.
fn heif_decoder(factory: &IWICImagingFactory) -> windows::core::Result<IWICBitmapDecoder> {
    // SAFETY: plain factory and getter calls; every object is released on drop.
    unsafe {
        let decoder = factory.CreateDecoder(&GUID_ContainerFormatHeif, std::ptr::null())?;
        if decoder.GetDecoderInfo()?.GetCLSID()? != CLSID_WICHeifDecoder {
            return Err(windows::core::Error::from(WINCODEC_ERR_COMPONENTNOTFOUND));
        }
        Ok(decoder)
    }
}

/// COM joined for the current thread and left on drop when this call joined it; a thread already
/// in another apartment keeps it (WIC works there too) and is not left.
struct ComScope {
    joined: bool,
}

impl ComScope {
    fn enter() -> Self {
        // SAFETY: balanced by `CoUninitialize` in `drop` when it succeeds (S_OK or S_FALSE).
        let joined = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();

        Self { joined }
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.joined {
            // SAFETY: matches the successful `CoInitializeEx` of `enter` on this thread; every COM
            // object of the call is released before the scope drops.
            unsafe { CoUninitialize() };
        }
    }
}

/// A new imaging factory; nothing is kept across calls.
fn factory() -> windows::core::Result<IWICImagingFactory> {
    // SAFETY: COM is joined by the caller; the factory is released on drop.
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Thumbnail of `bytes` (a still HEIF or AVIF file, the lowercase `extension` says which codec it
/// is expected to need): longest side at most [`THUMBNAIL_MAX`], orientation applied, encoded
/// PNG. A missing codec gives a [`CodecUnavailable`] error.
pub(super) fn thumbnail(bytes: &[u8], extension: &str) -> anyhow::Result<Vec<u8>> {
    if !available(extension) {
        return Err(CodecUnavailable.into());
    }
    // The brand decides the codec when the extension and the content disagree.
    let Some(family) = brand_family(bytes) else {
        bail!("not a still HEIF or AVIF image");
    };
    if !codecs().decodes(family) {
        return Err(CodecUnavailable.into());
    }

    let decoded = decode_in_com(bytes)?;

    encode_png(decoded)
}

/// [`decode`] inside a COM scope. Its errors are turned into plain text before the scope ends: a
/// `windows::core::Error` may hold a COM error object, which must not outlive COM.
fn decode_in_com(bytes: &[u8]) -> anyhow::Result<Decoded> {
    let _com = ComScope::enter();
    let result = decode(bytes);

    match result {
        Ok(decoded) => Ok(decoded),
        Err(err) if is_codec_missing(&err) => Err(CodecUnavailable.into()),
        Err(err) => Err(anyhow!("failed to decode image: {err:#}")),
    }
}

/// A decoded, scaled first frame: BGRA pixels and the orientation still to apply.
struct Decoded {
    width: u32,
    height: u32,
    bgra: Vec<u8>,
    orientation: Orientation,
}

/// Decodes the first frame through Microsoft's HEIF decoder only, scaled to fit
/// [`THUMBNAIL_MAX`] (never up). Every COM object is released before it returns.
fn decode(bytes: &[u8]) -> anyhow::Result<Decoded> {
    let factory = factory()?;
    // SAFETY (every WIC call below): calls on valid interfaces with buffers sized as WIC asks.
    // The stream reads `bytes` without copying: they outlive every object made here, and WIC
    // decoders are synchronous, so nothing reads the stream after the last object is released.
    unsafe {
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder = heif_decoder(&factory)?;
        decoder.Initialize(&stream, WICDecodeMetadataCacheOnDemand)?;
        if decoder.GetFrameCount()? == 0 {
            bail!("image has no frames");
        }
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        if width == 0 || height == 0 {
            bail!("image size unknown");
        }
        if u64::from(width) * u64::from(height) > MAX_PIXELS {
            bail!("image too large to decode ({width} x {height})");
        }
        let orientation = orientation(&frame);

        let (width, height) = fit(width, height, THUMBNAIL_MAX);
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&frame, width, height, WICBitmapInterpolationModeFant)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let stride = width * 4;
        let mut bgra = vec![0u8; stride as usize * height as usize];
        converter.CopyPixels(std::ptr::null(), stride, &mut bgra)?;

        Ok(Decoded {
            width,
            height,
            bgra,
            orientation,
        })
    }
}

/// The decoded frame turned by its orientation and encoded PNG, RGB when fully opaque.
fn encode_png(decoded: Decoded) -> anyhow::Result<Vec<u8>> {
    let Decoded {
        width,
        height,
        mut bgra,
        orientation,
    } = decoded;
    let opaque = bgra.chunks_exact(4).all(|pixel| pixel[3] == 255);
    for pixel in bgra.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let image = RgbaImage::from_raw(width, height, bgra).context("failed to decode image")?;
    let mut image = DynamicImage::ImageRgba8(image);
    image.apply_orientation(orientation);
    if opaque {
        image = DynamicImage::ImageRgb8(image.into_rgb8());
    }
    let mut out = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut out, ImageFormat::Png)
        .context("failed to encode thumbnail")?;

    Ok(out.into_inner())
}

/// The orientation still to apply to `frame`, from the HEIF decoder's own property. The decoder
/// already applies the file's rotation and mirror (`irot` / `imir`) and then reports 1; the
/// EXIF tag is not read, as it describes the stored pixels and would turn the image twice.
fn orientation(frame: &IWICBitmapFrameDecode) -> Orientation {
    // SAFETY: a plain getter; the reader is released on drop.
    let Ok(reader) = (unsafe { frame.GetMetadataQueryReader() }) else {
        return Orientation::NoTransforms;
    };
    let mut value = PROPVARIANT::default();
    // SAFETY: `value` is a valid PROPVARIANT, cleared below whatever its type.
    let found =
        unsafe { reader.GetMetadataByName(w!("/heifProps/{ushort=1}"), &mut value) }.is_ok();
    // SAFETY: the variant tag and the field read match.
    let number = unsafe {
        let inner = &value.Anonymous.Anonymous;
        match inner.vt {
            VT_UI1 if found => Some(inner.Anonymous.bVal),
            VT_UI2 if found => u8::try_from(inner.Anonymous.uiVal).ok(),
            _ => None,
        }
    };
    // SAFETY: frees whatever the reader put in `value`.
    unsafe { PropVariantClear(&mut value) }.ok();

    number
        .and_then(Orientation::from_exif)
        .unwrap_or(Orientation::NoTransforms)
}

/// Whether `err` means a decoder or codec is not installed (rather than a broken file).
fn is_codec_missing(err: &anyhow::Error) -> bool {
    let Some(code) = err
        .downcast_ref::<windows::core::Error>()
        .map(windows::core::Error::code)
    else {
        return false;
    };

    [
        WINCODEC_ERR_COMPONENTNOTFOUND,
        REGDB_E_CLASSNOTREG,
        MF_E_TOPO_CODEC_NOT_FOUND,
    ]
    .contains(&code)
}

/// The codec family of a still HEIF / AVIF file by its leading `ftyp` box; `None` for anything
/// else, image sequences included.
fn brand_family(bytes: &[u8]) -> Option<Family> {
    let size = u32::from_be_bytes(bytes.get(0..4)?.try_into().ok()?);
    if bytes.get(4..8)? != b"ftyp" || size < 16 || size as usize > bytes.len() {
        return None;
    }
    let major: &[u8; 4] = bytes.get(8..12)?.try_into().ok()?;
    if major == b"avif" {
        return Some(Family::Av1);
    }
    if HEVC_BRANDS.contains(&major) {
        return Some(Family::Hevc);
    }
    if !GENERIC_BRANDS.contains(&major) {
        return None;
    }
    // Compatible brands follow the major brand and its 4-byte minor version.
    let avif = bytes[16..size as usize]
        .chunks_exact(4)
        .any(|brand| brand == b"avif");

    Some(if avif { Family::Av1 } else { Family::Any })
}

/// `width` x `height` scaled so the longest side is at most `max`, never up, each side at least 1.
fn fit(width: u32, height: u32, max: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= max {
        return (width, height);
    }
    let scale = |side: u32| {
        let scaled =
            (u64::from(side) * u64::from(max) + u64::from(longest) / 2) / u64::from(longest);

        u32::try_from(scaled).unwrap_or(max).clamp(1, max)
    };

    (scale(width), scale(height))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn ftyp(brand: &[u8; 4]) -> Vec<u8> {
        let mut bytes = 24u32.to_be_bytes().to_vec();
        bytes.extend_from_slice(b"ftyp");
        bytes.extend_from_slice(brand);
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes.extend_from_slice(b"mif1");
        bytes.extend_from_slice(brand);
        bytes
    }

    /// An uncompressed HEIF (brand `mif1`) of `width` x `height` written by WIC's HEIF encoder:
    /// left half red, right half blue, with the EXIF `orientation` when given. Uncompressed, so
    /// no HEVC encoder is needed; `None` when this PC has no HEIF encoder (e.g. a CI runner).
    pub(in super::super) fn heif_fixture(
        width: u32,
        height: u32,
        orientation: Option<u16>,
    ) -> Option<Vec<u8>> {
        use windows::Win32::Graphics::Imaging::{
            GUID_WICPixelFormat24bppBGR, WICBitmapEncoderNoCache,
        };
        use windows::Win32::System::Com::StructuredStorage::PROPBAG2;
        use windows::Win32::System::Com::STREAM_SEEK_SET;
        use windows::Win32::System::Variant::VARIANT;
        use windows::Win32::UI::Shell::SHCreateMemStream;

        /// `WICHeifCompressionNone` of the `HeifCompressionMethod` encoder option.
        const HEIF_COMPRESSION_NONE: u8 = 1;

        let _com = ComScope::enter();
        let mut bgr = Vec::with_capacity(width as usize * height as usize * 3);
        for _ in 0..height {
            for x in 0..width {
                let pixel = if x < width / 2 {
                    [0, 0, 255]
                } else {
                    [255, 0, 0]
                };
                bgr.extend_from_slice(&pixel);
            }
        }

        // SAFETY: test-only WIC calls on valid interfaces, buffers sized as WIC asks; `name`
        // outlives the property bag write.
        let written: windows::core::Result<_> = unsafe {
            (|| {
                let factory = factory()?;
                let stream =
                    SHCreateMemStream(None).ok_or_else(windows::core::Error::from_win32)?;
                let encoder = factory.CreateEncoder(&GUID_ContainerFormatHeif, std::ptr::null())?;
                encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
                let (mut frame, mut options) = (None, None);
                encoder.CreateNewFrame(&mut frame, &mut options)?;
                let frame = frame.ok_or_else(windows::core::Error::from_win32)?;
                if let Some(bag) = &options {
                    let mut name: Vec<u16> = "HeifCompressionMethod\0".encode_utf16().collect();
                    let prop = PROPBAG2 {
                        pstrName: windows::core::PWSTR(name.as_mut_ptr()),
                        ..Default::default()
                    };
                    let mut value = VARIANT::default();
                    (*value.Anonymous.Anonymous).vt = VT_UI1;
                    (*value.Anonymous.Anonymous).Anonymous.bVal = HEIF_COMPRESSION_NONE;
                    bag.Write(1, &prop, &value)?;
                }
                frame.Initialize(options.as_ref())?;
                frame.SetSize(width, height)?;
                if let Some(orientation) = orientation {
                    let mut value = PROPVARIANT::default();
                    (*value.Anonymous.Anonymous).vt = VT_UI2;
                    (*value.Anonymous.Anonymous).Anonymous.uiVal = orientation;
                    frame
                        .GetMetadataQueryWriter()?
                        .SetMetadataByName(w!("System.Photo.Orientation"), &value)?;
                }
                let bitmap = factory.CreateBitmapFromMemory(
                    width,
                    height,
                    &GUID_WICPixelFormat24bppBGR,
                    width * 3,
                    &bgr,
                )?;
                frame.WriteSource(&bitmap, std::ptr::null())?;
                frame.Commit()?;
                encoder.Commit()?;

                stream.Seek(0, STREAM_SEEK_SET, None)?;
                let mut out = Vec::new();
                let mut chunk = vec![0u8; 64 * 1024];
                loop {
                    let mut read = 0u32;
                    stream
                        .Read(
                            chunk.as_mut_ptr().cast(),
                            chunk.len() as u32,
                            Some(&mut read),
                        )
                        .ok()?;
                    if read == 0 {
                        break;
                    }
                    out.extend_from_slice(&chunk[..read as usize]);
                }
                Ok(out)
            })()
        };

        written
            .map_err(|err| eprintln!("WIC cannot write HEIF here: {err}"))
            .ok()
    }

    #[test]
    fn heif_becomes_a_png_thumbnail_when_wic_can_write_it() {
        let Some(bytes) = heif_fixture(1200, 600, None) else {
            return;
        };
        assert_eq!(brand_family(&bytes), Some(Family::Any));

        let png = thumbnail(&bytes, "heif").unwrap();
        let thumb = image::load_from_memory_with_format(&png, ImageFormat::Png)
            .unwrap()
            .into_rgb8();
        assert_eq!(thumb.dimensions(), (300, 150));
        let left = thumb.get_pixel(10, 75);
        let right = thumb.get_pixel(290, 75);
        assert!(left[0] > 200 && left[2] < 60, "left is red: {left:?}");
        assert!(right[2] > 200 && right[0] < 60, "right is blue: {right:?}");
    }

    #[test]
    fn heif_orientation_is_applied_once() {
        let Some(bytes) = heif_fixture(400, 200, Some(6)) else {
            return;
        };

        let png = thumbnail(&bytes, "heif").unwrap();
        let thumb = image::load_from_memory_with_format(&png, ImageFormat::Png)
            .unwrap()
            .into_rgb8();
        // Orientation 6 turns the image 90 degrees clockwise: the red left half ends on top.
        assert_eq!(thumb.dimensions(), (150, 300));
        let top = thumb.get_pixel(75, 10);
        let bottom = thumb.get_pixel(75, 290);
        assert!(top[0] > 200 && top[2] < 60, "top is red: {top:?}");
        assert!(
            bottom[2] > 200 && bottom[0] < 60,
            "bottom is blue: {bottom:?}"
        );
    }

    #[test]
    fn only_still_heif_and_avif_brands_are_accepted() {
        assert_eq!(brand_family(&ftyp(b"heic")), Some(Family::Hevc));
        assert_eq!(brand_family(&ftyp(b"heix")), Some(Family::Hevc));
        // Layered and scalable HEVC brands are left to the icon.
        assert_eq!(brand_family(&ftyp(b"heim")), None);
        assert_eq!(brand_family(&ftyp(b"heis")), None);
        assert_eq!(brand_family(&ftyp(b"mif1")), Some(Family::Any));
        let mut generic_avif = ftyp(b"mif1");
        generic_avif[20..24].copy_from_slice(b"avif");
        assert_eq!(brand_family(&generic_avif), Some(Family::Av1));
        assert_eq!(brand_family(&ftyp(b"avif")), Some(Family::Av1));
        for sequence in [b"msf1", b"hevc", b"hevx", b"avis"] {
            assert_eq!(brand_family(&ftyp(sequence)), None);
        }
        assert_eq!(brand_family(&ftyp(b"isom")), None);
        assert_eq!(brand_family(b"\xff\xd8\xff\xe0 JPEG"), None);
        assert_eq!(brand_family(b""), None);
    }

    #[test]
    fn a_truncated_or_lying_ftyp_box_is_refused() {
        let mut short = ftyp(b"heic");
        short.truncate(20);
        assert_eq!(brand_family(&short), None, "box size past the end");

        let mut tiny = ftyp(b"heic");
        tiny[..4].copy_from_slice(&8u32.to_be_bytes());
        assert_eq!(brand_family(&tiny), None, "box too small for a brand");
    }

    #[test]
    fn fit_scales_down_only() {
        assert_eq!(fit(1200, 600, 300), (300, 150));
        assert_eq!(fit(600, 1200, 300), (150, 300));
        assert_eq!(fit(200, 100, 300), (200, 100));
        assert_eq!(fit(300, 300, 300), (300, 300));
        assert_eq!(fit(100_000, 1, 300), (300, 1));
        assert_eq!(fit(4032, 3024, 300), (300, 225));
    }

    #[test]
    fn the_probe_finds_what_this_pc_has() {
        // Not asserted: CI runners and PCs differ. It must not hang or panic, and agree with
        // \`available\`.
        let codecs = codecs();
        assert_eq!(available("heic"), codecs.decodes(Family::Hevc));
        assert_eq!(available("avif"), codecs.decodes(Family::Av1));
        eprintln!("system decoders here: {codecs:?}");
    }

    #[test]
    fn codecs_need_the_container_and_the_video_codec() {
        let all = Codecs {
            elevated: false,
            heif: true,
            hevc: true,
            av1: true,
        };
        assert!(all.decodes(Family::Hevc) && all.decodes(Family::Av1));
        let no_av1 = Codecs { av1: false, ..all };
        assert!(no_av1.decodes(Family::Hevc) && !no_av1.decodes(Family::Av1));
        let no_video = Codecs {
            hevc: false,
            av1: false,
            ..all
        };
        assert!(no_video.decodes(Family::Any) && !no_video.decodes(Family::Hevc));
        let no_heif = Codecs { heif: false, ..all };
        assert!(!no_heif.decodes(Family::Hevc) && !no_heif.decodes(Family::Any));
        let elevated = Codecs {
            elevated: true,
            ..all
        };
        assert!(!elevated.decodes(Family::Hevc) && !elevated.decodes(Family::Av1));
    }

    #[test]
    fn codec_errors_are_told_from_broken_files() {
        let wic = |code: HRESULT| anyhow::Error::from(windows::core::Error::from(code));
        assert!(is_codec_missing(&wic(WINCODEC_ERR_COMPONENTNOTFOUND)));
        assert!(is_codec_missing(&wic(MF_E_TOPO_CODEC_NOT_FOUND)));
        // WINCODEC_ERR_BADHEADER: a broken file, not a missing codec.
        assert!(!is_codec_missing(&wic(HRESULT(0x8898_2F61_u32 as i32))));
        assert!(!is_codec_missing(&anyhow::anyhow!("image has no frames")));
    }

    #[test]
    fn broken_and_other_formats_are_refused() {
        assert!(thumbnail(b"not an image", "heic").is_err());
        assert!(thumbnail(&[0u8; 64], "avif").is_err());
        assert!(
            thumbnail(&ftyp(b"heic"), "heic").is_err(),
            "a brand with no image"
        );

        // A real JPEG renamed to .heic does not reach WIC's JPEG decoder.
        let mut jpeg = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(20, 20, image::Rgb([1, 2, 3]))
            .write_to(&mut jpeg, ImageFormat::Jpeg)
            .unwrap();
        assert!(thumbnail(jpeg.get_ref(), "heic").is_err());
    }
}
