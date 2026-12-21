use kilnlight_core::lights::Lights;

#[test]
fn missing_fields_take_defaults() {
    let l: Lights = serde_json::from_str("{}").unwrap();
    assert_eq!(l, Lights::default());
    assert_eq!(
        (l.ambient, l.bands, l.key, l.points.len()),
        (64, 0, None, 0)
    );
}

#[test]
fn missing_rim_defaults_to_zero() {
    let l: Lights = serde_json::from_str("{}").unwrap();
    assert_eq!(l.rim, 0);
    let json = serde_json::to_string(&Lights::default()).unwrap();
    assert!(!json.contains("rim"), "{json}");
}

#[test]
fn default_lights_omit_snap_and_dither() {
    let json = serde_json::to_string(&Lights::default()).unwrap();
    assert!(!json.contains("snap") && !json.contains("dither"), "{json}");
}

#[test]
fn snap_and_dither_deserialise_and_unknown_snap_is_rejected() {
    use kilnlight_core::lights::{Dither, SnapMode};
    let l: Lights = serde_json::from_str(r#"{"snap":"oklab","dither":"bayer2"}"#).unwrap();
    assert_eq!((l.snap, l.dither), (SnapMode::Oklab, Dither::Bayer2));
    assert!(serde_json::from_str::<Lights>(r#"{"snap":"hsv"}"#).is_err());
}

#[test]
fn validate_rejects_zero_key_direction() {
    use kilnlight_core::color::Rgba8;
    use kilnlight_core::lights::KeyLight;
    let mut l = Lights::default();
    assert!(l.validate().is_ok());
    l.key = Some(KeyLight {
        direction: [0, 0, 0],
        color: Rgba8 {
            r: 1,
            g: 2,
            b: 3,
            a: 255,
        },
        intensity: 1,
    });
    assert_eq!(l.validate().unwrap_err().code(), "E_INVALID_DOCUMENT");
}

#[test]
fn preset_names_follow_the_slug_rule() {
    use kilnlight_core::lights::valid_preset_name;
    assert!(valid_preset_name("hit-flash"));
    assert!(!valid_preset_name("Hit"));
    assert!(!valid_preset_name(""));
    assert!(valid_preset_name(&"a".repeat(32)));
    assert!(!valid_preset_name(&"a".repeat(33)));
}

#[test]
fn cinematic_rules_name_their_field() {
    use kilnlight_core::lights::{BloomConfig, DepthHaze, DustMotes, LightShaft, ShadowConfig};
    let shaft = LightShaft::default();
    let cases: Vec<(Lights, &str)> = vec![
        (
            Lights {
                shafts: vec![LightShaft {
                    spread: 91,
                    ..shaft.clone()
                }],
                ..Lights::default()
            },
            "lights.shafts[0].spread",
        ),
        (
            Lights {
                shafts: vec![LightShaft {
                    direction: [0, 0],
                    ..shaft.clone()
                }],
                ..Lights::default()
            },
            "lights.shafts[0].direction",
        ),
        (
            Lights {
                shafts: vec![LightShaft {
                    length: 0,
                    ..shaft.clone()
                }],
                ..Lights::default()
            },
            "lights.shafts[0].length",
        ),
        (
            Lights {
                shafts: vec![LightShaft {
                    origin: [1_000_001, 0],
                    ..shaft.clone()
                }],
                ..Lights::default()
            },
            "lights.shafts[0].origin",
        ),
        (
            Lights {
                shafts: vec![LightShaft {
                    depth_range: [9, 3],
                    ..shaft.clone()
                }],
                ..Lights::default()
            },
            "lights.shafts[0].depth_range",
        ),
        (
            Lights {
                haze: DepthHaze {
                    near: 200,
                    far: 100,
                    ..DepthHaze::default()
                },
                ..Lights::default()
            },
            "lights.haze.near",
        ),
        (
            Lights {
                bloom: BloomConfig {
                    radius: 17,
                    ..BloomConfig::default()
                },
                ..Lights::default()
            },
            "lights.bloom.radius",
        ),
        (
            Lights {
                dust: DustMotes {
                    count: 2049,
                    ..DustMotes::default()
                },
                ..Lights::default()
            },
            "lights.dust.count",
        ),
        (
            Lights {
                dust: DustMotes {
                    depth_range: [5, 1],
                    ..DustMotes::default()
                },
                ..Lights::default()
            },
            "lights.dust.depth_range",
        ),
        (
            Lights {
                shadows: ShadowConfig {
                    max_distance: 513,
                    ..ShadowConfig::default()
                },
                ..Lights::default()
            },
            "lights.shadows.max_distance",
        ),
    ];
    for (lights, path) in cases {
        let msg = lights.validate().unwrap_err().to_string();
        assert!(msg.contains(path), "{msg}");
    }
}

#[test]
fn eight_shafts_pass_and_nine_fail() {
    use kilnlight_core::lights::LightShaft;
    let eight = Lights {
        shafts: vec![LightShaft::default(); 8],
        ..Lights::default()
    };
    assert!(eight.validate().is_ok());
    let nine = Lights {
        shafts: vec![LightShaft::default(); 9],
        ..Lights::default()
    };
    assert!(
        nine.validate()
            .unwrap_err()
            .to_string()
            .contains("lights.shafts")
    );
}

#[test]
fn partial_wire_structs_take_their_defaults() {
    use kilnlight_core::lights::{BloomConfig, LightShaft};
    let s: LightShaft = serde_json::from_str("{}").unwrap();
    assert_eq!(s, LightShaft::default());
    let b: BloomConfig = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
    assert!(b.enabled && b.radius == 3 && b.bands == 3);
}
