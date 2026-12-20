use flate2::{Compression, write::ZlibEncoder};
use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Direction, Document};
use kilnlight_io::aseprite::read_aseprite;
use kilnlight_io::project::{load_project, save_project};
use std::fs;
use std::io::Write;
use std::path::Path;

/// Minimal `.aseprite` writer for tests: header, frames and the chunk types the reader understands.
struct Ase {
    width: u16,
    height: u16,
    depth: u16,
    flags: u32,
    transparent: u8,
    frames: Vec<(u16, Vec<Vec<u8>>)>,
}

impl Ase {
    /// One 100 ms frame, layer opacity marked valid.
    fn new(width: u16, height: u16, depth: u16) -> Ase {
        Ase {
            width,
            height,
            depth,
            flags: 1,
            transparent: 0,
            frames: vec![(100, Vec::new())],
        }
    }

    fn frame(mut self, duration: u16) -> Ase {
        self.frames.push((duration, Vec::new()));
        self
    }

    fn chunk(mut self, kind: u16, body: &[u8]) -> Ase {
        let mut c = (body.len() as u32 + 6).to_le_bytes().to_vec();
        c.extend(kind.to_le_bytes());
        c.extend(body);
        self.frames.last_mut().unwrap().1.push(c);
        self
    }

    fn layer(self, name: &str, flags: u16, kind: u16, level: u16, opacity: u8, blend: u16) -> Ase {
        let mut b = [flags, kind, level, 0, 0, blend]
            .map(u16::to_le_bytes)
            .concat();
        b.extend([opacity, 0, 0, 0]);
        b.extend(string(name));
        self.chunk(0x2004, &b)
    }

    fn cel(self, layer: u16, x: i16, y: i16, opacity: u8, kind: u16, data: &[u8]) -> Ase {
        let mut b = [layer.to_le_bytes(), x.to_le_bytes(), y.to_le_bytes()].concat();
        b.push(opacity);
        b.extend(kind.to_le_bytes());
        b.extend([0; 7]);
        b.extend(data);
        self.chunk(0x2005, &b)
    }

    fn raw_cel(self, layer: u16, x: i16, y: i16, w: u16, h: u16, px: &[u8]) -> Ase {
        self.cel(layer, x, y, 255, 0, &[&size(w, h)[..], px].concat())
    }

    fn zlib_cel(self, layer: u16, w: u16, h: u16, px: &[u8]) -> Ase {
        self.cel(layer, 0, 0, 255, 2, &[&size(w, h)[..], &zlib(px)].concat())
    }

    fn linked_cel(self, layer: u16, frame: u16) -> Ase {
        self.cel(layer, 0, 0, 255, 1, &frame.to_le_bytes())
    }

    fn palette(self, colors: &[[u8; 4]]) -> Ase {
        let n = colors.len() as u32;
        let mut b = [n, 0, n.saturating_sub(1)].map(u32::to_le_bytes).concat();
        b.extend([0; 8]);
        for c in colors {
            b.extend([0, 0]);
            b.extend(c);
        }
        self.chunk(0x2019, &b)
    }

    fn tags(self, tags: &[(&str, u16, u16, u8, u16)]) -> Ase {
        let mut b = (tags.len() as u16).to_le_bytes().to_vec();
        b.extend([0; 8]);
        for (name, from, to, direction, repeat) in tags {
            b.extend(from.to_le_bytes());
            b.extend(to.to_le_bytes());
            b.push(*direction);
            b.extend(repeat.to_le_bytes());
            b.extend([0; 10]);
            b.extend(string(name));
        }
        self.chunk(0x2018, &b)
    }

    fn bytes(&self) -> Vec<u8> {
        let mut out = vec![0; 128];
        out[4..6].copy_from_slice(&0xA5E0u16.to_le_bytes());
        out[6..8].copy_from_slice(&(self.frames.len() as u16).to_le_bytes());
        out[8..10].copy_from_slice(&self.width.to_le_bytes());
        out[10..12].copy_from_slice(&self.height.to_le_bytes());
        out[12..14].copy_from_slice(&self.depth.to_le_bytes());
        out[14..18].copy_from_slice(&self.flags.to_le_bytes());
        out[28] = self.transparent;
        for (duration, chunks) in &self.frames {
            let body = chunks.concat();
            out.extend((body.len() as u32 + 16).to_le_bytes());
            out.extend(0xF1FAu16.to_le_bytes());
            out.extend((chunks.len() as u16).to_le_bytes());
            out.extend(duration.to_le_bytes());
            out.extend([0, 0]);
            out.extend((chunks.len() as u32).to_le_bytes());
            out.extend(body);
        }
        let len = out.len() as u32;
        out[0..4].copy_from_slice(&len.to_le_bytes());
        out
    }
}

