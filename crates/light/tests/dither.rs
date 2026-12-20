use kilnlight_core::lights::Dither;
use kilnlight_light::dither::threshold;
use std::collections::BTreeSet;

#[test]
fn none_is_zero_everywhere() {
    for y in 0..4 {
        for x in 0..4 {
            assert_eq!(threshold(Dither::None, x, y), 0);
        }
    }
}

#[test]
fn bayer2_is_a_centred_two_by_two_pattern() {
    let mut vals = Vec::new();
    for y in 0..2 {
        for x in 0..2 {
            vals.push(threshold(Dither::Bayer2, x, y));
        }
    }
    vals.sort();
    assert_eq!(vals, vec![-95, -31, 31, 95]);
    assert_eq!(vals.iter().sum::<i32>(), 0);
}

#[test]
fn bayer4_has_sixteen_distinct_centred_values() {
    let mut vals = Vec::new();
    for y in 0..4 {
        for x in 0..4 {
            vals.push(threshold(Dither::Bayer4, x, y));
        }
    }
    assert!(vals.iter().all(|v| v.abs() <= 127));
    assert_eq!(vals.iter().sum::<i32>(), 0);
    assert_eq!(vals.iter().collect::<BTreeSet<_>>().len(), 16);
}

#[test]
fn patterns_repeat_with_their_period() {
    for y in 0..8 {
        for x in 0..8 {
            assert_eq!(
                threshold(Dither::Bayer2, x, y),
                threshold(Dither::Bayer2, x + 2, y + 2)
            );
            assert_eq!(
                threshold(Dither::Bayer4, x, y),
                threshold(Dither::Bayer4, x + 4, y + 4)
            );
        }
    }
}
