use kilnlight_core::compose::flatten;
use kilnlight_core::document::Document;
use kilnlight_io::png::{decode_png, encode_png};
use kilnlight_io::project::project_files;
use kilnlight_light::render::render_lit;
use kilnlight_lint::lint::lint_document;
use kilnlight_lint::report::CheckId;
use kilnlight_studio::blueprint::{
    BpLayer, CreatureForm, Flags, Headwear, Held, Outfit, Plane, Pose, PropForm, SkylineStyle,
    Source,
};
use kilnlight_studio::build::{build_document, build_project};
use kilnlight_studio::validate::{parse_and_validate, validate};
use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load(name: &str) -> kilnlight_studio::blueprint::Blueprint {
    parse_and_validate(
        &fs::read(root().join(format!("studio/blueprints/{name}.blueprint.json"))).unwrap(),
    )
    .unwrap()
}

fn assets() -> PathBuf {
    root().join("studio/assets")
}

fn built(name: &str) -> Document {
    build_document(&load(name), Some(&assets())).unwrap()
}

fn flatten_doc(doc: &Document, lit: bool) -> kilnlight_core::pixels::PixelBuffer {
    if lit {
        let lit_layers = render_lit(doc);
        let refs: Vec<_> = doc
            .layers
            .iter()
            .zip(&lit_layers)
            .filter(|(l, _)| l.visible)
            .map(|(l, p)| (p, l.opacity))
            .collect();
        flatten(doc.width, doc.height, &refs).unwrap()
    } else {
        let refs: Vec<_> = doc
            .layers
            .iter()
            .filter(|l| l.visible)
            .map(|l| (&l.pixels, l.opacity))
            .collect();
        flatten(doc.width, doc.height, &refs).unwrap()
    }
}

fn golden(name: &str, img: &kilnlight_core::pixels::PixelBuffer) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    let bytes = encode_png(img).unwrap();
    if std::env::var_os("KILN_BLESS").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &bytes).unwrap();
    }
    let committed = fs::read(&path).unwrap_or_default();
    assert_eq!(committed, bytes, "{name} differs; rerun with KILN_BLESS=1");
    let _ = decode_png(&bytes).unwrap();
}

