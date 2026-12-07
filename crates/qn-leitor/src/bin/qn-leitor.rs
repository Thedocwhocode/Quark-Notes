//! The reader on its own, for the crate's tests: the app itself becomes
//! the reader (see `qn_leitor::serve_if_asked`), so this program ships
//! nowhere.

/// Answers one request when started with the reader's flag.
fn main() {
    qn_leitor::serve_if_asked();
    eprintln!("usage: qn-leitor {}", qn_leitor::HELPER_FLAG);
    std::process::exit(2);
}
