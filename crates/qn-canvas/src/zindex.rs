//! Fractional ordering keys: a key can always be made between two others,
//! so reordering one element never rewrites the rest. That keeps concurrent
//! edits from different people mergeable.

const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const BASE: usize = 62;

/// The value of one base-62 digit, or `None` if it is not one.
fn val(c: u8) -> Option<usize> {
    DIGITS.iter().position(|&d| d == c)
}

/// A key strictly between `a` and `b` (either may be open). `None` when
/// the inputs leave no room (such as `"a"` and `"a0"`) or aren't keys.
pub fn key_between(a: Option<&str>, b: Option<&str>) -> Option<String> {
    let a = a.unwrap_or("");
    if let Some(b) = b
        && a >= b
    {
        return None;
    }
    if !a
        .bytes()
        .chain(b.unwrap_or("").bytes())
        .all(|c| val(c).is_some())
    {
        return None;
    }
    let out = midpoint(a.as_bytes(), b.map(str::as_bytes))?;
    let s = String::from_utf8(out).ok()?;
    let ok = s.as_str() > a && b.is_none_or(|b| s.as_str() < b);
    ok.then_some(s)
}

/// The digits of a fraction strictly between `a` and `b` (open when
/// `None`): keeps their shared prefix, then picks the middle digit, or
/// recurses one digit deeper when the two are adjacent.
fn midpoint(a: &[u8], b: Option<&[u8]>) -> Option<Vec<u8>> {
    if let Some(b) = b {
        let mut n = 0;
        while n < b.len() && a.get(n).copied().unwrap_or(b'0') == b[n] {
            n += 1;
        }
        if n > 0 {
            let rest_a = if n <= a.len() { &a[n..] } else { &[][..] };
            let mut out = b[..n].to_vec();
            out.extend(midpoint(rest_a, Some(&b[n..]))?);
            return Some(out);
        }
    }
    let da = a.first().map_or(Some(0), |&c| val(c))?;
    let db = match b {
        Some(b) => val(*b.first()?)?,
        None => BASE,
    };
    if db > da + 1 {
        return Some(vec![DIGITS[(da + db).div_ceil(2)]]);
    }
    if let Some(b) = b
        && b.len() > 1
    {
        return Some(vec![b[0]]);
    }
    let mut out = vec![DIGITS[da]];
    out.extend(midpoint(if a.is_empty() { a } else { &a[1..] }, None)?);
    Some(out)
}

/// `n` evenly spread keys, for numbering a whole scene from scratch.
pub fn spread(n: usize) -> Vec<String> {
    let mut keys = Vec::with_capacity(n);
    let mut prev: Option<String> = None;
    for _ in 0..n {
        let k = key_between(prev.as_deref(), None).expect("open-ended key always exists");
        prev = Some(k.clone());
        keys.push(k);
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_order_and_fill_gaps() {
        let a = key_between(None, None).unwrap();
        let b = key_between(Some(&a), None).unwrap();
        let mid = key_between(Some(&a), Some(&b)).unwrap();
        assert!(a < mid && mid < b, "{a} {mid} {b}");
        let first = key_between(None, Some(&a)).unwrap();
        assert!(first < a);
        // Excalidraw-style keys work too.
        let m = key_between(Some("a0"), Some("a1")).unwrap();
        assert!(m.as_str() > "a0" && m.as_str() < "a1");
        assert!(key_between(Some("a"), Some("a0")).is_none());
        assert!(key_between(Some("b"), Some("a")).is_none());
    }

    #[test]
    fn repeated_insertion_stays_ordered() {
        let mut lo = key_between(None, None).unwrap();
        let hi = key_between(Some(&lo), None).unwrap();
        for _ in 0..200 {
            let m = key_between(Some(&lo), Some(&hi)).unwrap();
            assert!(lo < m && m < hi);
            lo = m;
        }
        let keys = spread(100);
        assert!(keys.windows(2).all(|w| w[0] < w[1]));
    }
}
