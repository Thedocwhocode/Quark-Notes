//! Fuzz target: an image that came from someone else, read the way the
//! vault reads it before keeping it (phase 20, deliverable 3b): a PNG sent
//! by the window, or a file another device lists as an image.
//!
//! Rules: nothing panics, and the reader never asks for more memory than
//! the image's own size allows; what is read is written again as a plain
//! PNG that reads back as the same picture, and cleaning that copy a second
//! time changes nothing (the copy is already only pixels).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(image) = qn_imagem::decode(data) else {
        return;
    };
    let clean = qn_imagem::sanitize(data).expect("a readable image is always written again");
    assert!(clean.starts_with(&qn_imagem::SIGNATURE));
    let back = qn_imagem::decode(&clean).expect("the clean copy reads back");
    assert_eq!(back, image, "the clean copy is the same picture");
    assert_eq!(
        qn_imagem::sanitize(&clean).expect("the clean copy is cleaned again"),
        clean,
        "cleaning twice changes nothing"
    );
});