#[test]
fn flags_follow_table() {
    let mut bp = load("blank");
    bp.canvas.width = 64;
    bp.canvas.height = 64;
    let kinds = [
        Source::Empty,
        Source::Sky {
            ramp: "gray".into(),
            bands: 3,
            accent: None,
            horizon: None,
            sun: None,
            clouds: 0,
            stars: 0,
        },
        Source::Skyline {
            ramp: "gray".into(),
            min_h: 8,
            max_h: 16,
            style: SkylineStyle::Hills,
        },
        Source::Water {
            ramp: "gray".into(),
            rect: [0, 40, 64, 24],
            glint: Some(32),
            accent: None,
        },
        Source::Ground {
            ramp: "gray".into(),
            rect: [0, 40, 64, 24],
            style: Default::default(),
        },
        Source::Pier {
            ramp: "gray".into(),
            x0: 0,
            x1: 63,
            y: 40,
            deck: 8,
            base: 60,
        },
        Source::BrickWall {
            ramp: "gray".into(),
            course_h: 4,
            brick_w: 8,
            rect: [0, 32, 64, 32],
        },
        Source::ArchWindows {
            ramp: "gray".into(),
            cols: 1,
            rows: 1,
            rect: [8, 8, 24, 24],
            round_top: true,
            style: None,
        },
        Source::WindowFrame {
            ramp: "gray".into(),
            cols: 1,
            rows: 1,
            rect: [8, 8, 24, 24],
            round_top: true,
            style: None,
        },
        Source::DomeRibs {
            ramp: "gray".into(),
            ribs: 4,
            rect: [8, 4, 48, 28],
        },
        Source::FloorTiles {
            ramp: "gray".into(),
            tile: 8,
            rect: [0, 40, 64, 24],
        },
        Source::Lantern {
            ramp: "gray".into(),
            x: 8,
            y: 8,
            count: 1,
            spacing: 8,
        },
        Source::ClockFace {
            ramp: "gray".into(),
            cx: 32,
            cy: 32,
            r: 10,
        },
        Source::Gear {
            ramp: "gray".into(),
            cx: 32,
            cy: 32,
            r: 12,
            teeth: 8,
        },
        Source::Railing {
            ramp: "gray".into(),
            y: 40,
            x0: 4,
            x1: 60,
            post_gap: 8,
        },
        Source::ForegroundFrame {
            ramp: "gray".into(),
            corners: 2,
            beam: true,
        },
        Source::Figure {
            ramp: "gray".into(),
            accent: "gray".into(),
            x: 32,
            y: 60,
            h: 40,
            pose: Pose::Stand,
            headwear: Headwear::Hood,
            held: Held::Lantern,
            trim: None,
            outfit: Outfit::Cloak,
            beard: false,
            flip: false,
        },
        Source::Creature {
            ramp: "gray".into(),
            accent: "gray".into(),
            x: 32,
            y: 60,
            h: 24,
            form: CreatureForm::Wolf,
            flip: false,
        },
        Source::Prop {
            ramp: "gray".into(),
            accent: "gray".into(),
            x: 32,
            y: 60,
            h: 30,
            form: PropForm::Campfire,
            flip: false,
        },
        Source::Foliage {
            ramp: "gray".into(),
            rect: [8, 8, 24, 32],
            form: kilnlight_studio::blueprint::FoliageForm::Pot,
        },
        Source::Tree {
            ramp: "gray".into(),
            x: 32,
            y: 48,
            h: 24,
        },
        Source::Stairs {
            ramp: "gray".into(),
            rect: [8, 24, 40, 32],
            spiral: false,
        },
        Source::Bookshelf {
            ramp: "gray".into(),
            rect: [8, 8, 40, 40],
        },
        Source::Hearth {
            ramp: "gray".into(),
            rect: [16, 24, 32, 28],
        },
        Source::Rain {
            ramp: "gray".into(),
            density: 8,
        },
        Source::AlleyWalls {
            ramp: "gray".into(),
            rect: [0, 8, 64, 48],
        },
        Source::Torii {
            ramp: "gray".into(),
            rect: [16, 16, 32, 32],
        },
    ];
    for (i, source) in kinds.into_iter().enumerate() {
        let expect = source.default_flags();
        bp.layers = vec![BpLayer {
            id: format!("l{i}"),
            plane: Plane::MidArchitecture,
            depth: Some(100),
            flags: Flags::default(),
            source,
        }];
        let doc = build_document(&bp, Some(&assets())).unwrap();
        let l = &doc.layers[0];
        assert_eq!(
            (
                l.casts_shadow,
                l.receives_shadow,
                l.is_aperture_mask,
                l.is_emissive
            ),
            expect,
            "kind {i}"
        );
    }
    bp.layers = vec![BpLayer {
        id: "over".into(),
        plane: Plane::MidArchitecture,
        depth: Some(100),
        flags: Flags {
            casts_shadow: Some(true),
            ..Flags::default()
        },
        source: Source::Sky {
            ramp: "gray".into(),
            bands: 2,
            accent: None,
            horizon: None,
            sun: None,
            clouds: 0,
            stars: 0,
        },
    }];
    let doc = build_document(&bp, Some(&assets())).unwrap();
    assert!(doc.layers[0].casts_shadow);
}

#[test]
fn deterministic_bytes() {
    let a = project_files(&built("victorian-greenhouse")).unwrap();
    let b = project_files(&built("victorian-greenhouse")).unwrap();
    assert_eq!(a, b);
}

#[test]
fn layer_isolation() {
    let mut bp = load("clocktower-interior");
    let before = project_files(&build_document(&bp, Some(&assets())).unwrap()).unwrap();
    if let Source::Gear { teeth, .. } = &mut bp
        .layers
        .iter_mut()
        .find(|l| l.id == "gear-a")
        .unwrap()
        .source
    {
        *teeth = 12;
    }
    let after = project_files(&build_document(&bp, Some(&assets())).unwrap()).unwrap();
    for ((pa, ba), (pb, bb)) in before.iter().zip(&after) {
        assert_eq!(pa, pb);
        if pa == "layers/gear-a.png" {
            assert_ne!(ba, bb);
        } else {
            assert_eq!(ba, bb, "{pa} changed");
        }
    }
}

#[test]
fn lint_clean() {
    for name in [
        "victorian-greenhouse",
        "clocktower-interior",
        "tavern",
        "shrine",
        "rainy-alley",
    ] {
        let doc = built(name);
        let report = lint_document(&doc).unwrap();
        let stray = report
            .checks
            .iter()
            .find(|c| c.id == CheckId::StrayPixel)
            .unwrap();
        if report.summary.errors != 0 || stray.measured != 0 {
            eprintln!("{name} lint: {report:?}");
        }
        assert_eq!(report.summary.errors, 0, "{name} palette_fit");
        assert_eq!(stray.measured, 0, "{name} stray pixels");
    }
}