fn string(s: &str) -> Vec<u8> {
    [&(s.len() as u16).to_le_bytes()[..], s.as_bytes()].concat()
}

fn size(w: u16, h: u16) -> Vec<u8> {
    [w.to_le_bytes(), h.to_le_bytes()].concat()
}

fn zlib(data: &[u8]) -> Vec<u8> {
    let mut e = ZlibEncoder::new(Vec::new(), Compression::default());
    e.write_all(data).unwrap();
    e.finish().unwrap()
}

fn read(ase: &Ase) -> Document {
    read_aseprite(&ase.bytes()).unwrap()
}

fn code(ase: &Ase) -> &'static str {
    read_aseprite(&ase.bytes()).unwrap_err().code()
}

const RED: [u8; 4] = [255, 0, 0, 255];
const CLEAR: [u8; 4] = [0, 0, 0, 0];

#[test]
fn reads_layers_in_order_with_visibility_opacity_and_blend_mode() {
    let ase = Ase::new(1, 1, 32)
        .layer("ground", 1, 0, 0, 200, 1)
        .layer("ghost", 0, 0, 0, 255, 0);
    let doc = read(&ase);
    let got: Vec<_> = doc
        .layers
        .iter()
        .map(|l| (l.name.as_str(), l.source.as_str(), l.visible, l.opacity))
        .collect();
    assert_eq!(
        got,
        [
            ("ground", "layers/ground.png", true, 200),
            ("ghost", "layers/ghost.png", false, 255)
        ]
    );
    assert_eq!(doc.layers[0].extra["aseprite_blend_mode"], 1);
    assert!(doc.layers[1].extra.is_empty());

    let opacity_not_valid = Ase { flags: 0, ..ase };
    assert_eq!(read(&opacity_not_valid).layers[0].opacity, 255);
}

#[test]
fn hidden_group_hides_its_children_and_is_not_a_layer() {
    let ase = Ase::new(1, 1, 32)
        .layer("group", 0, 1, 0, 255, 0)
        .layer("child", 1, 0, 1, 255, 0)
        .layer("top", 1, 0, 0, 255, 0)
        .raw_cel(0, 0, 0, 1, 1, &RED);
    let doc = read(&ase);
    let got: Vec<_> = doc
        .layers
        .iter()
        .map(|l| (l.name.as_str(), l.visible))
        .collect();
    assert_eq!(got, [("child", false), ("top", true)]);

    let orphan = Ase::new(1, 1, 32).layer("deep", 1, 0, 2, 255, 0);
    assert_eq!(code(&orphan), "E_ASE_FORMAT");
}

#[test]
fn rejects_group_opacity_and_blend_when_the_header_marks_them_valid() {
    let group = |opacity, blend| {
        Ase::new(1, 1, 32)
            .layer("folder", 1, 1, 0, opacity, blend)
            .layer("child", 1, 0, 1, 255, 0)
    };
    assert!(
        read_aseprite(
            &Ase {
                flags: 1,
                ..group(200, 1)
            }
            .bytes()
        )
        .is_ok()
    );

    for (opacity, blend) in [(200, 0), (255, 1)] {
        let ase = Ase {
            flags: 3,
            ..group(opacity, blend)
        };
        let error = read_aseprite(&ase.bytes()).unwrap_err();
        assert_eq!(error.code(), "E_ASE_UNSUPPORTED");
        assert!(error.to_string().contains("folder"));
        assert!(error.to_string().contains("reset the group to 100% Normal"));
    }
}

