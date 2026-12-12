//! Fixed-width byte arrays encoded as hexadecimal for LAN messages and records.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Fixed-width bytes with lowercase hex serialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct HexBytes<const N: usize>(pub(super) [u8; N]);

impl<const N: usize> HexBytes<N> {
    /// Decodes hex directly into the fixed-size buffer.
    pub(super) fn parse(value: &str) -> Result<Self, hex::FromHexError> {
        let mut bytes = [0; N];
        hex::decode_to_slice(value, &mut bytes)?;
        Ok(Self(bytes))
    }
}

impl<const N: usize> Serialize for HexBytes<N> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&hex::encode(self.0))
    }
}

impl<'de, const N: usize> Deserialize<'de> for HexBytes<N> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = <std::borrow::Cow<'_, str>>::deserialize(deserializer)?;
        Self::parse(&value).map_err(|_| serde::de::Error::custom("invalid fixed-width hex value"))
    }
}
