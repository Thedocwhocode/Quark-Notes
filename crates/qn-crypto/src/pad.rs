//! Padding before sealing, so the server learns less from a ciphertext's
//! length (phase 10, deliverable 4).
//!
//! Encryption hides what a note says, not how long it is: a sealed blob is
//! exactly as long as what went in, plus a fixed nonce and tag. Padding
//! rounds that length up to one of a few sizes first.
//!
//! Analogy: envelopes sold in only a few sizes. The mail carrier still
//! sees whether you sent a postcard or a parcel, but no longer that the
//! letter had 312 words.
//!
//! The sizes:
//!
//! - content of up to [`FLOOR`] - 1 bytes (the marker byte below takes the
//!   last one) becomes [`FLOOR`]: a short edit of a few letters and a long
//!   paragraph look the same;
//! - up to [`POW2_UNTIL`], the next power of two;
//! - above that, Padmé (Nikitin et al., "Reducing Metadata Leakage from
//!   Encrypted Files and Communication with PURBs", PETS 2019): it keeps
//!   only the top bits of the length, wastes at most about 12% and leaves
//!   the server only O(log log n) bits about the size.
//!
//! The format is the ISO/IEC 7816-4 one: the plaintext, one `0x80` byte,
//! then zeros. Unpadding reads from the end, so it needs no length field.
//! It runs only after the AEAD tag was checked, on bytes nobody but the
//! key holder could have written.

use zeroize::Zeroizing;

use crate::{CryptoError, Key32, open, seal};

/// The smallest padded size: anything shorter grows to this.
pub const FLOOR: usize = 512;

/// Up to this size, lengths round up to the next power of two; above it,
/// Padmé takes over (it wastes less on big content).
pub const POW2_UNTIL: usize = 4096;

/// The byte that marks where the padding starts.
const MARK: u8 = 0x80;

/// The padded length for content that, with its one marker byte, is `n`
/// bytes long. Never less than `n`.
pub fn padded_len(n: usize) -> usize {
    if n <= FLOOR {
        FLOOR
    } else if n <= POW2_UNTIL {
        n.next_power_of_two()
    } else {
        padme(n)
    }
}

/// Padmé: rounds `n` up so that only the top `log2(log2(n)) + 1` bits of
/// the length can be nonzero.
fn padme(n: usize) -> usize {
    let e = usize::BITS - 1 - n.leading_zeros();
    let s = u32::BITS - e.leading_zeros();
    let last_bits = e - s;
    let mask = (1usize << last_bits) - 1;
    // Saturates instead of overflowing; no content is near usize::MAX.
    n.saturating_add(mask) & !mask
}

/// Pads `plain` to [`padded_len`] of its length plus the marker, but never
/// past `ceiling` bytes when the content with its marker fits under it:
/// a blob the server took before padding must still fit its limit after.
/// Content already over `ceiling` gets only the marker.
pub fn pad(plain: &[u8], ceiling: usize) -> Vec<u8> {
    pad_after(plain, 0, ceiling)
}

/// Like [`pad`], but the first `fixed` bytes are left out of the rounding:
/// only what follows them falls into the size classes, and `fixed` is
/// added back as it is. For content that opens with a part of the same
/// size every time, whatever it carries (a signed edit's signatures and
/// pass, about 5 to 12 KiB since ML-DSA part c3): rounding the whole
/// would land a short edit where Padmé's classes are fine-grained, and
/// the server could tell a 5-character edit from a 150-character one.
/// Reading is the same as for [`pad`]: [`unpad`] looks only for the marker.
pub fn pad_after(plain: &[u8], fixed: usize, ceiling: usize) -> Vec<u8> {
    let n = plain.len() + 1;
    let fixed = fixed.min(plain.len());
    let target = if n <= ceiling {
        (fixed + padded_len(n - fixed)).min(ceiling)
    } else {
        n
    };
    pad_to(plain, target)
}

/// Pads `plain` to exactly `target` bytes, or to its length plus the
/// marker if that is longer.
pub(crate) fn pad_to(plain: &[u8], target: usize) -> Vec<u8> {
    let target = target.max(plain.len() + 1);
    let mut out = Vec::with_capacity(target);
    out.extend_from_slice(plain);
    out.push(MARK);
    out.resize(target, 0);
    out
}

