use crate::color::Rgba8;
use crate::error::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const MAX_COLORS: usize = 256;

/// An ordered list of at most 256 colours; order is meaningful (index = palette slot).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "Vec<Rgba8>", into = "Vec<Rgba8>")]
pub struct Palette {
    colors: Vec<Rgba8>,
}

impl Palette {
    /// Fails with `E_PALETTE_TOO_LARGE` above 256 colours.
    ///
    /// ```
    /// use kilnlight_core::{color::Rgba8, palette::Palette};
    /// let p = Palette::new(vec![Rgba8::TRANSPARENT]).unwrap();
    /// assert_eq!(p.colors().len(), 1);
    /// ```
    pub fn new(colors: Vec<Rgba8>) -> Result<Palette> {
        if colors.len() > MAX_COLORS {
            return Err(Error::PaletteTooLarge(colors.len()));
        }
        Ok(Palette { colors })
    }

    pub fn colors(&self) -> &[Rgba8] {
        &self.colors
    }

    /// Index of the closest entry by squared RGB distance; ties → lowest index.
    /// Fully transparent entries are skipped; `None` if no entry qualifies.
    pub fn nearest(&self, c: Rgba8) -> Option<u8> {
        let d = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
        self.colors
            .iter()
            .enumerate()
            .filter(|(_, p)| p.a != 0)
            .min_by_key(|(_, p)| d(p.r, c.r) + d(p.g, c.g) + d(p.b, c.b))
            // At most 256 entries, so the index fits in u8.
            .map(|(i, _)| i as u8)
    }
}

impl TryFrom<Vec<Rgba8>> for Palette {
    type Error = Error;
    fn try_from(colors: Vec<Rgba8>) -> Result<Palette> {
        Palette::new(colors)
    }
}

impl From<Palette> for Vec<Rgba8> {
    fn from(p: Palette) -> Vec<Rgba8> {
        p.colors
    }
}
