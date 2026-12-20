use crate::error::{Error, Result};
use kilnlight_core::{
    color::Rgba8,
    error::Error as CoreError,
    palette::{MAX_COLORS, Palette},
};
use serde::Deserialize;
use std::path::Path;

/// Largest palette text `parse_palette` reads (1 MiB); a 256-colour palette is under 10 KB.
pub const MAX_PALETTE_BYTES: usize = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteFormat {
    /// GIMP palette (`.gpl`), with the `Channels: RGBA` extension for alpha.
    Gpl,
    /// One `rrggbb` or `rrggbbaa` colour per line (`.hex`).
    Hex,
    /// JSON array of `"#rrggbbaa"` strings (the document form) or a Lospec-style object
    /// `{"name": …, "colors": ["rrggbb", …]}` (`colours` also accepted), both in `.json`.
    Json,
}

impl PaletteFormat {
    /// Picks the format from the extension, case-insensitive.
    pub fn from_path(path: &Path) -> Result<PaletteFormat> {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        match ext.to_ascii_lowercase().as_str() {
            "gpl" => Ok(PaletteFormat::Gpl),
            "hex" => Ok(PaletteFormat::Hex),
            "json" => Ok(PaletteFormat::Json),
            _ => Err(Error::UnknownFormat(path.display().to_string())),
        }
    }
}

/// Parses palette text. Errors carry the 1-based line; more than 256 colours → `E_PALETTE_TOO_LARGE`; text above
/// 1 MiB → `E_PALETTE_PARSE`.
///
/// ```
/// use kilnlight_io::palette_formats::{parse_palette, PaletteFormat};
/// let p = parse_palette("#ff0000\n00ff0080\n", PaletteFormat::Hex).unwrap();
/// assert_eq!(p.colors()[1].a, 0x80);
/// let lospec = r#"{"name":"Duo","author":"x","colors":["ff0000","00ff00"]}"#;
/// assert_eq!(parse_palette(lospec, PaletteFormat::Json).unwrap().colors().len(), 2);
/// ```
pub fn parse_palette(text: &str, format: PaletteFormat) -> Result<Palette> {
    if text.len() > MAX_PALETTE_BYTES {
        return Err(Error::PaletteParse {
            line: 1,
            reason: format!(
                "palette text is {} bytes; the limit is {MAX_PALETTE_BYTES}",
                text.len()
            ),
        });
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let colors = match format {
        PaletteFormat::Gpl => parse_gpl(text)?,
        PaletteFormat::Hex => parse_hex(text)?,
        PaletteFormat::Json => parse_json(text)?,
    };
    Ok(Palette::new(colors)?)
}

/// Writes palette text ending in a newline. `name` is used only by GPL; line breaks in it become spaces.
/// Alpha is never dropped: GPL adds `Channels: RGBA` and HEX writes 8 digits when a colour is not opaque.
pub fn write_palette(palette: &Palette, format: PaletteFormat, name: &str) -> String {
    let colors = palette.colors();
    let mut out = String::new();
    match format {
        PaletteFormat::Gpl => {
            let alpha = colors.iter().any(|c| c.a != 255);
            out.push_str("GIMP Palette\n");
            out.push_str(&format!("Name: {}\n", name.replace(['\r', '\n'], " ")));
            if alpha {
                out.push_str("Channels: RGBA\n");
            }
            out.push_str("Columns: 8\n#\n");
            for c in colors {
                out.push_str(&format!("{:>3} {:>3} {:>3}", c.r, c.g, c.b));
                if alpha {
                    out.push_str(&format!(" {:>3}", c.a));
                }
                out.push_str(&format!("\t{}\n", c.to_hex()));
            }
        }
        PaletteFormat::Hex => {
            for c in colors {
                let hex = c.to_hex();
                let digits = if c.a == 255 { &hex[1..7] } else { &hex[1..] };
                out.push_str(digits);
                out.push('\n');
            }
        }
        PaletteFormat::Json => {
            out = serde_json::to_string_pretty(palette).expect("palette is always serialisable");
            out.push('\n');
        }
    }
    out
}

fn parse_gpl(text: &str) -> Result<Vec<Rgba8>> {
    let err = |line: usize, reason: String| Error::PaletteParse { line, reason };
    let mut lines = text
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l.trim()))
        .filter(|(_, l)| !l.is_empty());
    match lines.next() {
        Some((_, "GIMP Palette")) => {}
        Some((n, _)) => return Err(err(n, "first line must be `GIMP Palette`".into())),
        None => return Err(err(1, "file is empty".into())),
    }
    let mut channels = 3;
    let mut colors = Vec::new();
    for (n, line) in lines {
        if line.starts_with('#') || line.starts_with("Name:") || line.starts_with("Columns:") {
            continue;
        }
        if let Some(value) = line.strip_prefix("Channels:") {
            channels = match value.trim() {
                "RGB" => 3,
                "RGBA" => 4,
                other => return Err(err(n, format!("unsupported channels {other:?}"))),
            };
            continue;
        }
        let v: Vec<u8> = line
            .split_whitespace()
            .take(channels)
            .map(str::parse)
            .collect::<std::result::Result<_, _>>()
            .map_err(|_| err(n, format!("expected {channels} numbers from 0 to 255")))?;
        if v.len() < channels {
            return Err(err(n, format!("expected {channels} numbers from 0 to 255")));
        }
        let a = if channels == 4 { v[3] } else { 255 };
        colors.push(Rgba8 {
            r: v[0],
            g: v[1],
            b: v[2],
            a,
        });
    }
    Ok(colors)
}

fn parse_hex(text: &str) -> Result<Vec<Rgba8>> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| {
            Rgba8::parse_hex(l.trim()).map_err(|e| Error::PaletteParse {
                line: i + 1,
                reason: e.to_string(),
            })
        })
        .collect()
}

/// A Lospec palette download. Only the colour list is read; other keys (`name`, `author`, …) are ignored.
#[derive(Deserialize)]
struct LospecPalette {
    #[serde(alias = "colours")]
    colors: Vec<String>,
}

fn parse_json(text: &str) -> Result<Vec<Rgba8>> {
    let from_serde = |e: serde_json::Error| Error::PaletteParse {
        line: e.line(),
        reason: e.to_string(),
    };
    if !text.trim_start().starts_with('{') {
        return serde_json::from_str(text).map_err(from_serde);
    }
    let raw: LospecPalette = serde_json::from_str(text).map_err(from_serde)?;
    if raw.colors.len() > MAX_COLORS {
        return Err(CoreError::PaletteTooLarge(raw.colors.len()).into());
    }
    raw.colors
        .iter()
        .enumerate()
        .map(|(i, hex)| {
            Rgba8::parse_hex(hex).map_err(|e| Error::PaletteParse {
                line: 1,
                reason: format!("colors[{i}] {hex:?}: {e}"),
            })
        })
        .collect()
}
