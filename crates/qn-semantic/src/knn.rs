//! Comparing a query vector with every stored vector.
//!
//! All vectors are normalized to length 1, so their dot product is the
//! cosine of the angle between them: 1 means the same direction (the same
//! meaning), 0 unrelated. Comparing with every vector is exact and, at the
//! size of a personal vault, fast: 15 000 passages of 384 numbers are about
//! six million multiplications, a few milliseconds.

/// Dot product of two vectors of the same length.
pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Scales a vector to length 1, in place. A zero vector stays zero.
pub fn normalize(v: &mut [f32]) {
    let n = dot(v, v).sqrt();
    if n > 0.0 {
        for x in v.iter_mut() {
            *x /= n;
        }
    }
}

/// The `k` items most similar to `query`, best first, as (index, score).
pub fn top_k<'a>(
    query: &[f32],
    items: impl IntoIterator<Item = &'a [f32]>,
    k: usize,
) -> Vec<(usize, f32)> {
    let mut scored: Vec<(usize, f32)> = items
        .into_iter()
        .enumerate()
        .filter(|(_, v)| v.len() == query.len())
        .map(|(i, v)| (i, dot(query, v)))
        .collect();
    let by_score = |a: &(usize, f32), b: &(usize, f32)| b.1.total_cmp(&a.1);
    if scored.len() > k && k > 0 {
        scored.select_nth_unstable_by(k - 1, by_score);
        scored.truncate(k);
    }
    scored.sort_by(by_score);
    scored.truncate(k);
    scored
}

/// Vectors as stored: little-endian f32s.
pub fn to_bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// A stored vector read back from little-endian f32s; trailing bytes that make no
/// whole number are ignored.
pub fn from_bytes(b: &[u8]) -> Vec<f32> {
    let (whole, _rest) = b.as_chunks::<4>();
    whole.iter().map(|c| f32::from_le_bytes(*c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_by_cosine_and_keeps_k() {
        let q = [1.0, 0.0];
        let items: Vec<Vec<f32>> = vec![
            vec![0.0, 1.0],
            vec![0.8, 0.6],
            vec![1.0, 0.0],
            vec![-1.0, 0.0],
        ];
        let top = top_k(&q, items.iter().map(Vec::as_slice), 2);
        assert_eq!(top.iter().map(|t| t.0).collect::<Vec<_>>(), vec![2, 1]);
    }

    #[test]
    fn bytes_roundtrip() {
        let v = vec![0.25f32, -1.5, 3.0];
        assert_eq!(from_bytes(&to_bytes(&v)), v);
    }
}
