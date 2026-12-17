use crate::color::Rgba8;
use crate::error::{Error, Result};

/// A width x height RGBA8 image, row-major, 4 bytes per pixel, straight alpha.
///
/// ```
/// use kilnlight_core::{color::Rgba8, pixels::PixelBuffer};
/// let mut img = PixelBuffer::new(2, 1).unwrap();
/// img.set(1, 0, Rgba8 { r: 9, g: 8, b: 7, a: 255 }).unwrap();
/// assert_eq!(img.as_bytes(), &[0, 0, 0, 0, 9, 8, 7, 255]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PixelBuffer {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl PixelBuffer {
    /// A fully transparent image.
    pub fn new(width: u32, height: u32) -> Result<PixelBuffer> {
        let len = byte_len(width, height)?;
        Ok(PixelBuffer {
            width,
            height,
            data: vec![0; len],
        })
    }

    /// Wraps existing RGBA8 bytes without copying.
    pub fn from_raw(width: u32, height: u32, data: Vec<u8>) -> Result<PixelBuffer> {
        let expected = byte_len(width, height)?;
        if data.len() != expected {
            return Err(Error::SizeMismatch {
                expected,
                actual: data.len(),
            });
        }
        Ok(PixelBuffer {
            width,
            height,
            data,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }

    pub fn get(&self, x: u32, y: u32) -> Option<Rgba8> {
        let i = self.offset(x, y)?;
        let p = &self.data[i..i + 4];
        Some(Rgba8 {
            r: p[0],
            g: p[1],
            b: p[2],
            a: p[3],
        })
    }

    pub fn set(&mut self, x: u32, y: u32, c: Rgba8) -> Result<()> {
        let i = self.offset(x, y).ok_or(Error::OutOfBounds { x, y })?;
        self.data[i..i + 4].copy_from_slice(&[c.r, c.g, c.b, c.a]);
        Ok(())
    }

    fn offset(&self, x: u32, y: u32) -> Option<usize> {
        (x < self.width && y < self.height)
            .then(|| (y as usize * self.width as usize + x as usize) * 4)
    }
}

fn byte_len(width: u32, height: u32) -> Result<usize> {
    if width == 0 || height == 0 {
        return Err(Error::ZeroSize);
    }
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or(Error::SizeMismatch {
            expected: usize::MAX,
            actual: 0,
        })
}