#[test]
fn frames_and_tags_are_reconstructed() {
    let ase = Ase::new(1, 1, 32)
        .tags(&[
            ("walk", 0, 1, 2, 3),
            ("idle", 2, 2, 0, 0),
            ("back", 1, 2, 3, 1),
        ])
        .frame(50)
        .frame(70);
    let doc = read(&ase);
    let durations: Vec<_> = doc.frames.iter().map(|f| f.duration_ms).collect();
    assert_eq!(durations, [100, 50, 70]);
    let tags: Vec<_> = doc
        .tags
        .iter()
        .map(|t| (t.name.as_str(), t.from, t.to, t.direction, t.repeat))
        .collect();
    assert_eq!(
        tags,
        [
            ("walk", 0, 1, Direction::PingPong, 3),
            ("idle", 2, 2, Direction::Forward, 0),
            ("back", 1, 2, Direction::PingPongReverse, 1)
        ]
    );

    assert_eq!(
        code(&Ase::new(1, 1, 32).tags(&[("x", 0, 0, 4, 0)])),
        "E_ASE_FORMAT"
    );
    assert_eq!(
        code(&Ase::new(1, 1, 32).tags(&[("x", 0, 5, 0, 0)])),
        "E_INVALID_DOCUMENT"
    );
}

#[test]
fn rgba_grey_and_indexed_cels_become_rgba8() {
    let rgba = Ase::new(2, 1, 32).layer("a", 1, 0, 0, 255, 0).raw_cel(
        0,
        0,
        0,
        2,
        1,
        &[RED, [9, 9, 9, 128]].concat(),
    );
    assert_eq!(
        read(&rgba).layers[0].pixels.as_bytes(),
        [RED, [9, 9, 9, 128]].concat()
    );

    let grey =
        Ase::new(2, 1, 16)
            .layer("a", 1, 0, 0, 255, 0)
            .raw_cel(0, 0, 0, 2, 1, &[7, 255, 9, 128]);
    assert_eq!(
        read(&grey).layers[0].pixels.as_bytes(),
        [[7, 7, 7, 255], [9, 9, 9, 128]].concat()
    );

    // Index 0 is the transparent index on normal layers but a real colour on the background layer;
    // index 5 is past the palette end.
    let indexed = Ase {
        transparent: 0,
        ..Ase::new(3, 1, 8)
    }
    .palette(&[[1, 2, 3, 255], RED])
    .layer("bg", 1 | 8, 0, 0, 255, 0)
    .layer("ink", 1, 0, 0, 255, 0)
    .raw_cel(0, 0, 0, 3, 1, &[0, 1, 5])
    .raw_cel(1, 0, 0, 3, 1, &[0, 1, 5]);
    let doc = read(&indexed);
    assert_eq!(
        doc.layers[0].pixels.as_bytes(),
        [[1, 2, 3, 255], RED, CLEAR].concat()
    );
    assert_eq!(
        doc.layers[1].pixels.as_bytes(),
        [CLEAR, RED, CLEAR].concat()
    );
    assert_eq!(
        doc.palette.colors(),
        [
            Rgba8 {
                r: 1,
                g: 2,
                b: 3,
                a: 255
            },
            Rgba8 {
                r: 255,
                g: 0,
                b: 0,
                a: 255
            }
        ]
    );
}

