use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Any bytes as lower-case hex, two digits each.
pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A fixed-length byte string, sent as a CBOR byte string (not an array of
/// integers) and checked for length when decoded.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Fixed<const N: usize>(pub [u8; N]);

impl<const N: usize> Fixed<N> {
    /// The bytes as an array.
    pub fn as_bytes(&self) -> &[u8; N] {
        &self.0
    }

    /// The bytes as lower-case hex.
    pub fn to_hex(&self) -> String {
        to_hex(&self.0)
    }

    /// The bytes from exactly `2 * N` hex digits; `None` for anything else.
    pub fn from_hex(s: &str) -> Option<Self> {
        if s.len() != N * 2 || !s.is_ascii() {
            return None;
        }
        let mut out = [0u8; N];
        for (i, o) in out.iter_mut().enumerate() {
            *o = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(Self(out))
    }
}

impl<const N: usize> From<[u8; N]> for Fixed<N> {
    fn from(v: [u8; N]) -> Self {
        Self(v)
    }
}

impl<const N: usize> TryFrom<&[u8]> for Fixed<N> {
    type Error = ();
    fn try_from(v: &[u8]) -> Result<Self, ()> {
        Ok(Self(v.try_into().map_err(|_| ())?))
    }
}

impl<const N: usize> std::fmt::Debug for Fixed<N> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl<const N: usize> Serialize for Fixed<N> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(&self.0)
    }
}

impl<'de, const N: usize> Deserialize<'de> for Fixed<N> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let buf = serde_bytes::ByteBuf::deserialize(d)?;
        let arr: [u8; N] = buf
            .as_slice()
            .try_into()
            .map_err(|_| D::Error::invalid_length(buf.len(), &"a fixed-length byte string"))?;
        Ok(Self(arr))
    }
}
