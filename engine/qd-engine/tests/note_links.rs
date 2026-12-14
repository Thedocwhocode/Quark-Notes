//! A link to another note (`[[qn:<id>]]`, phase 18 of Quark Notes) is not
//! Quarkdown: the engine must leave it as plain text in one piece, so the
//! app's preview can find it and show the linked note's current title.
//! Analogy: a sticky tab on the page that the printer copies as it is.

use qd_engine::render_str;

const ID: &str = "0b8f2c1e-5d4a-4f3b-9c2d-7e6a5b4c3d2e";

#[test]
fn a_note_link_comes_out_as_its_own_text() {
    let link = format!("[[qn:{ID}]]");
    for doc in [
        format!("Veja {link} e siga."),
        format!("# Título com {link}"),
        format!("- item {link}"),
        format!("**{link}**"),
    ] {
        let out = render_str(&doc);
        assert!(out.html.contains(&link), "{doc} -> {}", out.html);
    }
}
