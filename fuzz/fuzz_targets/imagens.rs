//! Fuzz target: an image that came from someone else, read the way the
//! vault reads it before keeping it (phase 20, deliverable 3b): a PNG sent
//! by the window, or a file another device lists as an image.
//!
//! Rules: nothing panics; what is read is written again as a plain PNG
//! (signature, then exactly a header, one data block and the end, nothing
//! else) that reads back as the same picture, and cleaning that copy a
//! second time changes nothing (the copy is already only pixels). Memory
//! is bounded by the run itself: `scripts/seguranca/fuzz.sh` stops the
//! process past 2 GiB (`-rss_limit_mb=2048`).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(image) = qn_imagem::decode(data) else {
        return;
    };
    let clean = qn_imagem::sanitize(data).expect("a readable image is always written again");
    assert_eq!(
        block_names(&clean),
        [*b"IHDR", *b"IDAT", *b"IEND"],
        "only pixels"
    );
    let back = qn_imagem::decode(&clean).expect("the clean copy reads back");
    assert_eq!(back, image, "the clean copy is the same picture");
    assert_eq!(
        qn_imagem::sanitize(&clean).expect("the clean copy is cleaned again"),
        clean,
        "cleaning twice changes nothing"
    );
});

/// The names of the blocks of a PNG the app wrote, in order, after checking
/// the signature. Each block is its length (4 bytes), name (4), data and
/// CRC (4); the CRC itself is checked by reading the copy back above.
fn block_names(png: &[u8]) -> Vec<[u8; 4]> {
    let mut rest = png
        .strip_prefix(&qn_imagem::SIGNATURE)
        .expect("the clean copy starts with the signature");
    let mut names = Vec::new();
    while let Some((len, after)) = rest.split_first_chunk::<4>() {
        let len = u32::from_be_bytes(*len) as usize;
        let (name, after) = after.split_first_chunk::<4>().expect("a block name");
        names.push(*name);
        rest = &after[len + 4..];
    }
    names
}
