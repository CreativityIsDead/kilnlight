use serde_json::{Value, json};

/// Same shape as `CliError`: stable code, what happened, what to do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioError {
    pub code: &'static str,
    pub path: String,
    pub message: String,
    pub hint: &'static str,
}

impl StudioError {
    /// Builds one error. `path` is a JSON pointer into the blueprint, or empty.
    ///
    /// ```
    /// use kilnlight_studio::error::StudioError;
    /// let e = StudioError::new("E_BP_SIZE", "", "too big", "shrink the file");
    /// assert_eq!(e.to_json()["code"], "E_BP_SIZE");
    /// ```
    pub fn new(
        code: &'static str,
        path: impl Into<String>,
        message: impl Into<String>,
        hint: &'static str,
    ) -> Self {
        Self {
            code,
            path: path.into(),
            message: message.into(),
            hint,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({"code": self.code, "path": self.path, "message": self.message, "hint": self.hint})
    }
}