#[test]
fn palette_comes_from_the_new_chunk_else_the_old_ones() {
    let old = |kind: u16, skip: u8, rgb: [u8; 3]| {
        let mut b = 1u16.to_le_bytes().to_vec();
        b.extend([skip, 1]);
        b.extend(rgb);
        (kind, b)
    };
    let (k8, b8) = old(0x0004, 0, [10, 20, 30]);
    let (k6, b6) = old(0x0011, 1, [63, 0, 32]);
    let doc = read(&Ase::new(1, 1, 32).chunk(k8, &b8).chunk(k6, &b6));
    let hex: Vec<_> = doc.palette.colors().iter().map(|c| c.to_hex()).collect();
    assert_eq!(hex, ["#0a141eff", "#ff0082ff"]);

    let both = Ase::new(1, 1, 32).chunk(k8, &b8).palette(&[RED]);
    assert_eq!(read(&both).palette.colors().len(), 1);
    assert_eq!(read(&both).palette.colors()[0].to_hex(), "#ff0000ff");

    // A named entry, and an old packet whose count byte 0 means 256 colours.
    let mut named = [1u32, 0, 0].map(u32::to_le_bytes).concat();
    named.extend([0; 8]);
    named.extend([1, 0, 1, 2, 3, 4]);
    named.extend(string("sky"));
    assert_eq!(
        read(&Ase::new(1, 1, 32).chunk(0x2019, &named))
            .palette
            .colors()[0]
            .to_hex(),
        "#01020304"
    );
    let mut full = 1u16.to_le_bytes().to_vec();
    full.extend([0, 0]);
    full.extend([7; 256 * 3]);
    assert_eq!(
        read(&Ase::new(1, 1, 32).chunk(0x0004, &full))
            .palette
            .colors()
            .len(),
        256
    );

    let mut too_big = 300u32.to_le_bytes().to_vec();
    too_big.extend([0; 16]);
    assert_eq!(
        code(&Ase::new(1, 1, 32).chunk(0x2019, &too_big)),
        "E_PALETTE_TOO_LARGE"
    );
    let mut bad_range = [2u32, 1, 2].map(u32::to_le_bytes).concat();
    bad_range.extend([0; 8]);
    assert_eq!(
        code(&Ase::new(1, 1, 32).chunk(0x2019, &bad_range)),
        "E_ASE_FORMAT"
    );
    let mut overrun = 1u16.to_le_bytes().to_vec();
    overrun.extend([255, 2, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
        code(&Ase::new(1, 1, 32).chunk(0x0004, &overrun)),
        "E_ASE_FORMAT"
    );
}

#[test]
fn compressed_and_linked_cels_match_raw_cels() {
    let px = [RED, [0, 255, 0, 255], [0, 0, 255, 255], CLEAR].concat();
    let raw = Ase::new(2, 2, 32)
        .layer("a", 1, 0, 0, 255, 0)
        .raw_cel(0, 0, 0, 2, 2, &px)
        .frame(100)
        .raw_cel(0, 0, 0, 2, 2, &px);
    let packed = Ase::new(2, 2, 32)
        .layer("a", 1, 0, 0, 255, 0)
        .zlib_cel(0, 2, 2, &px)
        .frame(100)
        .linked_cel(0, 0);
    assert_eq!(read(&packed), read(&raw));
}

#[test]
fn cels_are_clipped_to_their_frame() {
    // A 4-wide cel starting at x = -1 on a 2-wide frame: only its 2nd and 3rd pixels land, frame 1 stays empty.
    let px = [[1, 1, 1, 255], RED, [0, 255, 0, 255], [2, 2, 2, 255]].concat();
    let ase = Ase::new(2, 1, 32)
        .layer("a", 1, 0, 0, 255, 0)
        .raw_cel(0, -1, 0, 4, 1, &px)
        .raw_cel(0, 100, -100, 1, 1, &RED)
        .frame(100);
    assert_eq!(
        read(&ase).layers[0].pixels.as_bytes(),
        [RED, [0, 255, 0, 255], CLEAR, CLEAR].concat()
    );
}

#[test]
fn cel_opacity_scales_alpha() {
    let px = [&size(2, 1)[..], &RED, &[0, 0, 0, 100]].concat();
    let ase = Ase::new(2, 1, 32)
        .layer("a", 1, 0, 0, 255, 0)
        .cel(0, 0, 0, 128, 0, &px);
    assert_eq!(
        read(&ase).layers[0].pixels.as_bytes(),
        [[255, 0, 0, 128], [0, 0, 0, 50]].concat()
    );
}

#[test]
fn layer_names_become_unique_names_and_safe_unique_sources() {
    let ase = ["a/b", "a b", "a_b", "", "a/b", "../x"]
        .iter()
        .fold(Ase::new(1, 1, 32), |a, n| a.layer(n, 1, 0, 0, 255, 0));
    let doc = read(&ase);
    let names: Vec<_> = doc.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["a/b", "a b", "a_b", "layer", "a/b-2", "../x"]);
    let sources: Vec<_> = doc.layers.iter().map(|l| l.source.as_str()).collect();
    assert_eq!(
        sources,
        [
            "layers/a_b.png",
            "layers/a_b-2.png",
            "layers/a_b-3.png",
            "layers/layer.png",
            "layers/a_b-4.png",
            "layers/___x.png"
        ]
    );
}

