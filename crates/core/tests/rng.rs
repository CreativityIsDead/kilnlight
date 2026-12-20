use kilnlight_core::rng::SplitMix64;

#[test]
fn seed_zero_sequence_is_pinned() {
    let mut r = SplitMix64::new(0);
    assert_eq!(r.next_u64(), 0xe220a8397b1dcdaf);
    assert_eq!(r.next_u64(), 0x6e789e6aa1b965f4);
    assert_eq!(r.next_u64(), 0x06c45d188009454f);
    assert_eq!(r.next_u64(), 0xf88bb8a8724c81ec);
}

#[test]
fn below_never_reaches_n() {
    for n in 1..=2048u32 {
        let mut r = SplitMix64::new(n as u64);
        for _ in 0..4096 {
            assert!(r.below(n) < n);
        }
    }
}

#[test]
fn seeded_sequences_are_equal_and_distinct() {
    let mut a = SplitMix64::new(7);
    let mut b = SplitMix64::new(7);
    let mut c = SplitMix64::new(8);
    for _ in 0..1024 {
        assert_eq!(a.next_u64(), b.next_u64());
    }
    assert_ne!(a.next_u64(), c.next_u64());
}
