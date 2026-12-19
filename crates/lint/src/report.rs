use schemars::JsonSchema;
use serde::Serialize;

/// Version of the lint report format.
pub const LINT_SCHEMA_VERSION: u32 = 1;
/// Most regions listed per check; `measured` still counts all of them.
pub const MAX_REGIONS: usize = 32;

/// The result of linting one frame strip. Same pixels in, same report out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LintReport {
    pub schema: u32,
    pub frame_width: u32,
    pub frame_height: u32,
    pub frame_count: usize,
    /// Every check, in [`CheckId::ALL`] order.
    pub checks: Vec<CheckResult>,
    pub summary: Summary,
}

/// Stable check identifiers; agents may match on them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CheckId {
    /// Visible pixels whose RGB is not in the palette.
    PaletteFit,
    /// Visible pixels with no visible neighbour, including diagonals.
    StrayPixel,
    /// Large single-colour areas that usually want shading.
    FlatRegion,
    /// Art drawn as k×k blocks (k > 1) instead of one pixel per art pixel.
    PixelScale,
    /// Runs that break the detected block grid (mixed pixel sizes).
    OffGrid,
}

impl CheckId {
    pub const ALL: [CheckId; 5] = [
        CheckId::PaletteFit,
        CheckId::StrayPixel,
        CheckId::FlatRegion,
        CheckId::PixelScale,
        CheckId::OffGrid,
    ];

    pub fn severity(self) -> Severity {
        match self {
            CheckId::PaletteFit => Severity::Error,
            CheckId::StrayPixel | CheckId::PixelScale | CheckId::OffGrid => Severity::Warning,
            CheckId::FlatRegion => Severity::Info,
        }
    }

    /// What to do when the check fails.
    pub fn hint(self) -> &'static str {
        match self {
            CheckId::PaletteFit => {
                "recolour the listed pixels with palette colours, or add the colours to the palette"
            }
            CheckId::StrayPixel => "remove the listed pixels or connect them to nearby shapes",
            CheckId::FlatRegion => {
                "add shading or texture to the listed areas, or light the sprite"
            }
            CheckId::PixelScale => {
                "downscale the art by `measured` so one image pixel is one art pixel"
            }
            CheckId::OffGrid => "snap the listed runs to the block grid, or redraw the art at 1x",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Makes `summary.ok` false.
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pass,
    Fail,
    /// Not applicable to this input (for example, no palette).
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CheckResult {
    pub id: CheckId,
    pub severity: Severity,
    pub status: Status,
    /// Fails when `measured > threshold`.
    pub measured: u64,
    pub threshold: u64,
    pub hint: String,
    /// Up to [`MAX_REGIONS`] offending areas, ordered by frame, then y, then x.
    pub regions: Vec<Region>,
}

/// A rectangle inside one frame, in frame pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Region {
    pub frame: usize,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Counts of failed checks by severity. `ok` is true when no error-severity check failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Summary {
    pub errors: usize,
    pub warnings: usize,
    pub infos: usize,
    pub ok: bool,
}

impl CheckResult {
    pub(crate) fn measured(
        id: CheckId,
        measured: u64,
        threshold: u64,
        mut regions: Vec<Region>,
    ) -> CheckResult {
        let status = if measured > threshold {
            Status::Fail
        } else {
            Status::Pass
        };
        regions.sort_by_key(|r| (r.frame, r.y, r.x));
        regions.truncate(MAX_REGIONS);
        CheckResult {
            id,
            severity: id.severity(),
            status,
            measured,
            threshold,
            hint: id.hint().into(),
            regions,
        }
    }

    pub(crate) fn skipped(id: CheckId) -> CheckResult {
        CheckResult {
            id,
            severity: id.severity(),
            status: Status::Skipped,
            measured: 0,
            threshold: 0,
            hint: id.hint().into(),
            regions: Vec::new(),
        }
    }
}

impl Summary {
    pub(crate) fn of(checks: &[CheckResult]) -> Summary {
        let failed = |s: Severity| {
            checks
                .iter()
                .filter(|c| c.status == Status::Fail && c.severity == s)
                .count()
        };
        let errors = failed(Severity::Error);
        Summary {
            errors,
            warnings: failed(Severity::Warning),
            infos: failed(Severity::Info),
            ok: errors == 0,
        }
    }
}