#[test]
fn unsupported_content_is_reported_not_dropped() {
    let tilemap = Ase::new(1, 1, 32).layer("tiles", 1, 2, 0, 255, 0);
    assert_eq!(code(&tilemap), "E_ASE_UNSUPPORTED");
    // Two 16384 x 16384 layers need 2 GiB; refused before anything is allocated.
    let huge = Ase::new(16_384, 16_384, 32)
        .layer("a", 1, 0, 0, 255, 0)
        .layer("b", 1, 0, 0, 255, 0);
    assert_eq!(code(&huge), "E_ASE_UNSUPPORTED");
}

#[test]
fn size_and_frame_limits_are_enforced() {
    assert_eq!(code(&Ase::new(16_385, 1, 32)), "E_IMAGE_TOO_LARGE");
    assert_eq!(
        code(&Ase::new(16_384, 1, 32).frame(100)),
        "E_IMAGE_TOO_LARGE"
    );
    assert_eq!(code(&Ase::new(0, 1, 32)), "E_ZERO_SIZE");
    assert_eq!(
        code(&Ase {
            frames: Vec::new(),
            ..Ase::new(1, 1, 32)
        }),
        "E_ASE_FORMAT"
    );
    let too_many = (0..4096).fold(Ase::new(1, 1, 32), |a, _| a.frame(1));
    assert_eq!(code(&too_many), "E_ASE_FORMAT");
    let big_cel =
        Ase::new(1, 1, 32)
            .layer("a", 1, 0, 0, 255, 0)
            .cel(0, 0, 0, 255, 2, &size(16_385, 1));
    assert_eq!(code(&big_cel), "E_IMAGE_TOO_LARGE");
}

#[test]
fn rejects_cels_at_the_decoded_byte_limit_with_an_offset() {
    let ase =
        Ase::new(1, 1, 32)
            .layer("a", 1, 0, 0, 255, 0)
            .cel(0, 0, 0, 255, 2, &size(16_384, 16_384));
    let error = read_aseprite(&ase.bytes()).unwrap_err();
    assert_eq!(error.code(), "E_ASE_UNSUPPORTED");
    assert!(error.to_string().contains("byte"));
    assert!(error.to_string().contains("decoded bytes"));
}

#[test]
fn malformed_files_fail_with_an_offset_and_never_panic() {
    let good = Ase::new(2, 1, 32)
        .palette(&[RED])
        .layer("a", 1, 0, 0, 255, 0)
        .zlib_cel(0, 2, 1, &[RED, RED].concat())
        .tags(&[("t", 0, 0, 0, 0)])
        .bytes();
    assert!(read_aseprite(&good).is_ok());
    for len in 0..good.len() {
        assert_eq!(
            read_aseprite(&good[..len]).unwrap_err().code(),
            "E_ASE_FORMAT",
            "truncated at {len}"
        );
    }

    let mut bad_magic = good.clone();
    bad_magic[4] = 0;
    let e = read_aseprite(&bad_magic).unwrap_err();
    assert_eq!(
        (e.code(), e.to_string().contains("byte 4")),
        ("E_ASE_FORMAT", true),
        "{e}"
    );

    let layer = || Ase::new(1, 1, 32).layer("a", 1, 0, 0, 255, 0);
    let malformed = [
        ("colour depth", Ase::new(1, 1, 24)),
        (
            "unknown layer type",
            Ase::new(1, 1, 32).layer("a", 1, 9, 0, 255, 0),
        ),
        (
            "name not UTF-8",
            Ase::new(1, 1, 32).chunk(0x2004, &[&[0u8; 16][..], &[1, 0, 0xff]].concat()),
        ),
        ("cel on missing layer", layer().raw_cel(3, 0, 0, 1, 1, &RED)),
        ("unknown cel type", layer().cel(0, 0, 0, 255, 9, &[])),
        ("link to same frame", layer().linked_cel(0, 0)),
        ("raw cel too short", layer().raw_cel(0, 0, 0, 1, 1, &[1, 2])),
        (
            "zlib longer than declared",
            layer().cel(0, 0, 0, 255, 2, &[&size(1, 1)[..], &zlib(&[0; 5])].concat()),
        ),
        (
            "zlib shorter than declared",
            layer().cel(0, 0, 0, 255, 2, &[&size(1, 1)[..], &zlib(&[0; 3])].concat()),
        ),
        (
            "zlib garbage",
            layer().cel(0, 0, 0, 255, 2, &[&size(1, 1)[..], &[1, 2, 3]].concat()),
        ),
    ];
    for (what, ase) in malformed {
        assert_eq!(code(&ase), "E_ASE_FORMAT", "{what}");
    }

    let mut bad_frame_magic = Ase::new(1, 1, 32).bytes();
    bad_frame_magic[132] = 0;
    assert_eq!(
        read_aseprite(&bad_frame_magic).unwrap_err().code(),
        "E_ASE_FORMAT"
    );
    let mut tiny_frame = Ase::new(1, 1, 32).bytes();
    tiny_frame[128] = 15;
    assert_eq!(
        read_aseprite(&tiny_frame).unwrap_err().code(),
        "E_ASE_FORMAT"
    );
    let mut tiny_chunk = Ase::new(1, 1, 32).chunk(0, &[]).bytes();
    tiny_chunk[144] = 5; // first chunk's size field, right after the 16-byte frame header
    assert_eq!(
        read_aseprite(&tiny_chunk).unwrap_err().code(),
        "E_ASE_FORMAT"
    );
}

