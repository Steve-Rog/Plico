//! Which Windows app a window belongs to, and what to call it.
//!
//! Two steps with different costs. The identity ([`from_window`]) is cheap and read in the
//! clipboard callback, before the payload: exclusions are checked on it. The name and the icon
//! ([`describe`]) go through the shell and are read later, on a blocking thread.
//!
//! An app's id is the absolute path of its exe. A packaged (Store) app and one installed by Squirrel
//! have their version in that path, so ids are compared through [`package_key`], never as they are.

#[cfg(target_os = "windows")]
pub(crate) use windows_api::{describe, from_window, AppIdentity};

#[cfg(any(target_os = "windows", test))]
use image::{imageops, ImageBuffer, Rgba, RgbaImage};

/// The folder that holds every packaged app, one subfolder per package version.
const PACKAGES_DIR: &str = "WindowsApps";
/// Length of the publisher hash that ends a package folder name.
const PUBLISHER_ID_LEN: usize = 13;
/// Stands for every version folder of a Squirrel app. No real folder can have this name, so the key
/// is never the path of another app.
const SQUIRREL_FOLDER_KEY: &str = "app-*";

/// Removes the version from the folder of an exe path that has it, so an app keeps its key when it
/// updates. Every other path is returned as it is. Two kinds of folder have a version:
///
/// - the package folder of a Store app, right after a `WindowsApps` one (its architecture goes too);
/// - the `app-<version>` folder of an app installed by Squirrel, which is not always under
///   `%LOCALAPPDATA%`.
///
/// The rest of the path stays, the folders before included: an app with the same name somewhere
/// else never gets the key of the real one.
pub(crate) fn package_key(path: &str) -> String {
    let Some((folders, file)) = path.rsplit_once('\\') else {
        return path.to_owned();
    };

    let mut in_packages_dir = false;
    let mut key = String::with_capacity(path.len());
    for folder in folders.split('\\') {
        let package = in_packages_dir
            .then(|| unversioned_package(folder))
            .flatten();
        in_packages_dir = folder.eq_ignore_ascii_case(PACKAGES_DIR);

        match package {
            Some(package) => key.push_str(&package),
            None if squirrel_version(folder).is_some() => key.push_str(SQUIRREL_FOLDER_KEY),
            None => key.push_str(folder),
        }
        key.push('\\');
    }
    key.push_str(file);

    key
}

/// The version of a Squirrel `app-<version>` folder, ordered close to how Squirrel picks the newest:
/// by number, then a pre-release before its release, then pre-release labels as text (Squirrel
/// compares their numbers, so `beta.10` before `beta.2` differs only between two pre-releases).
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SquirrelVersion<'a> {
    numbers: [u64; 4],
    is_release: bool,
    pre_release: &'a str,
}

/// The version of a folder called `app-<version>` as Squirrel writes it: 2 to 4 numbers, then maybe
/// a pre-release such as `-beta1` (some forks write `-beta.1`). `None` for any other folder; one
/// number alone can be a numbered copy, so it is not a version.
pub(crate) fn squirrel_version(folder: &str) -> Option<SquirrelVersion<'_>> {
    let (prefix, version) = folder.split_once('-')?;
    let (numbers, pre_release) = match version.split_once('-') {
        Some((numbers, pre_release)) => (numbers, Some(pre_release)),
        None => (version, None),
    };
    let is_label = |label: &str| {
        label.starts_with(|c: char| c.is_ascii_alphabetic())
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
    };
    let parts: Vec<&str> = numbers.split('.').collect();
    let is_version = prefix.eq_ignore_ascii_case("app")
        && (2..=4).contains(&parts.len())
        && parts.iter().copied().all(is_number)
        && pre_release.is_none_or(is_label);
    if !is_version {
        return None;
    }

    let mut parsed = [0; 4];
    for (number, part) in parsed.iter_mut().zip(parts) {
        // A number too long for u64 still names a version folder; it only sorts last.
        *number = part.parse().unwrap_or(u64::MAX);
    }

    Some(SquirrelVersion {
        numbers: parsed,
        is_release: pre_release.is_none(),
        pre_release: pre_release.unwrap_or_default(),
    })
}

