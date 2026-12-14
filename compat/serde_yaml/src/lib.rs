//! The part of the `serde_yaml` interface hayagriva and Typst use
//! (`from_str`, `from_slice`, `to_string`, one `Error` type for both and
//! the place a reading error points to), done by `serde-saphyr`.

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

impl Error {
    /// Where in the text a reading error was found, when the reader knows;
    /// never for a writing error. Typst shows it beside the message.
    pub fn location(&self) -> Option<Location> {
        let Error::Read(error) = self else {
            return None;
        };
        let found = error.location()?;
        let span = found.span();
        Some(Location {
            line: usize::try_from(found.line()).unwrap_or(usize::MAX),
            column: usize::try_from(found.column()).unwrap_or(usize::MAX),
            // The byte offset is known when the text was read as a string
            // (always, here); the character offset stands in otherwise.
            index: usize::try_from(span.byte_offset().unwrap_or_else(|| span.offset()))
                .unwrap_or(usize::MAX),
        })
    }
}

/// A place in YAML text: line and column counted from 1, and the byte
/// offset from the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    line: usize,
    column: usize,
    index: usize,
}

impl Location {
    /// The line, counted from 1.
    pub fn line(&self) -> usize {
        self.line
    }

    /// The column, counted from 1.
    pub fn column(&self) -> usize {
        self.column
    }

    /// The byte offset from the start of the text.
    pub fn index(&self) -> usize {
        self.index
    }
}

/// Reads a value from YAML text.
pub fn from_str<'de, T: Deserialize<'de>>(text: &'de str) -> Result<T, Error> {
    serde_saphyr::from_str(text).map_err(Error::Read)
}

/// Reads a value from YAML bytes, which must be UTF-8 (as YAML is). They
/// are read as a string so that errors know their byte offsets.
pub fn from_slice<'de, T: Deserialize<'de>>(bytes: &'de [u8]) -> Result<T, Error> {
    match std::str::from_utf8(bytes) {
        Ok(text) => from_str(text),
        Err(_) => serde_saphyr::from_slice(bytes).map_err(Error::Read),
    }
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

    /// Bytes read like text, and an error says where it is.
    #[test]
    fn bytes_read_and_errors_point_at_their_place() {
        let back: BTreeMap<String, String> = from_slice(b"titulo: Sono").expect("reads");
        assert_eq!(back["titulo"], "Sono");
        let broken: Result<BTreeMap<String, String>, Error> = from_slice(b"a: 1\nb: [2, 3\n");
        let place = broken.expect_err("broken").location().expect("a place");
        assert!(place.line() >= 2, "{place:?}");
        assert!(place.index() >= 5, "{place:?}");
    }

    /// Broken YAML is an error, never a panic.
    #[test]
    fn broken_text_is_an_error() {
        let read: Result<BTreeMap<String, String>, Error> = from_str("a: [1, 2\nb: {");
        assert!(matches!(read, Err(Error::Read(_))));
    }
}
