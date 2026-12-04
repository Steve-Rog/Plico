//! The language an editor says it copied. VS Code (and Cursor, Windsurf, other forks) put a
//! `vscode-editor-data` entry with the editor's language id (`mode`) next to the text. Being an
//! Electron app, it lands in Chromium's web custom data: one clipboard format holding a
//! `base::Pickle` map of MIME type → string.

use serde::Deserialize;

/// The clipboard format of Chromium's web custom data.
#[cfg(target_os = "macos")]
pub const CUSTOM_DATA_FORMAT: &str = "org.chromium.web-custom-data";
#[cfg(target_os = "windows")]
pub const CUSTOM_DATA_FORMAT: &str = "Chromium Web Custom MIME Data Format";

/// Entry VS Code writes; its JSON has the language id in `mode`.
const EDITOR_DATA_TYPE: &str = "vscode-editor-data";

/// Larger custom data is not read: an editor hint is a few hundred bytes, the rest of the map
/// (other web apps' data) is not ours to parse.
const MAX_CUSTOM_DATA_BYTES: usize = 1024 * 1024;

/// Entries looked at, so a malformed count cannot make the loop long.
const MAX_ENTRIES: u32 = 64;

#[derive(Deserialize)]
struct EditorData {
    mode: Option<String>,
}

/// The editor's language id in Chromium web custom data, if a `vscode-editor-data` entry has
/// one. Any malformed input gives `None`.
pub fn editor_mode(custom_data: &[u8]) -> Option<String> {
    if custom_data.len() > MAX_CUSTOM_DATA_BYTES {
        return None;
    }

    let mut reader = PickleReader::new(custom_data)?;
    let count = reader.u32()?;
    for _ in 0..count.min(MAX_ENTRIES) {
        let key = reader.string16()?;
        let value = reader.string16()?;
        if key != EDITOR_DATA_TYPE {
            continue;
        }

        let data: EditorData = serde_json::from_str(&value).ok()?;
        return data
            .mode
            .filter(|mode| !mode.is_empty() && mode.len() <= 64);
    }

    None
}

/// Reads a `base::Pickle`: a `u32` payload size, then the payload, every field aligned to 4
/// bytes, little-endian (Windows and macOS on both Intel and Apple silicon).
struct PickleReader<'a> {
    payload: &'a [u8],
    at: usize,
}

/// The header of a plain `base::Pickle`, which web custom data uses: the payload size alone.
const PICKLE_HEADER_SIZE: usize = 4;

impl<'a> PickleReader<'a> {
    /// The payload follows the fixed header. Chromium derives the header size from the buffer
    /// length instead, but a clipboard buffer can be longer than what was written (on Windows
    /// the size of the global memory block may be rounded up), which would shift the payload:
    /// bytes after the payload are ignored here.
    fn new(data: &'a [u8]) -> Option<Self> {
        let size_bytes = data.get(..PICKLE_HEADER_SIZE)?;
        let payload_size = u32::from_le_bytes(size_bytes.try_into().ok()?) as usize;
        let end = PICKLE_HEADER_SIZE.checked_add(payload_size)?;

        Some(Self {
            payload: data.get(PICKLE_HEADER_SIZE..end)?,
            at: 0,
        })
    }

    fn u32(&mut self) -> Option<u32> {
        let bytes = self.payload.get(self.at..self.at + 4)?;
        self.at += 4;
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    }

    /// A UTF-16 string: its length in code units, then the units, padded to 4 bytes.
    fn string16(&mut self) -> Option<String> {
        let units = self.u32()? as usize;
        let bytes = units.checked_mul(2)?;
        let data = self.payload.get(self.at..self.at.checked_add(bytes)?)?;
        self.at += bytes.next_multiple_of(4);

        let units: Vec<u16> = data
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16(&units).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a map the way Chromium's `WriteCustomDataToPickle` does.
    fn pickle(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut payload = Vec::new();
        payload.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for text in entries.iter().flat_map(|(key, value)| [key, value]) {
            let units: Vec<u16> = text.encode_utf16().collect();
            payload.extend_from_slice(&(units.len() as u32).to_le_bytes());
            for unit in units {
                payload.extend_from_slice(&unit.to_le_bytes());
            }
            while payload.len() % 4 != 0 {
                payload.push(0);
            }
        }

        let mut data = (payload.len() as u32).to_le_bytes().to_vec();
        data.extend(payload);
        data
    }

    #[test]
    fn reads_the_vscode_mode() {
        let data = pickle(&[
            ("text/x-other", "ignored é"),
            (
                "vscode-editor-data",
                r#"{"version":1,"isFromEmptySelection":false,"multicursorText":null,"mode":"rust"}"#,
            ),
        ]);
        assert_eq!(editor_mode(&data).as_deref(), Some("rust"));
    }

    #[test]
    fn ignores_bytes_after_the_payload() {
        let data = pickle(&[("vscode-editor-data", r#"{"mode":"python"}"#)]);
        for extra in [1, 3, 4, 8, 16] {
            let mut longer = data.clone();
            longer.extend(std::iter::repeat_n(0xAB, extra));
            assert_eq!(
                editor_mode(&longer).as_deref(),
                Some("python"),
                "{extra} extra bytes"
            );
        }
    }

    #[test]
    fn malformed_data_gives_nothing() {
        let data = pickle(&[("vscode-editor-data", r#"{"mode":"go"}"#)]);
        assert_eq!(editor_mode(&data[..data.len() - 3]), None);
        assert_eq!(editor_mode(&[]), None);
        assert_eq!(editor_mode(&[255, 255, 255, 255, 1, 0, 0, 0]), None);
        assert_eq!(
            editor_mode(&pickle(&[("vscode-editor-data", "not json")])),
            None
        );
        assert_eq!(editor_mode(&pickle(&[("text/plain", "x")])), None);

        let mut huge_size = pickle(&[("vscode-editor-data", r#"{"mode":"go"}"#)]);
        huge_size[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(editor_mode(&huge_size), None);

        let mut huge_count = pickle(&[]);
        huge_count[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(editor_mode(&huge_count), None);
    }
}