/// Takes the padding off what [`pad`] made: drops the trailing zeros and
/// the marker before them. Fails if there is no marker.
pub fn unpad(mut padded: Vec<u8>) -> Result<Vec<u8>, CryptoError> {
    let Some(mark) = padded.iter().rposition(|&b| b != 0) else {
        return Err(CryptoError::Format("padding without a marker"));
    };
    if padded[mark] != MARK {
        return Err(CryptoError::Format("padding without a marker"));
    }
    padded.truncate(mark);
    Ok(padded)
}

/// Pads `plain` (see [`pad`]) and seals it bound to `padded_aad`, the
/// padded form's own associated data: a padded and an unpadded ciphertext
/// then never open as each other.
///
/// Content that leaves no room under `ceiling` for even the one marker
/// byte is sealed unpadded under `legacy_aad`, the way apps before padding
/// sealed it: a blob of exactly the largest size the server took must still
/// be taken. Such content sits at a size limit, so its length tells the
/// server little more than a padded one would; [`open_padded`] reads both.
///
/// The padded copy of the plaintext is wiped when it is dropped.
pub(crate) fn seal_padded(
    key: &Key32,
    padded_aad: &[u8],
    legacy_aad: &[u8],
    plain: &[u8],
    ceiling: usize,
) -> Result<Vec<u8>, CryptoError> {
    seal_padded_after(key, padded_aad, legacy_aad, plain, 0, ceiling)
}

/// [`seal_padded`] with the first `fixed` bytes left out of the rounding
/// (see [`pad_after`]).
pub(crate) fn seal_padded_after(
    key: &Key32,
    padded_aad: &[u8],
    legacy_aad: &[u8],
    plain: &[u8],
    fixed: usize,
    ceiling: usize,
) -> Result<Vec<u8>, CryptoError> {
    if plain.len() >= ceiling {
        return seal(key, legacy_aad, plain);
    }
    seal(
        key,
        padded_aad,
        &Zeroizing::new(pad_after(plain, fixed, ceiling)),
    )
}