#[test]
fn golden_unlit() {
    golden(
        "greenhouse-unlit.png",
        &flatten_doc(&built("victorian-greenhouse"), false),
    );
    golden(
        "clocktower-unlit.png",
        &flatten_doc(&built("clocktower-interior"), false),
    );
}

#[test]
fn golden_lit() {
    golden(
        "greenhouse-lit.png",
        &flatten_doc(&built("victorian-greenhouse"), true),
    );
    golden(
        "clocktower-lit.png",
        &flatten_doc(&built("clocktower-interior"), true),
    );
}

#[test]
fn aperture_feeds_shafts() {
    let doc = built("victorian-greenhouse");
    let with = flatten_doc(&doc, true);
    let mut open = doc.clone();
    open.layers
        .iter_mut()
        .find(|l| l.name == "glass-dome")
        .unwrap()
        .is_aperture_mask = false;
    assert_ne!(with.as_bytes(), flatten_doc(&open, true).as_bytes());
}

/// The template itself keeps its approved picture; a copy with `air_lift` and wide beams shows them.
#[test]
fn air_lift_shows_the_greenhouse_shafts() {
    let mut doc = built("victorian-greenhouse");
    for s in &mut doc.lights.shafts {
        (s.spread, s.length, s.intensity) = (40, 420, 255);
    }
    let shown = |doc: &Document| {
        let mut dark = doc.clone();
        dark.lights.shafts.clear();
        // Motes gather in the beams; only the beams count here.
        let [a, b] = [doc, &dark].map(|d| {
            let mut d = d.clone();
            d.lights.dust.enabled = false;
            flatten_doc(&d, true)
        });
        a.as_bytes().chunks(4).zip(b.as_bytes().chunks(4)).filter(|(p, q)| p != q).count()
    };
    let before = shown(&doc);
    doc.lights.air_lift = true;
    let after = shown(&doc);
    assert!(before < 1_000 && after >= 20_000, "{before} {after}");
}

