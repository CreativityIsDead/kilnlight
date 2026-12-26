//! The rebuilt template scenes in `studio/scenes/<name>/` keep passing the gates they were accepted with.
use kilnlight_lint::lint::lint_document;
use kilnlight_studio::build::build_document;
use kilnlight_studio::critic::lighting_effect_failures;
use kilnlight_studio::scene::{base_from_look, check_scene, plan_scene};
use kilnlight_studio::validate_scene::load_scene;
use std::path::Path;

/// Folder, and whether its brief asks for sunbeams and for glowing lamps.
const SCENES: [(&str, bool, bool); 7] = [
    ("greenhouse", true, true),
    ("clocktower", true, true),
    ("tavern", false, true),
    ("shrine", false, true),
    ("alley", false, true),
    ("library", true, true),
    ("blank", false, false),
];

#[test]
fn rebuilt_templates_pass_their_gates() {
    let mut dark = Vec::new();
    for (name, shafts, glow) in SCENES {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../studio/scenes/{name}/scene.json"));
        let spec = load_scene(&path, None).unwrap();
        let bp = plan_scene(&spec, &base_from_look(&spec).unwrap(), None).unwrap();
        let report = check_scene(&spec, &bp, None).unwrap();
        assert_eq!(report["passed"], true, "{name}: {report}");

        let doc = build_document(&bp, None).unwrap();
        let lint = lint_document(&doc).unwrap().summary;
        assert_eq!((lint.errors, lint.warnings), (0, 0), "{name}: lint");

        // Without these two, a scene that drops its beams or lamps would pass the check below.
        if shafts {
            assert!(
                bp.lighting.air_lift && bp.lighting.shafts.iter().any(|s| s.intensity > 0),
                "{name}: no shafts"
            );
        }
        if glow {
            assert!(
                bp.lighting.bloom.enabled && doc.layers.iter().any(|l| l.visible && l.is_emissive),
                "{name}: no glow"
            );
        }
        dark.extend(lighting_effect_failures(&bp, &doc).into_iter().map(|f| format!("{name}: {f}")));
    }
    assert_eq!(dark, [""; 0]);
}
