use kilnlight_core::color::Rgba8;
use kilnlight_core::font::{draw_text, glyph, text_width};
use kilnlight_core::pixels::PixelBuffer;

const WHITE: Rgba8 = Rgba8 {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};
const DEFINED: &str = "abcdefghijklmnopqrstuvwxyz0123456789-_";

#[test]
fn glyph_table_basics() {
    assert_eq!(glyph('a'), [0b010, 0b101, 0b111, 0b101, 0b101]);
    assert_eq!(glyph('A'), glyph('a'));
    assert_eq!(glyph('é'), [0b111; 5]);
    assert_eq!(glyph('?'), [0b111; 5]);
}

#[test]
fn glyph_rows_fit_three_columns_and_are_distinct() {
    let all: Vec<[u8; 5]> = DEFINED.chars().map(glyph).collect();
    assert!(all.iter().all(|g| g.iter().all(|row| *row < 8)));
    for i in 0..all.len() {
        for j in i + 1..all.len() {
            assert_ne!(
                all[i],
                all[j],
                "{} and {}",
                DEFINED.chars().nth(i).unwrap(),
                DEFINED.chars().nth(j).unwrap()
            );
        }
    }
}

#[test]
fn text_width_counts_one_pixel_between_glyphs() {
    assert_eq!(text_width(""), 0);
    assert_eq!(text_width("ab"), 7);
}

#[test]
fn draw_text_clips_at_the_buffer_edge() {
    let mut img = PixelBuffer::new(4, 5).unwrap();
    let before = img.as_bytes().len();
    draw_text(&mut img, 2, 0, "a", WHITE);
    assert_eq!(img.get(3, 0), Some(WHITE));
    assert_eq!(img.get(2, 2), Some(WHITE));
    assert_eq!(img.get(3, 2), Some(WHITE));
    assert_eq!(img.get(2, 0).unwrap().a, 0);
    assert_eq!(img.as_bytes().len(), before);
}

#[test]
fn draw_text_far_outside_does_not_panic() {
    let mut img = PixelBuffer::new(4, 5).unwrap();
    draw_text(&mut img, u32::MAX, u32::MAX, "abc", WHITE);
    assert!(img.as_bytes().iter().all(|b| *b == 0));
}

#[test]
fn draw_text_is_deterministic() {
    let draw = || {
        let mut img = PixelBuffer::new(40, 7).unwrap();
        draw_text(&mut img, 1, 1, "hit-flash_9", WHITE);
        img.into_bytes()
    };
    assert_eq!(draw(), draw());
}
