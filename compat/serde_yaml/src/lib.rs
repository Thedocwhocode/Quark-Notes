//! The part of the `serde_yaml` interface hayagriva uses (`from_str`,
//! `to_string` and one `Error` type for both), done by `serde-saphyr`.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Why YAML could not be read or written.
#[derive(Debug)]
pub enum Error {
    /// The text was not YAML of the expected shape.
    Read(serde_saphyr::Error),
    /// The value could not be written as YAML.
    Write(serde_saphyr::SerializeError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Read(e) => e.fmt(f),
            Error::Write(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

/// Reads a value from YAML text.
pub fn from_str<'de, T: Deserialize<'de>>(text: &'de str) -> Result<T, Error> {
    serde_saphyr::from_str(text).map_err(Error::Read)
}

/// Writes a value as YAML text.
pub fn to_string<T: Serialize>(value: &T) -> Result<String, Error> {
    serde_saphyr::to_string(value).map_err(Error::Write)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A map goes out as YAML and comes back the same.
    #[test]
    fn writes_and_reads_back_a_map() {
        let mut map = BTreeMap::new();
        map.insert("titulo".to_owned(), "Sono e memória".to_owned());
        map.insert("ano".to_owned(), "2021".to_owned());
        let text = to_string(&map).expect("writes");
        let back: BTreeMap<String, String> = from_str(&text).expect("reads");
        assert_eq!(back, map);
    }

    /// Broken YAML is an error, never a panic.
    #[test]
    fn broken_text_is_an_error() {
        let read: Result<BTreeMap<String, String>, Error> = from_str("a: [1, 2\nb: {");
        assert!(matches!(read, Err(Error::Read(_))));
    }
}
