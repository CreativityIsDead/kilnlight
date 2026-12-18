use kilnlight_core::color::Rgba8;
use kilnlight_core::lights::{KeyLight, Lights, PointLight};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_light::normals::{FLAT, derive_normals};
use kilnlight_light::shade::{FULL, shade};

const WHITE: Rgba8 = Rgba8 {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};

/// 4 x 1 opaque strip with distinct channel values, and a flat (viewer-facing) normal strip.
fn base() -> (PixelBuffer, PixelBuffer) {
    let bytes = (0..16u8)
        .map(|i| if i % 4 == 3 { 255 } else { i * 16 + 15 })
        .collect();
    let flat = [FLAT.r, FLAT.g, FLAT.b, FLAT.a].repeat(4);
    (
        PixelBuffer::from_raw(4, 1, bytes).unwrap(),
        PixelBuffer::from_raw(4, 1, flat).unwrap(),
    )
}

fn lights(ambient: u8) -> Lights {
    Lights {
        ambient,
        ..Lights::default()
    }
}

fn key(direction: [i16; 3]) -> Option<KeyLight> {
    Some(KeyLight {
        direction,
        color: WHITE,
        intensity: 255,
    })
}

/// Expected channel for a factor, using the documented rounding.
fn scaled(c: u8, factor: i64) -> u8 {
    ((i64::from(c) * factor + FULL / 2) / FULL) as u8
}

#[test]
fn ambient_only_scales_base() {
    let (b, n) = base();
    let lit = shade(&b, &n, &lights(128), 4);
    let want: Vec<u8> = b
        .as_bytes()
        .chunks(4)
        .flat_map(|p| {
            [
                scaled(p[0], 128 * 255),
                scaled(p[1], 128 * 255),
                scaled(p[2], 128 * 255),
                p[3],
            ]
        })
        .collect();
    assert_eq!(lit.as_bytes(), want);
}

#[test]
fn key_light_facing_flat_normal_gives_full_light() {
    let (b, n) = base();
    let l = Lights {
        key: key([0, 0, 1]),
        ..lights(0)
    };
    assert_eq!(shade(&b, &n, &l, 4), b);
}

#[test]
fn back_facing_key_light_adds_nothing() {
    let (b, n) = base();
    let l = Lights {
        key: key([0, 0, -1]),
        ..lights(40)
    };
    assert_eq!(shade(&b, &n, &l, 4), shade(&b, &n, &lights(40), 4));
}

#[test]
fn point_light_falls_off_and_stops_at_its_radius() {
    let (b, n) = base();
    let point = |x| PointLight {
        x,
        y: 0,
        height: 0,
        radius: 3,
        color: WHITE,
        intensity: 255,
    };
    let far = Lights {
        points: vec![point(9)],
        ..lights(10)
    };
    assert_eq!(shade(&b, &n, &far, 4), shade(&b, &n, &lights(10), 4));
    // Light at the left edge, raised: the nearer pixel is brighter.
    let near = Lights {
        points: vec![PointLight {
            height: 2,
            ..point(0)
        }],
        ..lights(0)
    };
    let grey = PixelBuffer::from_raw(2, 1, vec![200; 8]).unwrap();
    let lit = shade(&grey, &derive_normals(&grey, 2), &near, 2);
    assert!(lit.get(0, 0).unwrap().r > lit.get(1, 0).unwrap().r);
}

#[test]
fn point_lights_repeat_in_every_frame() {
    let b = PixelBuffer::from_raw(4, 1, vec![200; 16]).unwrap();
    let n = derive_normals(&b, 2);
    let l = Lights {
        points: vec![PointLight {
            x: 0,
            y: 0,
            height: 1,
            radius: 4,
            color: WHITE,
            intensity: 200,
        }],
        ..lights(20)
    };
    let lit = shade(&b, &n, &l, 2);
    assert_eq!(lit.get(0, 0), lit.get(2, 0));
    assert_eq!(lit.get(1, 0), lit.get(3, 0));
}

#[test]
fn bands_limit_distinct_factors() {
    // A white gradient of normals from a derived 13 x 13 disc gives many factors; 3 bands allow at most 4.
    let mut b = PixelBuffer::new(13, 13).unwrap();
    for y in 0..13i32 {
        for x in 0..13i32 {
            if (x - 6).pow(2) + (y - 6).pow(2) <= 36 {
                b.set(x as u32, y as u32, WHITE).unwrap();
            }
        }
    }
    let n = derive_normals(&b, 13);
    let banded = Lights {
        key: key([-1, 1, 1]),
        bands: 3,
        ..lights(0)
    };
    let mut values: Vec<u8> = shade(&b, &n, &banded, 13)
        .as_bytes()
        .chunks(4)
        .filter(|p| p[3] != 0)
        .map(|p| p[0])
        .collect();
    values.sort();
    values.dedup();
    assert!(values.len() <= 4 && values.len() >= 2, "{values:?}");
}

#[test]
fn transparent_pixels_stay_untouched() {
    let b = PixelBuffer::from_raw(2, 1, vec![10, 20, 30, 0, 40, 50, 60, 0]).unwrap();
    let l = Lights {
        key: key([1, 1, 1]),
        ..lights(0)
    };
    assert_eq!(shade(&b, &derive_normals(&b, 2), &l, 2), b);
}
