//! The voice separator alone, for the tests that start it as a child
//! process; the app starts itself with the same flag (see `separador`).

/// Serves as the separator when started with its flag; exits with 2
/// otherwise, as there is nothing else to do.
fn main() {
    qn_voice::separador::serve_if_asked(|| ());
    std::process::exit(2);
}