#[test]
fn imported_document_saves_and_reloads_unchanged() {
    let ase = Ase::new(2, 1, 32)
        .palette(&[RED])
        .layer("body part", 1, 0, 0, 180, 3)
        .raw_cel(0, 0, 0, 2, 1, &[RED, [1, 2, 3, 4]].concat())
        .tags(&[("t", 0, 1, 1, 0)])
        .frame(40)
        .linked_cel(0, 0);
    let doc = read(&ase);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "tests/.io-test-output/aseprite-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    save_project(&doc, &dir).unwrap();
    let back = load_project(&dir);
    fs::remove_dir_all(&dir).unwrap();
    assert_eq!(back.unwrap(), doc);
}

/// Fixture files: `tests/fixtures/aseprite/<name>.aseprite` next to a project folder `<name>/` holding the document it
/// must import as. `generated-*` are written by `scripts/art/generate_aseprite_fixture.py`; regenerate, never hand-edit.
#[test]
fn real_files_match_aseprite_exports() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/aseprite");
    let mut checked = 0;
    for entry in fs::read_dir(&root).unwrap() {
        let path = entry.unwrap().path();
        if path
            .extension()
            .is_some_and(|e| e == "aseprite" || e == "ase")
        {
            let got = read_aseprite(&fs::read(&path).unwrap()).unwrap();
            let expected = load_project(&path.with_extension("")).unwrap();
            assert_eq!(got, expected, "{}", path.display());
            checked += 1;
        }
    }
    assert!(checked >= 2, "add at least two fixtures, found {checked}");
}

#[test]
fn default_import_equals_read_aseprite_and_flag_attaches_normal_layers() {
    use kilnlight_io::aseprite::{AseOptions, read_aseprite_with};
    let ase = Ase::new(1, 1, 32)
        .layer("hero", 1, 0, 0, 255, 0)
        .layer("hero_normal", 1, 0, 0, 255, 0)
        .raw_cel(0, 0, 0, 1, 1, &[200, 100, 50, 255])
        .raw_cel(1, 0, 0, 1, 1, &[0, 128, 255, 255]);
    let bytes = ase.bytes();
    let default = read_aseprite_with(&bytes, &AseOptions::default()).unwrap();
    assert_eq!(default, read_aseprite(&bytes).unwrap());
    assert_eq!(default.layers.len(), 2);

    let attached = read_aseprite_with(
        &bytes,
        &AseOptions {
            auto_normal_layers: true,
        },
    )
    .unwrap();
    assert_eq!(attached.layers.len(), 1);
    assert_eq!(attached.layers[0].name, "hero");
    assert_eq!(
        attached.layers[0].normals.as_deref(),
        Some("layers/hero_normal.png")
    );
}
