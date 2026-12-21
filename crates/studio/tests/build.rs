use kilnlight_core::compose::flatten;
use kilnlight_core::document::Document;
use kilnlight_io::png::{decode_png, encode_png};
use kilnlight_io::project::project_files;
use kilnlight_light::render::render_lit;
use kilnlight_lint::lint::lint_document;
use kilnlight_lint::report::CheckId;
use kilnlight_studio::blueprint::{BpLayer, Flags, Plane, Source};
use kilnlight_studio::build::{build_document, build_project};
use kilnlight_studio::validate::parse_and_validate;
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
        },
        Source::Skyline {
            ramp: "gray".into(),
            min_h: 8,
            max_h: 16,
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
        Source::Water {
            ramp: "gray".into(),
            rect: [8, 40, 48, 16],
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