fn is_number(part: &str) -> bool {
    !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())
}

/// `<name>_<a.b.c.d>_<arch>_<resource>_<publisher>` without version and architecture; `None` when
/// the folder name does not have that form. The resource is usually empty.
fn unversioned_package(folder: &str) -> Option<String> {
    let parts: Vec<&str> = folder.split('_').collect();
    let [name, version, arch, resource, publisher] = parts.try_into().ok()?;

    let is_word = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric());
    let is_package = !name.is_empty()
        && version.split('.').count() == 4
        && version.split('.').all(is_number)
        && is_word(arch)
        && publisher.len() == PUBLISHER_ID_LEN
        && is_word(publisher);

    is_package.then(|| format!("{name}_{resource}_{publisher}"))
}

/// The exe name without its extension, from a Windows path (also when running on macOS).
#[cfg(any(target_os = "windows", test))]
pub(crate) fn exe_name(id: &str) -> String {
    let file = id.rsplit(['\\', '/']).next().unwrap_or(id);
    let stem = match file.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => file,
    };

    if stem.is_empty() { id } else { stem }.to_owned()
}

/// Longest name shown; the rest is cut.
#[cfg(any(target_os = "windows", test))]
const MAX_NAME_CHARS: usize = 80;

/// Characters that are not seen, or that change the direction of the text around them: whoever makes
/// an exe writes its description, and could pass it off as another app.
#[cfg(any(target_os = "windows", test))]
fn is_invisible(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{00AD}' | '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
}

/// The first name that is not blank: the shell's, the exe's file description, the exe name.
///
/// The shell comes first because the file description of a packaged app can be the name of an
/// inner component.
#[cfg(any(target_os = "windows", test))]
fn choose_name(
    shell_name: Option<String>,
    file_description: impl FnOnce() -> Option<String>,
    id: &str,
) -> String {
    let readable = |name: String| {
        let name: String = name.chars().filter(|c| !is_invisible(*c)).collect();
        let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();

        (!name.is_empty()).then_some(name)
    };

    shell_name
        .and_then(readable)
        .or_else(|| file_description().and_then(readable))
        .unwrap_or_else(|| exe_name(id))
}

/// Alpha from which a pixel counts as part of the icon.
#[cfg(any(target_os = "windows", test))]
const VISIBLE_ALPHA: u8 = 16;
/// An icon that fills less than this share of its canvas (percent) is enlarged.
#[cfg(any(target_os = "windows", test))]
const FULL_ICON_PERCENT: u32 = 88;
/// Anything this small is not an icon to enlarge.
#[cfg(any(target_os = "windows", test))]
const MIN_ICON_PIXELS: u32 = 8;
/// Margin left on each side of an enlarged icon, as a share of the canvas.
#[cfg(any(target_os = "windows", test))]
const ICON_MARGIN: f32 = 0.04;

/// Width of the translucent frame the shell draws at the edge of the canvas around an icon that has
/// no big version, and its highest alpha (77 on Windows 11).
#[cfg(any(target_os = "windows", test))]
const SHELL_FRAME_WIDTH: u32 = 5;
#[cfg(any(target_os = "windows", test))]
const SHELL_FRAME_MAX_ALPHA: u8 = 96;

/// How many pixels from the edge belong to the shell's frame and the gap after it; 0 without one.
#[cfg(any(target_os = "windows", test))]
fn shell_frame_inset(icon: &RgbaImage) -> u32 {
    const GAP: u32 = 3;

    let (width, height) = icon.dimensions();
    let inset = SHELL_FRAME_WIDTH + GAP;
    if width.min(height) <= inset * 2 || icon.get_pixel(width / 2, 0).0[3] < VISIBLE_ALPHA {
        return 0;
    }
    let is_frame = icon.enumerate_pixels().all(|(x, y, pixel)| {
        let from_edge = x.min(y).min(width - 1 - x).min(height - 1 - y);
        let alpha = pixel.0[3];

        match from_edge {
            edge if edge < SHELL_FRAME_WIDTH => alpha <= SHELL_FRAME_MAX_ALPHA,
            edge if edge < inset => alpha < VISIBLE_ALPHA,
            _ => true,
        }
    });

    if is_frame {
        inset
    } else {
        0
    }
}

