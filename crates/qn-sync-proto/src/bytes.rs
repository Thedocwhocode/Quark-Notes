use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Any bytes as lower-case hex, two digits each.
pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The bytes back from hex of any even length (either case); `None` for an
/// odd length or anything that is not hex (a sign included, which
/// `from_str_radix` alone would take).
pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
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
        if s.len() != N * 2 {
            return None;
        }
        Some(Self(from_hex(s)?.try_into().ok()?))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips_and_refuses_what_is_not_hex() {
        let bytes = [0u8, 1, 0xab, 0xff];
        assert_eq!(from_hex(&to_hex(&bytes)).unwrap(), bytes);
        assert_eq!(from_hex("ABff").unwrap(), [0xab, 0xff]);
        assert_eq!(from_hex("").unwrap(), Vec::<u8>::new());
        for bad in ["a", "zz", "+f", "-1", "0g", "é0"] {
            assert!(from_hex(bad).is_none(), "{bad}");
        }
        assert_eq!(Fixed::<2>::from_hex("abff"), Some(Fixed([0xab, 0xff])));
        assert!(Fixed::<2>::from_hex("ab").is_none());
        assert!(Fixed::<1>::from_hex("+f").is_none());
    }
}
