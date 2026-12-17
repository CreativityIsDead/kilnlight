use crate::error::{Error, Result};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// One straight-alpha RGBA8 colour. Serialises as `"#rrggbbaa"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba8 {
    pub const TRANSPARENT: Rgba8 = Rgba8 {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };

    /// Parses `#rrggbb` (opaque) or `#rrggbbaa`; the `#` is optional.
    ///
    /// ```
    /// use kilnlight_core::color::Rgba8;
    /// let c = Rgba8::parse_hex("#ff8000").unwrap();
    /// assert_eq!(c, Rgba8 { r: 255, g: 128, b: 0, a: 255 });
    /// assert_eq!(c.to_hex(), "#ff8000ff");
    /// ```
    pub fn parse_hex(s: &str) -> Result<Rgba8> {
        let h = s.strip_prefix('#').unwrap_or(s);
        let bad = || Error::BadColor(s.to_string());
        if !(h.len() == 6 || h.len() == 8) || !h.is_ascii() {
            return Err(bad());
        }
        let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).map_err(|_| bad());
        let a = if h.len() == 8 { byte(6)? } else { 255 };
        Ok(Rgba8 {
            r: byte(0)?,
            g: byte(2)?,
            b: byte(4)?,
            a,
        })
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
    }
}

impl TryFrom<String> for Rgba8 {
    type Error = Error;
    fn try_from(s: String) -> Result<Rgba8> {
        Rgba8::parse_hex(&s)
    }
}

impl From<Rgba8> for String {
    fn from(c: Rgba8) -> String {
        c.to_hex()
    }
}

impl JsonSchema for Rgba8 {
    fn schema_name() -> Cow<'static, str> {
        "Rgba8".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": "^#?([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$"
        })
    }
}