/// The box (x, y, width, height) of the visible pixels at least `inset` pixels from the edge;
/// `None` when there are none.
#[cfg(any(target_os = "windows", test))]
fn visible_box(icon: &RgbaImage, inset: u32) -> Option<(u32, u32, u32, u32)> {
    let columns = inset..icon.width().saturating_sub(inset);
    let rows = inset..icon.height().saturating_sub(inset);
    let mut bounds: Option<(u32, u32, u32, u32)> = None;
    for (x, y, pixel) in icon.enumerate_pixels() {
        if pixel.0[3] < VISIBLE_ALPHA || !columns.contains(&x) || !rows.contains(&y) {
            continue;
        }
        let (left, top, right, bottom) = bounds.unwrap_or((x, y, x, y));
        bounds = Some((left.min(x), top.min(y), right.max(x), bottom.max(y)));
    }

    bounds.map(|(left, top, right, bottom)| (left, top, right - left + 1, bottom - top + 1))
}

/// Enlarges an icon with wide empty margins: old exes have a small icon on a big canvas, usually in
/// the shell's frame, which is dropped. An icon that fills its canvas is returned as it is.
#[cfg(any(target_os = "windows", test))]
fn trim_margins(icon: RgbaImage, size: u32) -> RgbaImage {
    let Some((left, top, width, height)) = visible_box(&icon, shell_frame_inset(&icon)) else {
        return icon;
    };
    let longest = width.max(height);
    let canvas = icon.width().max(icon.height());
    if longest <= MIN_ICON_PIXELS || longest * 100 >= canvas * FULL_ICON_PERCENT {
        return icon;
    }

    let side = (longest as f32 / (1.0 - 2.0 * ICON_MARGIN)).round() as u32;
    let (offset_x, offset_y) = ((side - width) / 2, (side - height) / 2);

    // Scaled with premultiplied alpha: the color of transparent pixels must not bleed into the
    // edges. At half value, because the filter overshoots at sharp edges and `resize` cuts at 1:
    // cutting alpha but not the color would change the color.
    const HEADROOM: f32 = 0.5;
    let mut square: ImageBuffer<Rgba<f32>, Vec<f32>> = ImageBuffer::new(side, side);
    for y in 0..height {
        for x in 0..width {
            let [r, g, b, a] = icon
                .get_pixel(left + x, top + y)
                .0
                .map(|channel| f32::from(channel) / 255.0);
            square.put_pixel(
                offset_x + x,
                offset_y + y,
                Rgba([r * a, g * a, b * a, a].map(|channel| channel * HEADROOM)),
            );
        }
    }
    let scaled = imageops::resize(&square, size, size, imageops::FilterType::Lanczos3);

    RgbaImage::from_fn(size, size, |x, y| {
        let [r, g, b, a] = scaled.get_pixel(x, y).0;
        if a <= 0.0 {
            return Rgba([0; 4]);
        }
        let to_byte = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0).round() as u8;

        Rgba([
            to_byte(r / a),
            to_byte(g / a),
            to_byte(b / a),
            to_byte(a / HEADROOM),
        ])
    })
}

#[cfg(target_os = "windows")]
mod windows_api {
    use std::ffi::c_void;
    use std::path::Path;

