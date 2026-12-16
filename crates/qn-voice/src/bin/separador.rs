//! The voice separator alone, for the tests that start it as a child
//! process; the app starts itself with the same flag (see `separador`).

/// Serves as the separator when started with its flag; exits with 2
/// otherwise, as there is nothing else to do. This copy is built for the
/// tests only and never shipped: it closes nothing and goes on as if the
/// memory were closed, so the tests reach the model. The app's own
/// separator (its `main`) makes the closing a condition.
fn main() {
    qn_voice::separador::serve_if_asked(|| true);
    std::process::exit(2);
}
