//! Cheap fuzzing: random mixes of syntax fragments must never panic, hang or
//! produce unescaped markup.

use qd_engine::render_str;

const PIECES: &[&str] = &[
    "#",
    "## ",
    "#! ",
    "\n",
    "\n\n",
    "  ",
    "    ",
    "\t",
    "*",
    "**",
    "_",
    "~~",
    "`",
    "```",
    "$",
    "$ ",
    " $",
    "$$$",
    "[",
    "]",
    "(",
    ")",
    "![",
    "<",
    ">",
    "{",
    "}",
    "{#",
    ":",
    "::",
    "|",
    "|---|",
    "- ",
    "1. ",
    "> ",
    "---",
    ".",
    ".box",
    ".sum",
    ".foreach",
    ".function",
    ".var",
    ".if",
    ".repeat {3}",
    ".include {x}",
    ".ref {a}",
    ".numbering",
    ".tableofcontents",
    ".cite {k}",
    ".row",
    ".text",
    "{1}",
    "{x}",
    "name:{v}",
    "\\",
    "é",
    "🙂",
    "<script>",
    "javascript:",
    "\"",
    "'",
    "&",
    "word",
    "1",
    "true",
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[test]
fn random_documents_do_not_panic() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..4000 {
        let len = (rng.next() % 60) as usize;
        let mut doc = String::new();
        for _ in 0..len {
            doc.push_str(PIECES[(rng.next() % PIECES.len() as u64) as usize]);
        }
        let out = render_str(&doc);
        assert!(
            !out.html.contains("<script"),
            "unescaped script for input {doc:?}"
        );
        assert!(out.html.starts_with("<article"));
        assert!(out.html.ends_with("</article>"));
    }
}

#[test]
fn recursion_is_bounded() {
    let out = render_str(".function {loop}\n    .loop\n\n.loop");
    assert!(out
        .diagnostics
        .iter()
        .any(|d| d.message.contains("too deep")));
}

#[test]
fn deep_nesting_of_brackets() {
    let doc = "[".repeat(5000) + &"]".repeat(5000);
    let _ = render_str(&doc);
    let doc = ".box\n".to_string() + &"  ".repeat(200) + "x";
    let _ = render_str(&doc);
}

#[test]
fn deeply_nested_containers() {
    let _ = render_str(&">".repeat(20_000));
    let _ = render_str(&"- ".repeat(5_000));
    let _ = render_str(&"*a ".repeat(5_000));
    let _ = render_str(&"[a](".repeat(3_000));
}
