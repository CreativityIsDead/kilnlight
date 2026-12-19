use kilnlight_core::color::Rgba8;
use kilnlight_core::document::Document;
use kilnlight_core::ops::{Op, PixelEdit, apply};
use kilnlight_core::palette::Palette;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_lint::lint::{lint, lint_document};
use kilnlight_lint::report::{CheckId, MAX_REGIONS, Status};

const RED: Rgba8 = Rgba8 {
    r: 255,
    g: 0,
    b: 0,
    a: 255,
};

fn status(r: &kilnlight_lint::report::LintReport, id: CheckId) -> Status {
    r.checks.iter().find(|c| c.id == id).unwrap().status
}

fn doc_with_dot(visible: bool) -> Document {
    let doc = Document::new(4, 4).unwrap();
    let doc = apply(
        &doc,
        &Op::AddLayer {
            name: "dot".into(),
            index: None,
        },
    )
    .unwrap();
    let doc = apply(
        &doc,
        &Op::SetPixels {
            layer: "dot".into(),
            frame: 0,
            pixels: vec![PixelEdit {
                x: 1,
                y: 1,
                color: RED,
            }],
        },
    )
    .unwrap();
    apply(
        &doc,
        &Op::SetLayerVisible {
            name: "dot".into(),
            visible,
        },
    )
    .unwrap()
}

#[test]
fn rejects_zero_frame_width() {
    let err = lint(&PixelBuffer::new(4, 4).unwrap(), 0, None).unwrap_err();
    assert_eq!(err.code(), "E_ZERO_SIZE");
}

#[test]
fn rejects_strip_that_is_not_whole_frames() {
    let err = lint(&PixelBuffer::new(5, 4).unwrap(), 2, None).unwrap_err();
    assert_eq!(err.code(), "E_INVALID_DOCUMENT");
}

#[test]
fn document_lint_sees_visible_layers() {
    let r = lint_document(&doc_with_dot(true)).unwrap();
    assert_eq!(status(&r, CheckId::StrayPixel), Status::Fail);
}

#[test]
fn document_lint_ignores_hidden_layers() {
    let r = lint_document(&doc_with_dot(false)).unwrap();
    assert_eq!(status(&r, CheckId::StrayPixel), Status::Pass);
}

#[test]
fn document_lint_uses_the_document_palette() {
    let doc = doc_with_dot(true);
    assert_eq!(
        status(&lint_document(&doc).unwrap(), CheckId::PaletteFit),
        Status::Skipped
    );
    let blue = Palette::new(vec![Rgba8 {
        r: 0,
        g: 0,
        b: 255,
        a: 255,
    }])
    .unwrap();
    let doc = apply(&doc, &Op::SetPalette { colors: blue }).unwrap();
    assert_eq!(
        status(&lint_document(&doc).unwrap(), CheckId::PaletteFit),
        Status::Fail
    );
}

#[test]
fn regions_are_capped_but_measured_counts_all() {
    // 10 x 10 frame with a dot on every other pixel of every other row: 25 strays per frame, 2 frames.
    let mut img = PixelBuffer::new(20, 10).unwrap();
    for (x, y) in (0..20)
        .step_by(2)
        .flat_map(|x| (0..10).step_by(2).map(move |y| (x, y)))
    {
        img.set(x, y, RED).unwrap();
    }
    let r = lint(&img, 10, None).unwrap();
    let c = r
        .checks
        .iter()
        .find(|c| c.id == CheckId::StrayPixel)
        .unwrap();
    assert_eq!((c.measured, c.regions.len()), (50, MAX_REGIONS));
}

#[test]
fn report_json_is_stable() {
    let mut img = PixelBuffer::new(3, 3).unwrap();
    img.set(1, 1, RED).unwrap();
    let json = serde_json::to_string(&lint(&img, 3, None).unwrap()).unwrap();
    let hint = |id: CheckId| id.hint();
    let expected = format!(
        concat!(
            r#"{{"schema":1,"frame_width":3,"frame_height":3,"frame_count":1,"checks":["#,
            r#"{{"id":"palette_fit","severity":"error","status":"skipped","measured":0,"threshold":0,"hint":"{}","regions":[]}},"#,
            r#"{{"id":"stray_pixel","severity":"warning","status":"fail","measured":1,"threshold":0,"hint":"{}","regions":[{{"frame":0,"x":1,"y":1,"w":1,"h":1}}]}},"#,
            r#"{{"id":"flat_region","severity":"info","status":"pass","measured":0,"threshold":0,"hint":"{}","regions":[]}},"#,
            r#"{{"id":"pixel_scale","severity":"warning","status":"skipped","measured":0,"threshold":0,"hint":"{}","regions":[]}},"#,
            r#"{{"id":"off_grid","severity":"warning","status":"skipped","measured":0,"threshold":0,"hint":"{}","regions":[]}}],"#,
            r#""summary":{{"errors":0,"warnings":1,"infos":0,"ok":true}}}}"#
        ),
        hint(CheckId::PaletteFit),
        hint(CheckId::StrayPixel),
        hint(CheckId::FlatRegion),
        hint(CheckId::PixelScale),
        hint(CheckId::OffGrid),
    );
    assert_eq!(json, expected);
}
