//! Serde helpers: binary fields as standard base64 strings in JSON.
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Deserializer, Serializer};

/// Writes bytes as a standard base64 string (serde `with` helper).
pub fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&STANDARD.encode(bytes))
}

/// Reads bytes back from a standard base64 string.
pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
    let s = String::deserialize(d)?;
    STANDARD.decode(s).map_err(serde::de::Error::custom)
}

pub mod arr32 {
    use super::*;

    /// Writes a 32-byte array as base64.
    pub fn serialize<S: Serializer>(bytes: &[u8; 32], s: S) -> Result<S::Ok, S::Error> {
        super::serialize(bytes, s)
    }

    /// Reads a 32-byte array from base64, refusing any other length.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 32], D::Error> {
        let v = super::deserialize(d)?;
        v.try_into()
            .map_err(|_| serde::de::Error::custom("expected 32 bytes"))
    }
}

pub mod arr16 {
    use super::*;

    /// Writes a 16-byte array as base64.
    pub fn serialize<S: Serializer>(bytes: &[u8; 16], s: S) -> Result<S::Ok, S::Error> {
        super::serialize(bytes, s)
    }

    /// Reads a 16-byte array from base64, refusing any other length.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 16], D::Error> {
        let v = super::deserialize(d)?;
        v.try_into()
            .map_err(|_| serde::de::Error::custom("expected 16 bytes"))
    }
}

/// The traits a post-quantum public key (`KemKey`, `DsaKey`) shares: `Debug`
/// shows the first 8 bytes of its digest, never the key itself; serde
/// writes it as base64 of its encoded bytes and reads it back through its
/// `from_bytes`, so a key of the wrong size never deserializes. The type
/// needs `digest() -> [u8; 32]`, `to_bytes() -> Vec<u8>` and
/// `from_bytes(&[u8]) -> Result<Self, CryptoError>`.
macro_rules! public_key_traits {
    ($t:ident) => {
        impl ::std::fmt::Debug for $t {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                let d = self.digest();
                let hex: String = d[..8].iter().map(|b| format!("{b:02x}")).collect();
                write!(f, "{}({hex}…)", stringify!($t))
            }
        }

        impl ::serde::Serialize for $t {
            fn serialize<S: ::serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                $crate::b64::serialize(&self.to_bytes(), s)
            }
        }

        impl<'de> ::serde::Deserialize<'de> for $t {
            fn deserialize<D: ::serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let raw = $crate::b64::deserialize(d)?;
                Self::from_bytes(&raw).map_err(::serde::de::Error::custom)
            }
        }
    };
}
pub(crate) use public_key_traits;
