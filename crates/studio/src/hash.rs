/// FNV-1a 64: stable across OSes; used for per-layer seeds and snapshot/diff digests (not security).
///
/// ```
/// use kilnlight_studio::hash::fnv1a64;
/// assert_eq!(fnv1a64(&[b"a"]), fnv1a64(&[b"a"]));
/// assert_ne!(fnv1a64(&[b"a"]), fnv1a64(&[b"b"]));
/// ```
pub fn fnv1a64(parts: &[&[u8]]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for p in parts {
        for b in *p {
            h = (h ^ u64::from(*b)).wrapping_mul(0x100000001b3);
        }
        h = (h ^ 0xff).wrapping_mul(0x100000001b3);
    }
    h
}
