use std::fmt;
use std::path::PathBuf;

/// Every failure the io crate can report. Core errors pass through with their own codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Core(kilnlight_core::error::Error),
    Read { path: PathBuf, reason: String },
    Write { path: PathBuf, reason: String },
    PngDecode(String),
    PngEncode(String),
    Gif(String),
    ImageTooLarge { width: u32, height: u32 },
    PaletteParse { line: usize, reason: String },
    UnsafePath(String),
    UnknownFormat(String),
    AseFormat { offset: usize, reason: String },
    AseUnsupported(String),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::Core(e) => e.code(),
            Error::Read { .. } => "E_READ",
            Error::Write { .. } => "E_WRITE",
            Error::PngDecode(_) => "E_PNG_DECODE",
            Error::PngEncode(_) => "E_PNG_ENCODE",
            Error::Gif(_) => "E_GIF",
            Error::ImageTooLarge { .. } => "E_IMAGE_TOO_LARGE",
            Error::PaletteParse { .. } => "E_PALETTE_PARSE",
            Error::UnsafePath(_) => "E_UNSAFE_PATH",
            Error::UnknownFormat(_) => "E_UNKNOWN_FORMAT",
            Error::AseFormat { .. } => "E_ASE_FORMAT",
            Error::AseUnsupported(_) => "E_ASE_UNSUPPORTED",
        }
    }

    /// What the caller should do next.
    pub fn hint(&self) -> &'static str {
        match self {
            Error::Core(e) => e.hint(),
            Error::Read { .. } => "check the path exists and is readable",
            Error::Write { .. } => "check the directory exists and is writable",
            Error::PngDecode(_) => "re-export the image as PNG from your editor",
            Error::PngEncode(_) => "use an image of at least 1 x 1 pixels",
            Error::Gif(_) => "use frames of one size with at most 256 colours each",
            Error::ImageTooLarge { .. } => "keep each side at or below 16384 px",
            Error::PaletteParse { .. } => "fix the line shown (1-based)",
            Error::UnsafePath(_) => "use a relative path inside the project folder, without `..`",
            Error::UnknownFormat(_) => "use .gpl, .hex or .json",
            Error::AseFormat { .. } => {
                "re-save the file in Aseprite; if it still fails, report it with the file"
            }
            Error::AseUnsupported(_) => {
                "convert tilemap layers to normal layers, or split the file, then re-import"
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Core(e) => e.fmt(f),
            Error::Read { path, reason } => write!(f, "cannot read {}: {reason}", path.display()),
            Error::Write { path, reason } => write!(f, "cannot write {}: {reason}", path.display()),
            Error::PngDecode(m) => write!(f, "not a readable PNG: {m}"),
            Error::PngEncode(m) => write!(f, "cannot encode PNG: {m}"),
            Error::Gif(m) => write!(f, "cannot encode GIF: {m}"),
            Error::ImageTooLarge { width, height } => {
                write!(f, "image is {width} x {height} px (max 16384 per side)")
            }
            Error::PaletteParse { line, reason } => write!(f, "palette line {line}: {reason}"),
            Error::UnsafePath(p) => write!(f, "unsafe path {p:?}"),
            Error::UnknownFormat(p) => write!(f, "unknown palette format for {p:?}"),
            Error::AseFormat { offset, reason } => {
                write!(f, "malformed Aseprite file at byte {offset}: {reason}")
            }
            Error::AseUnsupported(what) => write!(f, "unsupported in Aseprite import: {what}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<kilnlight_core::error::Error> for Error {
    fn from(e: kilnlight_core::error::Error) -> Error {
        Error::Core(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
