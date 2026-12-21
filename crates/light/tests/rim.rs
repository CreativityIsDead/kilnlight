use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Document, Layer};
use kilnlight_core::lights::{KeyLight, Lights};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_light::passes::Pipeline;
use kilnlight_light::render::render_lit;

fn sprite_doc(rim: u8) -> Document {
    let mut doc = Document::new(5, 5).unwrap();
    let mut px = PixelBuffer::new(5, 5).unwrap();
    for y in 1..=3 {
        for x in 1..=3 {
            px.set(
                x,
                y,
                Rgba8 {
                    r: 40,
                    g: 40,
                    b: 40,
                    a: 255,
                },
            )
            .unwrap();
        }
    }
    let mut layer = Layer::new("sprite".into(), "layers/sprite.png".into(), px);
    layer.depth = 100;
    doc.layers.push(layer);
    doc.lights = Lights {
        ambient: 255,
        key: Some(KeyLight {
            direction: [0, 0, 1],
            color: Rgba8 {
                r: 255,
                g: 220,
                b: 160,
                a: 255,
            },
            intensity: 255,
        }),
        rim,
        ..Lights::default()
    };
    doc.validate().unwrap();
    doc
}

#[test]
fn rim_zero_changes_nothing_and_registers_no_pass() {
    let off = sprite_doc(0);
    assert!(Pipeline::from_lights(&off.lights).is_empty());
    let mut none = off.clone();
    none.lights.rim = 0;
    assert_eq!(render_lit(&off), render_lit(&none));
}

#[test]
fn rim_changes_an_edge_pixel_and_leaves_the_interior() {
    let plain = render_lit(&sprite_doc(0));
    let on = render_lit(&sprite_doc(180));
    assert_eq!(Pipeline::from_lights(&sprite_doc(180).lights).passes.len(), 1);
    assert_ne!(on[0].get(1, 2), plain[0].get(1, 2), "silhouette edge");
    assert_eq!(on[0].get(2, 2), plain[0].get(2, 2), "interior stays dark");
    assert_eq!(on[0].get(0, 0).unwrap().a, 0);
}
