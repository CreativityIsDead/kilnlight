use std::fmt;

/// Every failure the core can report. `code()` is stable and safe for agents to match on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    ZeroSize,
    SizeMismatch { expected: usize, actual: usize },
    OutOfBounds { x: u32, y: u32 },
    IndexOutOfRange { index: usize, len: usize },
    BadColor(String),
    PaletteTooLarge(usize),
    LayerNotFound(String),
    DuplicateLayer(String),
    UnsupportedSchema(u32),
    InvalidDocument(String),
    InvalidNormal { x: u32, y: u32 },
    PresetNotFound(String),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::ZeroSize => "E_ZERO_SIZE",
            Error::SizeMismatch { .. } => "E_SIZE_MISMATCH",
            Error::OutOfBounds { .. } => "E_OUT_OF_BOUNDS",
            Error::IndexOutOfRange { .. } => "E_INDEX_OUT_OF_RANGE",
            Error::BadColor(_) => "E_BAD_COLOR",
            Error::PaletteTooLarge(_) => "E_PALETTE_TOO_LARGE",
            Error::LayerNotFound(_) => "E_LAYER_NOT_FOUND",
            Error::DuplicateLayer(_) => "E_DUPLICATE_LAYER",
            Error::UnsupportedSchema(_) => "E_UNSUPPORTED_SCHEMA",
            Error::InvalidDocument(_) => "E_INVALID_DOCUMENT",
            Error::InvalidNormal { .. } => "E_NORMAL_INVALID",
            Error::PresetNotFound(_) => "E_PRESET_NOT_FOUND",
        }
    }

    /// What the caller should do next.
    pub fn hint(&self) -> &'static str {
        match self {
            Error::ZeroSize => "use a width and height of at least 1",
            Error::SizeMismatch { .. } => "pass exactly width * height * 4 RGBA bytes",
            Error::OutOfBounds { .. } => "use coordinates inside the frame",
            Error::IndexOutOfRange { .. } => "use an index from 0 to the length shown",
            Error::BadColor(_) => "write colours as #rrggbb or #rrggbbaa",
            Error::PaletteTooLarge(_) => "reduce the palette to 256 colours or fewer",
            Error::LayerNotFound(_) => "list layers and use an existing name",
            Error::DuplicateLayer(_) => "pick a layer name that is not already used",
            Error::UnsupportedSchema(_) => "upgrade Kilnlight or migrate the document",
            Error::InvalidDocument(_) => "fix the field named in the message",
            Error::InvalidNormal { .. } => {
                "encode normals as 128 + component, so every channel of a normal pixel is 1 to 255"
            }
            Error::PresetNotFound(_) => {
                "list presets with `kilnlight preset list`; built-in presets cannot be deleted"
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::ZeroSize => write!(f, "image size is zero"),
            Error::SizeMismatch { expected, actual } => {
                write!(f, "expected {expected} bytes, got {actual}")
            }
            Error::OutOfBounds { x, y } => write!(f, "pixel ({x}, {y}) is out of bounds"),
            Error::IndexOutOfRange { index, len } => {
                write!(f, "index {index} is outside 0..={len}")
            }
            Error::BadColor(s) => write!(f, "not a colour: {s:?}"),
            Error::PaletteTooLarge(n) => write!(f, "palette has {n} colours (max 256)"),
            Error::LayerNotFound(n) => write!(f, "no layer named {n:?}"),
            Error::DuplicateLayer(n) => write!(f, "layer {n:?} already exists"),
            Error::UnsupportedSchema(v) => write!(f, "schema version {v} is not supported"),
            Error::InvalidDocument(m) => write!(f, "invalid document: {m}"),
            Error::InvalidNormal { x, y } => {
                write!(f, "normal pixel ({x}, {y}) has a zero colour channel")
            }
            Error::PresetNotFound(n) => write!(f, "no lighting preset named {n:?}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