/// Opens what [`seal_padded`] sealed under `padded_aad`, or, failing that,
/// content sealed unpadded under `legacy_aad` by an app from before
/// padding (v0.9.40 and older), which still has to open.
pub(crate) fn open_padded(
    key: &Key32,
    padded_aad: &[u8],
    legacy_aad: &[u8],
    sealed: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    match open(key, padded_aad, sealed) {
        Ok(padded) => unpad(padded),
        Err(_) => open(key, legacy_aad, sealed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding_round_trips_for_every_small_length_and_edge_byte() {
        for len in 0..=2 * POW2_UNTIL + 3 {
            for fill in [0u8, MARK, 0xff] {
                let plain = vec![fill; len];
                let padded = pad(&plain, usize::MAX);
                assert_eq!(padded.len(), padded_len(len + 1), "length {len}");
                assert_eq!(unpad(padded).unwrap(), plain, "length {len}");
            }
        }
    }

    #[test]
    fn lengths_fall_on_few_sizes() {
        // Small content all looks the same.
        assert_eq!(padded_len(1), FLOOR);
        assert_eq!(padded_len(FLOOR), FLOOR);
        assert_eq!(padded_len(FLOOR + 1), 1024);
        assert_eq!(padded_len(POW2_UNTIL), POW2_UNTIL);
        // Every length from 1 byte to 64 KiB lands on one of a few dozen sizes.
        let sizes: std::collections::BTreeSet<usize> = (1..=64 * 1024).map(padded_len).collect();
        assert!(sizes.len() < 80, "{} sizes", sizes.len());
    }

    #[test]
    fn padme_wastes_at_most_about_twelve_percent_and_is_a_fixed_point() {
        let mut n = POW2_UNTIL + 1;
        while n < 200 * 1024 * 1024 {
            let p = padded_len(n);
            assert!(p >= n);
            assert!((p - n) as f64 / n as f64 <= 0.12, "{n} -> {p}");
            // A padded size pads to itself, so a sealed size is always a bucket.
            assert_eq!(padded_len(p), p, "{n} -> {p}");
            n = n * 9 / 8 + 7;
        }
    }

    #[test]
    fn a_ceiling_holds_when_the_content_fits_under_it() {
        let plain = vec![1u8; 5000];
        // 5001 would pad to 5120; the ceiling keeps it at 5050.
        assert_eq!(pad(&plain, 5050).len(), 5050);
        // Over the ceiling already: only the marker.
        assert_eq!(pad(&plain, 4000).len(), 5001);
        assert_eq!(unpad(pad(&plain, 5050)).unwrap(), plain);
    }

    #[test]
    fn padded_and_legacy_ciphertexts_each_open_as_themselves() {
        let k = Key32::random().unwrap();
        let padded = seal_padded(&k, b"new", b"old", b"texto", usize::MAX).unwrap();
        assert_eq!(padded.len(), crate::NONCE_LEN + FLOOR + crate::TAG_LEN);
        assert_eq!(open_padded(&k, b"new", b"old", &padded).unwrap(), b"texto");
        let legacy = seal(&k, b"old", b"texto").unwrap();
        assert_eq!(open_padded(&k, b"new", b"old", &legacy).unwrap(), b"texto");
        // A padded blob never opens under the legacy data, nor the reverse.
        assert!(open(&k, b"old", &padded).is_err());
        assert!(open(&k, b"new", &legacy).is_err());
        assert!(open_padded(&k, b"x", b"y", &padded).is_err());
    }

    #[test]
    fn content_with_no_room_for_the_marker_is_sealed_as_before_padding() {
        let k = Key32::random().unwrap();
        // Exactly at the ceiling: the marker would push it one byte over,
        // so it goes unpadded under the old data and stays at the ceiling.
        let at = vec![3u8; 600];
        let sealed = seal_padded(&k, b"new", b"old", &at, 600).unwrap();
        assert_eq!(sealed.len(), crate::NONCE_LEN + 600 + crate::TAG_LEN);
        assert!(open(&k, b"old", &sealed).is_ok());
        assert_eq!(open_padded(&k, b"new", b"old", &sealed).unwrap(), at);
        // One byte under: room for the marker, so padded as usual.
        let under = vec![3u8; 599];
        let sealed = seal_padded(&k, b"new", b"old", &under, 600).unwrap();
        assert_eq!(sealed.len(), crate::NONCE_LEN + 600 + crate::TAG_LEN);
        assert!(open(&k, b"new", &sealed).is_ok());
        assert_eq!(open_padded(&k, b"new", b"old", &sealed).unwrap(), under);
    }

    #[test]
    fn unpadding_refuses_content_without_a_marker() {
        assert!(unpad(vec![]).is_err());
        assert!(unpad(vec![0; 10]).is_err());
        assert!(unpad(vec![1, 2, 3]).is_err());
        assert_eq!(unpad(vec![7, MARK]).unwrap(), vec![7]);
    }

    /// Past a fixed part, short contents of different lengths still share
    /// one size, the fixed part plus the floor, where rounding the whole
    /// would tell them apart; and it reads back the same way.
    #[test]
    fn a_fixed_head_is_left_out_of_the_rounding() {
        let head = vec![9u8; 4900];
        let sizes: Vec<usize> = [0usize, 5, 40, 150, 400]
            .iter()
            .map(|&n| {
                let mut plain = head.clone();
                plain.extend(vec![1u8; n]);
                let padded = pad_after(&plain, head.len(), usize::MAX);
                assert_eq!(unpad(padded.clone()).unwrap(), plain);
                padded.len()
            })
            .collect();
        assert!(sizes.iter().all(|&s| s == head.len() + FLOOR), "{sizes:?}");
        let whole: Vec<usize> = [0usize, 400]
            .iter()
            .map(|&n| pad(&vec![1u8; head.len() + n], usize::MAX).len())
            .collect();
        assert_ne!(whole[0], whole[1], "rounding the whole tells them apart");
        // A fixed part longer than the content is taken as all of it, and
        // a ceiling still holds.
        assert_eq!(pad_after(b"abc", 99, usize::MAX).len(), 3 + FLOOR);
        assert_eq!(pad_after(&head, 4000, 4950).len(), 4950);
    }
}
