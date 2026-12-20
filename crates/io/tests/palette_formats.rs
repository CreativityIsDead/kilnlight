use kilnlight_core::{color::Rgba8, palette::Palette};
use kilnlight_io::palette_formats::{
    MAX_PALETTE_BYTES, PaletteFormat, parse_palette, write_palette,
};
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

#[test]
fn lospec_object_equals_bare_array() {
    let lospec = parse_palette(
        r##"{"name":"Duo","author":"a","colors":["ff0000","#00ff0080"]}"##,
        PaletteFormat::Json,
    )
    .unwrap();
    assert_eq!(
        lospec.colors(),
        [rgba(255, 0, 0, 255), rgba(0, 255, 0, 128)]
    );
    let bare = parse_palette(r##"["#ff0000","#00ff0080"]"##, PaletteFormat::Json).unwrap();
    assert_eq!(lospec, bare);
}

#[test]
fn lospec_accepts_colours_spelling_and_leading_whitespace() {
    let p = parse_palette("\n  \t{\"colours\":[\"102030\"]}", PaletteFormat::Json).unwrap();
    assert_eq!(p.colors(), [rgba(16, 32, 48, 255)]);
}

#[test]
fn lospec_ignores_unknown_keys() {
    let p = parse_palette(
        r#"{"name":"x","author":"y","license":"CC0","tags":[1,2],"colors":["000000"]}"#,
        PaletteFormat::Json,
    )
    .unwrap();
    assert_eq!(p.colors(), [rgba(0, 0, 0, 255)]);
}

#[test]
fn lospec_257_colours_rejected_and_256_accepted() {
    let colors = |n: usize| serde_json::to_string(&vec!["000000"; n]).unwrap();
    let ok = parse_palette(
        &format!("{{\"colors\":{}}}", colors(256)),
        PaletteFormat::Json,
    );
    assert_eq!(ok.unwrap().colors().len(), 256);
    let (code, _) = parse_err(
        &format!("{{\"colors\":{}}}", colors(257)),
        PaletteFormat::Json,
    );
    assert_eq!(code, "E_PALETTE_TOO_LARGE");
}

#[test]
fn lospec_bad_entries_report_the_index() {
    let cases = [
        r#"{"colors":["zz"]}"#,
        r#"{"colors":["ff0000","fffff"]}"#,
        "{\"colors\":[\"ff00ffé\"]}",
        r#"{"colors":[12]}"#,
        r#"{"colors":[null]}"#,
    ];
    for text in cases {
        let (code, msg) = parse_err(text, PaletteFormat::Json);
        assert_eq!(code, "E_PALETTE_PARSE", "{text}");
        assert!(!msg.is_empty(), "{text}");
    }
    let (_, msg) = parse_err(r#"{"colors":["zz"]}"#, PaletteFormat::Json);
    assert!(msg.contains("colors[0]"), "{msg}");
    let (_, msg) = parse_err(r#"{"colors":["ff0000","fffff"]}"#, PaletteFormat::Json);
    assert!(msg.contains("colors[1]"), "{msg}");
}

#[test]
fn lospec_without_colors_is_a_parse_error() {
    for text in [r#"{}"#, r#"{"name":"x"}"#, r#"{"colors":"ff0000"}"#] {
        assert_eq!(
            parse_err(text, PaletteFormat::Json).0,
            "E_PALETTE_PARSE",
            "{text}"
        );
    }
    assert_eq!(
        parse_err(
            r#"{"colors":["ff0000"],"colours":["00ff00"]}"#,
            PaletteFormat::Json
        )
        .0,
        "E_PALETTE_PARSE"
    );
}

#[test]
fn bare_array_errors_unchanged() {
    let (code, msg) = parse_err("[\"#ff0000\",\n\"#zz\"]", PaletteFormat::Json);
    assert_eq!(code, "E_PALETTE_PARSE");
    assert!(msg.starts_with("palette line 2:"), "{msg}");
}

#[test]
fn text_over_one_mib_is_rejected_before_parsing() {
    let text = " ".repeat(MAX_PALETTE_BYTES + 1);
    for format in [PaletteFormat::Gpl, PaletteFormat::Hex, PaletteFormat::Json] {
        assert_eq!(parse_err(&text, format).0, "E_PALETTE_PARSE", "{format:?}");
    }
}

#[test]
fn lospec_object_with_bom_parses() {
    let p = parse_palette("\u{feff}{\"colors\":[\"ff0000\"]}", PaletteFormat::Json).unwrap();
    assert_eq!(p.colors(), [rgba(255, 0, 0, 255)]);
}
