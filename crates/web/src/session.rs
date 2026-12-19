use kilnlight_core::compose::flatten;
use kilnlight_core::document::{Direction, Document};
use kilnlight_core::error::Error as CoreError;
use kilnlight_core::ops::{History, Op};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::error::Error as IoError;
use kilnlight_io::project::{load_project_with, project_files};
use kilnlight_light::render::render_lit;
use serde_json::json;
use std::collections::BTreeMap;

/// An error for the page, with the same fields as the CLI error object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewError {
    pub code: String,
    pub message: String,
    pub hint: String,
}

impl ViewError {
    pub fn new(code: &str, message: impl Into<String>, hint: &str) -> ViewError {
        ViewError {
            code: code.into(),
            message: message.into(),
            hint: hint.into(),
        }
    }

    /// Describes a missing entry in a prepared save-file list.
    pub fn index_out_of_range(index: usize, len: usize) -> ViewError {
        ViewError::new(
            "E_INDEX_OUT_OF_RANGE",
            format!("save file index {index} is out of range for {len} prepared files"),
            "call prepare_save first and use an index below its returned count",
        )
    }

    pub fn to_json(&self) -> String {
        json!({ "code": self.code, "message": self.message, "hint": self.hint }).to_string()
    }
}

impl From<CoreError> for ViewError {
    fn from(e: CoreError) -> ViewError {
        ViewError::new(e.code(), e.to_string(), e.hint())
    }
}

impl From<IoError> for ViewError {
    fn from(e: IoError) -> ViewError {
        ViewError::new(e.code(), e.to_string(), e.hint())
    }
}

/// One open project: undo history, the log of applied ops, and flattened strips cached until the next change.
#[derive(Debug, Clone)]
pub struct Session {
    history: History,
    applied: Vec<Op>,
    redone: Vec<Op>,
    /// Flattened visible strip, `[unlit, lit]`; `None` until first drawn after a change.
    flat: [Option<PixelBuffer>; 2],
}

impl Session {
    /// Opens a project from its manifest and a map of project-relative paths to bytes. A missing file is
    /// `E_READ` naming its path.
    ///
    /// ```
    /// use kilnlight_core::{document::Document, ops::{apply, Op}};
    /// use kilnlight_io::project::{project_files, MANIFEST};
    /// use kilnlight_web::session::Session;
    /// let doc = apply(&Document::new(2, 2).unwrap(), &Op::AddLayer { name: "ink".into(), index: None }).unwrap();
    /// let files: std::collections::BTreeMap<_, _> = project_files(&doc).unwrap().into_iter().collect();
    /// let manifest = String::from_utf8(files[MANIFEST].clone()).unwrap();
    /// assert_eq!(Session::open(&manifest, &files).unwrap().document(), &doc);
    /// ```
    pub fn open(
        manifest_json: &str,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Session, ViewError> {
        let doc = load_project_with(manifest_json, |rel| {
            files.get(rel).cloned().ok_or_else(|| IoError::Read {
                path: rel.into(),
                reason: "not in the opened folder".into(),
            })
        })?;
        Ok(Session {
            history: History::new(doc),
            applied: Vec::new(),
            redone: Vec::new(),
            flat: [None, None],
        })
    }

    pub fn document(&self) -> &Document {
        self.history.current()
    }

    /// Frame `index` of the visible layers flattened with their opacity, lit with `render_lit` or not; the same
    /// pixels `kilnlight export` writes for that frame at scale 1.
    pub fn frame(&mut self, index: usize, lit: bool) -> Result<PixelBuffer, ViewError> {
        let doc = self.history.current();
        if index >= doc.frames.len() {
            return Err(CoreError::IndexOutOfRange {
                index,
                len: doc.frames.len(),
            }
            .into());
        }
        let (w, h) = (doc.width as usize, doc.height as usize);
        if self.flat[lit as usize].is_none() {
            let strips: Vec<PixelBuffer> = if lit {
                render_lit(doc)
            } else {
                doc.layers.iter().map(|l| l.pixels.clone()).collect()
            };
            let visible: Vec<_> = doc
                .layers
                .iter()
                .zip(&strips)
                .filter(|(l, _)| l.visible)
                .map(|(l, s)| (s, l.opacity))
                .collect();
            self.flat[lit as usize] = Some(flatten(doc.strip_width(), doc.height, &visible)?);
        }
        let strip = self.flat[lit as usize].as_ref().expect("filled above");
        let row = doc.strip_width() as usize * 4;
        let bytes = (0..h)
            .flat_map(|y| {
                let start = y * row + index * w * 4;
                &strip.as_bytes()[start..start + w * 4]
            })
            .copied()
            .collect();
        Ok(PixelBuffer::from_raw(w as u32, h as u32, bytes)?)
    }

    /// Parses one op (unknown fields rejected, `E_BAD_OP`) and applies it. On error nothing changes.
    pub fn apply(&mut self, op_json: &str) -> Result<(), ViewError> {
        let op: Op = serde_json::from_str(op_json).map_err(|e| {
            ViewError::new(
                "E_BAD_OP",
                format!("invalid operation JSON: {e}"),
                "match schemas/op.v1.schema.json",
            )
        })?;
        self.history.apply(&op)?;
        self.applied.push(op);
        self.redone.clear();
        self.flat = [None, None];
        Ok(())
    }

    pub fn undo(&mut self) -> bool {
        let done = self.history.undo();
        if done {
            self.redone.extend(self.applied.pop());
            self.flat = [None, None];
        }
        done
    }

    pub fn redo(&mut self) -> bool {
        let done = self.history.redo();
        if done {
            self.applied.extend(self.redone.pop());
            self.flat = [None, None];
        }
        done
    }

    /// The ops applied since `open`, as a JSON array for `kilnlight op --ops-file`.
    pub fn ops_json(&self) -> String {
        serde_json::to_string(&self.applied).expect("ops always serialise")
    }

    /// Every project file of the current document, manifest last, for saving back to the folder.
    pub fn files(&self) -> Result<Vec<(String, Vec<u8>)>, ViewError> {
        Ok(project_files(self.history.current())?)
    }

    /// `(frame index, duration_ms)` for one pass of `tag` in its direction, or all frames forward for `None`.
    /// Ping-pong does not repeat the end frames: a 4-frame tag plays `0 1 2 3 2 1`.
    pub fn playback(&self, tag: Option<&str>) -> Result<Vec<(usize, u32)>, ViewError> {
        let doc = self.history.current();
        let last = doc.frames.len() - 1;
        let (from, to, direction) = match tag {
            None => (0, last, Direction::Forward),
            Some(name) => {
                let t = doc.tags.iter().find(|t| t.name == name).ok_or_else(|| {
                    ViewError::new(
                        "E_TAG_NOT_FOUND",
                        format!("no tag named {name:?}"),
                        "pick a tag listed in the document",
                    )
                })?;
                (t.from, t.to, t.direction)
            }
        };
        let forward: Vec<usize> = (from..=to).collect();
        let back: Vec<usize> = forward.iter().rev().copied().collect();
        let inner = |v: &[usize]| v.get(1..v.len().saturating_sub(1)).unwrap_or(&[]).to_vec();
        let order = match direction {
            Direction::Forward => forward,
            Direction::Reverse => back,
            Direction::PingPong => [forward.clone(), inner(&back)].concat(),
            Direction::PingPongReverse => [back.clone(), inner(&forward)].concat(),
        };
        Ok(order
            .into_iter()
            .map(|i| (i, doc.frames[i].duration_ms))
            .collect())
    }
}
