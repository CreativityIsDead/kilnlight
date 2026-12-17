use kilnlight_core::{color::Rgba8, palette::Palette};
use kilnlight_io::palette_formats::{PaletteFormat, parse_palette, write_palette};
use std::path::Path;

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Rgba8 {
    Rgba8 { r, g, b, a }
}

fn parse_err(text: &str, format: PaletteFormat) -> (String, String) {
    let e = parse_palette(text, format).unwrap_err();
    (e.code().to_string(), e.to_string())
}

#[test]
fn reads_gimp_palette_with_comments_and_names() {
    let text = "\u{feff}GIMP Palette\r\nName: Dusk\nColumns: 4\n# a comment\n\n255   0   0\tRed\n  0 255   0 Green\n0 0 255\n";
    let p = parse_palette(text, PaletteFormat::Gpl).unwrap();
    assert_eq!(
        p.colors(),
        [
            rgba(255, 0, 0, 255),
            rgba(0, 255, 0, 255),
            rgba(0, 0, 255, 255)
        ]
    );
}

#[test]
fn reads_gpl_rgba_channels() {
    let text = "GIMP Palette\nChannels: RGBA\n10 20 30 40 shadow\n";
    let p = parse_palette(text, PaletteFormat::Gpl).unwrap();
    assert_eq!(p.colors(), [rgba(10, 20, 30, 40)]);
}

#[test]
fn gpl_errors_report_the_line_number() {
    let cases = [
        ("GIMP Palette\nName: x\n#\n300 0 0\n", "palette line 4:"),
        ("GIMP Palette\n1 2\n", "palette line 2:"),
        ("GIMP Palette\nChannels: CMYK\n", "palette line 2:"),
        ("JASC-PAL\n", "palette line 1:"),
        ("", "palette line 1:"),
    ];
    for (text, prefix) in cases {
        let (code, msg) = parse_err(text, PaletteFormat::Gpl);
        assert_eq!(code, "E_PALETTE_PARSE", "{text:?}");
        assert!(msg.starts_with(prefix), "{msg}");
    }
}

#[test]
fn hex_accepts_optional_hash_and_alpha_and_reports_bad_lines() {
    let p = parse_palette("#ff0000\n\n00ff0080\n", PaletteFormat::Hex).unwrap();
    assert_eq!(p.colors(), [rgba(255, 0, 0, 255), rgba(0, 255, 0, 128)]);
    let (code, msg) = parse_err("ff0000\nnope\n", PaletteFormat::Hex);
    assert_eq!(code, "E_PALETTE_PARSE");
    assert!(msg.starts_with("palette line 2:"), "{msg}");
}

#[test]
fn json_errors_and_oversized_palettes_use_stable_codes() {
    assert_eq!(
        parse_err("[\"#ff0000\",\n\"#zz\"]", PaletteFormat::Json).0,
        "E_PALETTE_PARSE"
    );
    let big: String = (0..257).map(|_| "000000\n").collect();
    assert_eq!(parse_err(&big, PaletteFormat::Hex).0, "E_PALETTE_TOO_LARGE");
    let json = serde_json::to_string(&vec!["#000000"; 257]).unwrap();
    assert_eq!(
        parse_err(&json, PaletteFormat::Json).0,
        "E_PALETTE_TOO_LARGE"
    );
}

#[test]
fn each_format_round_trips_without_losing_alpha() {
    let translucent = Palette::new(vec![rgba(255, 0, 0, 255), rgba(1, 2, 3, 128)]).unwrap();
    let opaque = Palette::new(vec![rgba(9, 8, 7, 255)]).unwrap();
    for p in [&translucent, &opaque, &Palette::default()] {
        for f in [PaletteFormat::Gpl, PaletteFormat::Hex, PaletteFormat::Json] {
            let text = write_palette(p, f, "test");
            assert!(text.ends_with('\n') || text.is_empty(), "{f:?}: {text:?}");
            assert_eq!(&parse_palette(&text, f).unwrap(), p, "{f:?}: {text}");
        }
    }
    assert_eq!(write_palette(&opaque, PaletteFormat::Hex, ""), "090807\n");
    assert!(!write_palette(&opaque, PaletteFormat::Gpl, "x").contains("Channels"));
    assert!(write_palette(&translucent, PaletteFormat::Gpl, "x").contains("Channels: RGBA\n"));
}

#[test]
fn gpl_name_cannot_inject_lines() {
    let text = write_palette(&Palette::default(), PaletteFormat::Gpl, "a\n255 0 0");
    assert!(text.contains("Name: a 255 0 0\n"), "{text}");
    assert!(
        parse_palette(&text, PaletteFormat::Gpl)
            .unwrap()
            .colors()
            .is_empty()
    );
}

#[test]
fn format_comes_from_the_extension() {
    assert_eq!(
        PaletteFormat::from_path(Path::new("a.GPL")).unwrap(),
        PaletteFormat::Gpl
    );
    assert_eq!(
        PaletteFormat::from_path(Path::new("dir/a.hex")).unwrap(),
        PaletteFormat::Hex
    );
    assert_eq!(
        PaletteFormat::from_path(Path::new("a.Json")).unwrap(),
        PaletteFormat::Json
    );
    for bad in ["a.txt", "noext"] {
        assert_eq!(
            PaletteFormat::from_path(Path::new(bad)).unwrap_err().code(),
            "E_UNKNOWN_FORMAT"
        );
    }
}
