//! `paste::paste!` for crates that still ask for `paste`, served by
//! `pastey`, which reads the same `[<a b>]` syntax and is maintained.

#![cfg_attr(not(test), no_std)]

/// Joins identifiers inside `[< >]` into one, exactly as `paste::paste!` did.
pub use pastey::paste;

#[cfg(test)]
mod tests {
    /// The two forms gemm and pulp use: joined names, and a case change.
    #[test]
    fn joins_names_like_paste_did() {
        crate::paste! {
            let [<soma _ f32>] = 2.0_f32;
            const [<LIMITE:upper>]: u8 = 7;
        }
        assert!((soma_f32 - 2.0).abs() < f32::EPSILON);
        assert_eq!(LIMITE, 7);
    }
}