#[test]
fn bad_ramp_rejected_before_build() {
    let mut bp = load("victorian-greenhouse");
    if let Source::Sky { ramp, .. } = &mut bp.layers[0].source {
        *ramp = "nope".into();
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/.studio-test-output/bad-ramp");
    let _ = fs::remove_dir_all(&dir);
    let err = build_project(&bp, None, &dir, false).unwrap_err();
    assert_eq!(err.code, "E_BP_RAMP");
    assert!(!dir.exists());
}

#[test]
fn painted_layers_are_lit_evenly() {
    // Key light only: a painted full-canvas layer must not get bevelled edges or silhouette shading.
    let bp = parse_and_validate(
        &fs::read(root().join("studio/scenes/pirate-cove.base.blueprint.json")).unwrap(),
    )
    .unwrap();
    let doc = build_document(&bp, None).unwrap();
    for (layer, lit) in doc.layers.iter().zip(render_lit(&doc)) {
        assert!(
            layer.normal_pixels.is_some(),
            "{} has no normals",
            layer.name
        );
        assert_eq!(lit, layer.pixels, "{} is shaded by its outline", layer.name);
    }
}

fn with_source(w: u32, h: u32, source: Source) -> kilnlight_studio::blueprint::Blueprint {
    let mut bp = load("blank");
    bp.canvas.width = w;
    bp.canvas.height = h;
    bp.layers = vec![BpLayer {
        id: "probe".into(),
        plane: Plane::MidProps,
        depth: None,
        flags: Flags::default(),
        source,
    }];
    bp
}

fn errors_of(bp: &kilnlight_studio::blueprint::Blueprint) -> Vec<(&'static str, String)> {
    validate(bp).into_iter().map(|e| (e.code, e.path)).collect()
}

#[test]
fn extreme_water_ground_and_pier_inputs_build_or_are_rejected() {
    let water = |rect, glint| Source::Water {
        ramp: "gray".into(),
        rect,
        glint,
        accent: None,
    };
    let ground = |rect| Source::Ground {
        ramp: "gray".into(),
        rect,
        style: Default::default(),
    };
    let pier = |x0, x1, y, deck, base| Source::Pier {
        ramp: "gray".into(),
        x0,
        x1,
        y,
        deck,
        base,
    };
    for (w, h) in [(32, 32), (1024, 1024)] {
        let good = [
            water([0, 0, 1, 8], Some(0)),
            water([w - 1, h - 8, 1, 8], Some(w - 1)),
            water([0, 0, w, h], Some(0)),
            water([w - 1, 0, 1, h], Some(0)),
            ground([w - 1, h - 8, 1, 8]),
            ground([0, 0, w, h]),
            pier(0, 1, h - 12, 6, h - 1),
            pier(w - 2, w - 1, 0, 6, 11),
            pier(0, w - 1, 0, (h - 6) as u16, h - 1),
        ];
        for source in good {
            let bp = with_source(w, h, source.clone());
            assert!(errors_of(&bp).is_empty(), "{source:?} {:?}", errors_of(&bp));
            build_document(&bp, None).unwrap();
        }
    }
    let bad = [
        water([0, 0, 0, 8], None),
        water([0, 0, u32::MAX, 8], None),
        water([0, 0, 32, 8], Some(32)),
        water([0, 0, 32, 8], Some(1 << 31)),
        ground([0, 25, 32, 8]),
        pier(1, 1, 0, 6, 31),
        pier(0, 32, 0, 6, 31),
        pier(0, 1, u32::MAX, 6, 31),
        pier(0, 1, 0, u16::MAX, 31),
        pier(0, 1, 0, 6, 32),
    ];
    for source in bad {
        let errors = errors_of(&with_source(32, 32, source.clone()));
        assert!(
            errors.iter().any(|(code, _)| *code == "E_BP_BBOX"),
            "{source:?}"
        );
    }
}

#[test]
fn a_missing_optional_ramp_points_at_its_field() {
    let none = || Some("nope".to_string());
    let cases = [
        (
            "accent",
            Source::Sky {
                ramp: "gray".into(),
                bands: 3,
                accent: none(),
                horizon: None,
                sun: None,
                clouds: 0,
                stars: 0,
            },
        ),
        (
            "accent",
            Source::Water {
                ramp: "gray".into(),
                rect: [0, 0, 32, 8],
                glint: None,
                accent: none(),
            },
        ),
        (
            "trim",
            Source::Figure {
                ramp: "gray".into(),
                accent: "gray".into(),
                x: 16,
                y: 30,
                h: 24,
                pose: Pose::Stand,
                headwear: Headwear::None,
                held: Held::None,
                trim: none(),
                outfit: Outfit::Plain,
                beard: false,
                flip: false,
            },
        ),
    ];
    for (field, source) in cases {
        assert_eq!(
            errors_of(&with_source(32, 32, source)),
            vec![("E_BP_RAMP", format!("/layers/0/source/{field}"))]
        );
    }
}

#[test]
fn every_shipped_blueprint_still_validates_and_builds() {
    let mut count = 0;
    for entry in fs::read_dir(root().join("studio/blueprints")).unwrap() {
        let path = entry.unwrap().path();
        let bp = parse_and_validate(&fs::read(&path).unwrap())
            .unwrap_or_else(|e| panic!("{path:?}: {e:?}"));
        build_document(&bp, Some(&assets())).unwrap_or_else(|e| panic!("{path:?}: {e:?}"));
        count += 1;
    }
    assert!(count >= 6);
}

#[test]
fn a_layer_out_of_reach_of_the_lamps_is_lit_as_without_them() {
    use kilnlight_core::lights::{BloomConfig, PointLight};
    let bytes = fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../studio/blueprints/tavern.blueprint.json")).unwrap();
    let bp = parse_and_validate(&bytes).unwrap();
    let mut doc = kilnlight_studio::build::build_document(&bp, None).unwrap();
    let lamp = PointLight { x: 40, y: 40, height: 30, radius: 200, color: doc.palette.colors()[0], intensity: 255 };
    doc.lights.points = vec![lamp];
    doc.lights.bloom = BloomConfig { enabled: false, ..doc.lights.bloom.clone() };
    let mut dark = doc.clone();
    dark.lights.points.clear();
    let (lit, unlit) = (render_lit(&doc), render_lit(&dark));
    let reached = (0..doc.layers.len()).find(|&i| lit[i] != unlit[i]).expect("the lamp lights something");
    doc.layers[reached].no_point_light = true;
    assert_eq!(render_lit(&doc)[reached], unlit[reached]);
}