    use image::RgbaImage;
    use windows::core::{w, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, BOOL, HANDLE, HWND, LPARAM, SIZE};
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
    };
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Shell::{
        IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY,
        SIIGBF_ICONONLY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetWindowThreadProcessId};

    use super::{choose_name, trim_margins, visible_box};
    use crate::clipboard::icon;
    use crate::core::com::ComApartment;

    /// The process that owns the top-level window of UWP apps; the app is in a child window.
    const FRAME_HOST: &str = "ApplicationFrameHost.exe";
    /// `APPLICATION_USER_MODEL_ID_MAX_LENGTH` is 130, terminator included.
    const AUMID_BUFFER: usize = 256;
    /// US English, Unicode and Windows-1252: tried after the languages the exe declares.
    const FALLBACK_TRANSLATIONS: [(u16, u16); 2] = [(0x0409, 0x04B0), (0x0409, 0x04E4)];

    #[derive(Debug, Clone)]
    pub(crate) struct AppIdentity {
        /// Absolute path of the exe.
        pub id: String,
        /// Application User Model ID; packaged apps only.
        pub aumid: Option<String>,
        /// Exe of the process that hosts the app's window, when it is not the app's own.
        pub host_id: Option<String>,
    }

    pub(crate) struct AppDescription {
        pub name: String,
        pub icon_png: Option<Vec<u8>>,
    }

    /// The app a top-level window belongs to. Fast enough for the clipboard callback.
    ///
    /// When the app behind a frame host window cannot be found, the host itself is returned.
    pub(crate) fn from_window(hwnd: HWND) -> Option<AppIdentity> {
        let pid = window_process(hwnd)?;
        let owner = process_identity(pid)?;
        let is_frame_host = Path::new(&owner.id)
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(FRAME_HOST));
        if !is_frame_host {
            return Some(owner);
        }

        match hosted_process(hwnd, pid).and_then(process_identity) {
            Some(app) => Some(AppIdentity {
                host_id: Some(owner.id),
                ..app
            }),
            None => Some(owner),
        }
    }

    fn window_process(hwnd: HWND) -> Option<u32> {
        let mut pid = 0;
        // SAFETY: `pid` outlives the call; an invalid window only leaves it at 0.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };

        (pid != 0).then_some(pid)
    }

    struct ChildSearch {
        host_pid: u32,
        found: Option<u32>,
    }

    /// The process of the first child window that does not belong to the host.
    fn hosted_process(hwnd: HWND, host_pid: u32) -> Option<u32> {
        unsafe extern "system" fn visit(child: HWND, search: LPARAM) -> BOOL {
            // SAFETY: `hosted_process` passes its own `ChildSearch`, alive during the enumeration.
            let search = unsafe { &mut *(search.0 as *mut ChildSearch) };
            search.found = window_process(child).filter(|pid| *pid != search.host_pid);

            search.found.is_none().into()
        }

        let mut search = ChildSearch {
            host_pid,
            found: None,
        };
        // SAFETY: the callback runs only during this call, on this thread.
        unsafe {
            EnumChildWindows(
                hwnd,
                Some(visit),
                LPARAM(&mut search as *mut ChildSearch as isize),
            )
        };

        search.found
    }

    /// Reads the exe path and the AUMID of a process; `host_id` is left to the caller.
    fn process_identity(pid: u32) -> Option<AppIdentity> {
        // Limited information is enough for both calls and needs no administrator rights.
        // SAFETY: plain call; the handle is closed below.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let id = exe_path(process);
        let aumid = id.as_ref().and_then(|_| process_aumid(process));
        // SAFETY: the handle was opened above and is not used again.
        let _ = unsafe { CloseHandle(process) };

        Some(AppIdentity {
            id: id?,
            aumid,
            host_id: None,
        })
    }

    fn exe_path(process: HANDLE) -> Option<String> {
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        // SAFETY: `len` is the size of `buffer`; both outlive the call.
        unsafe {
            QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut len,
            )
        }
        .ok()?;

        (len > 0).then(|| String::from_utf16_lossy(&buffer[..len as usize]))
    }

    fn process_aumid(process: HANDLE) -> Option<String> {
        let mut buffer = [0u16; AUMID_BUFFER];
        let mut len = buffer.len() as u32;
        // SAFETY: `len` is the size of `buffer`; both outlive the call.
        unsafe { GetApplicationUserModelId(process, &mut len, PWSTR(buffer.as_mut_ptr())) }.ok()?;

        // The length includes the terminator.
        let aumid = String::from_utf16_lossy(buffer.get(..(len as usize).checked_sub(1)?)?);
        (!aumid.is_empty()).then_some(aumid)
    }

    /// Reads the name and the icon of an app. Blocks on the shell and the disk.
    pub(crate) fn describe(id: &str, aumid: Option<&str>) -> AppDescription {
        // A thread already in another apartment can use these interfaces as it is.
        let _apartment = ComApartment::enter().ok();
        let packaged = aumid.and_then(|aumid| shell_item(&format!(r"shell:AppsFolder\{aumid}")));

        let name = choose_name(
            packaged.as_ref().and_then(shell_name),
            || file_description(id),
            id,
        );
        let icon = packaged
            .as_ref()
            .and_then(shell_icon)
            .or_else(|| shell_item(id).as_ref().and_then(shell_icon))
            .or_else(|| icon::read_icon(Path::new(id), icon::DEFAULT_ICON_PIXEL_SIZE))
            .filter(|icon| visible_box(icon, 0).is_some());

        AppDescription {
            name,
            icon_png: icon.and_then(|icon| {
                icon::encode_png(&trim_margins(icon, icon::DEFAULT_ICON_PIXEL_SIZE))
            }),
        }
    }

    fn shell_item(parsing_name: &str) -> Option<IShellItem> {
        // SAFETY: the string is null-terminated and outlives the call.
        unsafe { SHCreateItemFromParsingName(&HSTRING::from(parsing_name), None) }.ok()
    }

    fn shell_name(item: &IShellItem) -> Option<String> {
        // SAFETY: the returned string is copied, then freed once with its allocator.
        unsafe {
            let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
            let copy = name.to_string().ok();
            CoTaskMemFree(Some(name.as_ptr() as *const c_void));

            copy
        }
    }

    /// The icon without the colored plate of packaged apps; `None` when it is blank.
    fn shell_icon(item: &IShellItem) -> Option<RgbaImage> {
        use windows::core::ComInterface;

        let size = icon::DEFAULT_ICON_PIXEL_SIZE as i32;
        let factory: IShellItemImageFactory = item.cast().ok()?;
        // SAFETY: the bitmap is owned by this function and deleted once, below.
        let bitmap =
            unsafe { factory.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY) }.ok()?;
        let icon = bitmap_pixels(bitmap);
        // SAFETY: see above; the pixels were copied.
        unsafe { DeleteObject(bitmap) };

        icon.filter(|icon| visible_box(icon, 0).is_some())
    }

    /// Copies a bitmap as RGBA. The shell gives straight (not premultiplied) alpha.
    fn bitmap_pixels(bitmap: HBITMAP) -> Option<RgbaImage> {
        let mut info = BITMAP::default();
        // SAFETY: the size passed is the size of `info`.
        let read = unsafe {
            GetObjectW(
                bitmap,
                std::mem::size_of::<BITMAP>() as i32,
                Some(&mut info as *mut BITMAP as *mut c_void),
            )
        };
        let (width, height) = (
            u32::try_from(info.bmWidth).ok()?,
            info.bmHeight.unsigned_abs(),
        );
        if read == 0 || width == 0 || height == 0 {
            return None;
        }

        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: info.bmWidth,
                // Negative: rows from the top.
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        // SAFETY: `pixels` holds `height` rows of 32-bit pixels, the layout asked in `header`; the
        // screen device context is released right after.
        let rows = unsafe {
            let screen = GetDC(HWND::default());
            let rows = GetDIBits(
                screen,
                bitmap,
                0,
                height,
                Some(pixels.as_mut_ptr().cast()),
                &mut header,
                DIB_RGB_COLORS,
            );
            ReleaseDC(HWND::default(), screen);

            rows
        };
        if rows != height as i32 {
            return None;
        }

        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }

        RgbaImage::from_raw(width, height, pixels)
    }

    /// `FileDescription` from the version resource of an exe.
    fn file_description(id: &str) -> Option<String> {
        let path = HSTRING::from(id);
        // SAFETY: the path is null-terminated and outlives the calls; the buffer has the size the
        // first call returned.
        let block = unsafe {
            let size = GetFileVersionInfoSizeW(&path, None);
            if size == 0 {
                return None;
            }
            let mut block = vec![0u8; size as usize];
            GetFileVersionInfoW(&path, 0, size, block.as_mut_ptr().cast()).ok()?;

            block
        };

        let declared = version_value(&block, w!(r"\VarFileInfo\Translation"), 1)
            .unwrap_or_default()
            .chunks_exact(2)
            .map(|pair| (pair[0], pair[1]))
            .collect::<Vec<_>>();

        declared
            .into_iter()
            .chain(FALLBACK_TRANSLATIONS)
            .find_map(|(language, code_page)| {
                let key = HSTRING::from(format!(
                    r"\StringFileInfo\{language:04x}{code_page:04x}\FileDescription"
                ));
                let text = version_value(&block, PCWSTR(key.as_ptr()), 2)?;
                let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
                let text = String::from_utf16_lossy(&text[..end]);

                (!text.trim().is_empty()).then_some(text)
            })
    }

    /// Copies one value of a version resource as UTF-16 units. `unit` is the size in bytes of what
    /// the length counts: 1 for binary values, 2 for text.
    fn version_value(block: &[u8], key: PCWSTR, unit: usize) -> Option<Vec<u16>> {
        let mut value = std::ptr::null_mut();
        let mut len = 0u32;
        // SAFETY: the block comes from `GetFileVersionInfoW` and the key is null-terminated.
        let found = unsafe { VerQueryValueW(block.as_ptr().cast(), key, &mut value, &mut len) };
        if !found.as_bool() || value.is_null() {
            return None;
        }

        // The length is written by whoever made the exe: never read past the block.
        let start = (value as usize).checked_sub(block.as_ptr() as usize)?;
        let end = start.checked_add((len as usize).checked_mul(unit)?)?;
        let bytes = block.get(start..end.min(block.len()))?;

        Some(
            bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect(),
        )
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn describes_an_exe_by_its_file_description() {
            let description = describe(r"C:\Windows\explorer.exe", None);

            assert!(!description.name.is_empty());
            assert_ne!(description.name, "explorer");
            let png = description.icon_png.expect("Explorer has an icon");
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        }

        #[test]
        fn a_missing_exe_keeps_its_exe_name_and_has_no_crash() {
            let description = describe(r"C:\no\such\folder\Sample.exe", None);

            assert_eq!(description.name, "Sample");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEAMS: &str = r"C:\Program Files\WindowsApps\MSTeams_26334.1703.5459.7547_x64__8wekyb3d8bbwe\ms-teams.exe";
    const TEAMS_KEY: &str = r"C:\Program Files\WindowsApps\MSTeams__8wekyb3d8bbwe\ms-teams.exe";

    #[test]
    fn a_package_keeps_its_key_across_versions_and_architectures() {
        for path in [
            TEAMS,
            r"C:\Program Files\WindowsApps\MSTeams_1.0.0.0_x64__8wekyb3d8bbwe\ms-teams.exe",
            r"C:\Program Files\WindowsApps\MSTeams_1.0.0.0_arm64__8wekyb3d8bbwe\ms-teams.exe",
        ] {
            assert_eq!(package_key(path), TEAMS_KEY);
        }
        assert_eq!(
            package_key(
                r"D:\windowsapps\A.B_1.2.3.4_neutral_split.scale-100_8wekyb3d8bbwe\a\b.exe"
            ),
            r"D:\windowsapps\A.B_split.scale-100_8wekyb3d8bbwe\a\b.exe"
        );
    }

    #[test]
    fn other_paths_are_left_alone() {
        for path in [
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            // A lookalike: the folders before the package stay in the key.
            r"C:\Users\test\MSTeams_1.0.0.0_x64__8wekyb3d8bbwe\ms-teams.exe",
            r"C:\Program Files\WindowsApps\deep\MSTeams_1.0.0.0_x64__8wekyb3d8bbwe\ms-teams.exe",
            r"C:\Program Files\WindowsApps\MSTeams_1.0.0_x64__8wekyb3d8bbwe\ms-teams.exe",
            r"C:\Program Files\WindowsApps\MSTeams_1.0.0.x_x64__8wekyb3d8bbwe\ms-teams.exe",
            r"C:\Program Files\WindowsApps\MSTeams_1.0.0.0_x64__short\ms-teams.exe",
            r"C:\Program Files\WindowsApps\MSTeams_1.0.0.0_x64_8wekyb3d8bbwe\ms-teams.exe",
            r"C:\Program Files\WindowsApps\_1.0.0.0_x64__8wekyb3d8bbwe\ms-teams.exe",
            "com.example.App",
            "",
        ] {
            assert_eq!(package_key(path), path);
        }
        let lookalike = TEAMS.replace(r"C:\Program Files", r"C:\Users\test");
        assert_ne!(package_key(&lookalike), TEAMS_KEY);
    }

    #[test]
    fn a_squirrel_app_keeps_its_key_across_versions() {
        for version in [
            "126.12.8",
            "1.0.9265",
            "1.2",
            "1.2.3.4",
            "3.4.10-beta1",
            "3.4.10-beta.1",
        ] {
            let path = format!(r"C:\Users\test\AppData\Local\Draw\app-{version}\Draw.exe");
            assert_eq!(
                package_key(&path),
                r"C:\Users\test\AppData\Local\Draw\app-*\Draw.exe"
            );
        }
        // A helper deeper in the version folder, and the installer's fallback location.
        assert_eq!(
            package_key(r"C:\ProgramData\test\Draw\APP-1.2.3\tools\helper.exe"),
            r"C:\ProgramData\test\Draw\app-*\tools\helper.exe"
        );
    }

    #[test]
    fn lookalikes_of_a_squirrel_folder_are_left_alone() {
        for path in [
            r"C:\Local\Draw\Draw.exe",
            r"C:\Local\Draw\app\Draw.exe",
            r"C:\Local\Draw\app-\Draw.exe",
            r"C:\Local\Draw\app-2\Draw.exe",
            r"C:\Local\Draw\app-1.2.3.4.5\Draw.exe",
            r"C:\Local\Draw\app-1..3\Draw.exe",
            r"C:\Local\Draw\app-1.2.x\Draw.exe",
            r"C:\Local\Draw\app-v1.2.3\Draw.exe",
            r"C:\Local\Draw\app-1.2.3-\Draw.exe",
            r"C:\Local\Draw\app-1.2.3-4\Draw.exe",
            r"C:\Local\Draw\app-1.2.3 (2)\Draw.exe",
            r"C:\Local\Draw\app-notes-1.2.3\Draw.exe",
            r"C:\Local\Draw\myapp-1.2.3\Draw.exe",
            r"C:\Local\Draw\1.2.3\Draw.exe",
            // The version is in the file name, not in a folder.
            r"C:\Downloads\app-1.2.3-setup.exe",
            r"C:\Downloads\app-1.2.3",
            "app-1.2.3",
        ] {
            assert_eq!(package_key(path), path);
        }

        let key = package_key(r"C:\Local\Draw\app-1.2.3\Draw.exe");
        for other in [
            r"C:\Local\Paint\app-1.2.3\Draw.exe",
            r"D:\Local\Draw\app-1.2.3\Draw.exe",
            r"C:\Local\Draw\app-1.2.3\Paint.exe",
            r"C:\Local\Draw\app-1.2.3\tools\Draw.exe",
        ] {
            assert_ne!(package_key(other), key);
        }
    }

    #[test]
    fn squirrel_versions_sort_by_number_then_release() {
        let ordered = [
            "app-1.2",
            "app-1.2.0.1",
            "app-1.9.0",
            "app-1.10.0-beta.1",
            "app-1.10.0-beta2",
            "app-1.10.0",
            "app-126.11.11",
            "app-126.12.8",
            "app-99999999999999999999.1",
        ];

        for pair in ordered.windows(2) {
            assert!(
                squirrel_version(pair[0]) < squirrel_version(pair[1]),
                "{} < {}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn the_shell_name_wins_then_the_description_then_the_exe() {
        let text = |name: &str| Some(name.to_owned());

        assert_eq!(
            choose_name(text("ChatGPT"), || panic!("not needed"), TEAMS),
            "ChatGPT"
        );
        assert_eq!(
            choose_name(text("  "), || text(" Google\u{7} Chrome "), TEAMS),
            "Google Chrome"
        );
        assert_eq!(
            choose_name(None, || text("\u{202E}Vault\u{200B}"), TEAMS),
            "Vault"
        );
        assert_eq!(
            choose_name(text(&"a".repeat(500)), || None, TEAMS).len(),
            MAX_NAME_CHARS
        );
        assert_eq!(choose_name(None, || text(""), TEAMS), "ms-teams");
        assert_eq!(choose_name(None, || None, r"C:\Tools\my.app.exe"), "my.app");
    }

    /// A solid square of `size` pixels, centered on a transparent 256 px canvas.
    fn square_icon(size: u32) -> RgbaImage {
        let start = (256 - size) / 2;
        RgbaImage::from_fn(256, 256, |x, y| {
            let inside = (start..start + size).contains(&x) && (start..start + size).contains(&y);
            if inside {
                Rgba([200, 100, 50, 255])
            } else {
                Rgba([0; 4])
            }
        })
    }

    #[test]
    fn a_small_icon_is_enlarged_without_dark_edges() {
        let trimmed = trim_margins(square_icon(48), 256);

        assert_eq!(trimmed.dimensions(), (256, 256));
        let (left, top, width, height) = visible_box(&trimmed, 0).unwrap();
        assert!((230..=244).contains(&width), "{width}");
        assert!((230..=244).contains(&height), "{height}");
        assert!(left.abs_diff(256 - left - width) <= 2);
        assert!(top.abs_diff(256 - top - height) <= 2);
        for pixel in trimmed.pixels().filter(|pixel| pixel.0[3] >= VISIBLE_ALPHA) {
            assert!(pixel.0[0].abs_diff(200) <= 3, "{pixel:?}");
        }
    }

    /// The alpha of the shell's frame from the edge inwards, as Windows 11 draws it.
    const FRAME: [u8; 5] = [38, 38, 77, 51, 26];

    fn framed(mut icon: RgbaImage) -> RgbaImage {
        for (x, y, pixel) in icon.enumerate_pixels_mut() {
            let from_edge = x.min(y).min(255 - x).min(255 - y) as usize;
            if let Some(alpha) = FRAME.get(from_edge) {
                *pixel = Rgba([0, 0, 0, *alpha]);
            }
        }

        icon
    }

    #[test]
    fn the_frame_of_the_shell_is_dropped_with_the_margins() {
        let icon = square_icon(48);

        assert_eq!(
            trim_margins(framed(icon.clone()), 256),
            trim_margins(icon, 256)
        );
        // An icon that only fades towards the edge has no gap after the border.
        let full = framed(square_icon(250));
        assert_eq!(shell_frame_inset(&full), 0);
        assert_eq!(trim_margins(full.clone(), 256), full);
    }

    #[test]
    fn full_tiny_and_blank_icons_are_not_touched() {
        for size in [256, 226, 8] {
            let icon = square_icon(size);
            assert_eq!(trim_margins(icon.clone(), 256), icon);
        }
        let blank = RgbaImage::new(256, 256);
        assert_eq!(visible_box(&blank, 0), None);
        assert_eq!(trim_margins(blank.clone(), 256), blank);
    }
}
