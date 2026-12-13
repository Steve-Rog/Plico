use serde::{ser::SerializeStruct, Serialize, Serializer};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("{0}")]
    Clipboard(String),

    /// A LAN problem the frontend maps by its stable `code`; `message` is already localized.
    #[error("{message}")]
    Lan { code: &'static str, message: String },

    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

impl AppError {
    /// Wraps any displayable error (clipboard backend, image codec) as a `Clipboard` error.
    pub fn clipboard(err: impl std::fmt::Display) -> Self {
        AppError::Clipboard(err.to_string())
    }

    /// A user-readable error from the Rust i18n table, in the app language.
    pub fn user(key: crate::i18n::commands::Key) -> Self {
        AppError::Clipboard(crate::i18n::text(key).to_owned())
    }

    fn kind(&self) -> &'static str {
        match self {
            AppError::Clipboard(_) => "Clipboard",
            AppError::Lan { .. } => "Lan",
            AppError::Other(_) => "Other",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let code = match self {
            AppError::Lan { code, .. } => Some(*code),
            _ => None,
        };
        let mut s = serializer.serialize_struct("AppError", 2 + usize::from(code.is_some()))?;
        s.serialize_field("kind", self.kind())?;
        s.serialize_field("message", &self.to_string())?;
        if let Some(code) = code {
            s.serialize_field("code", code)?;
        }
        s.end()
    }
}

pub type Result<T> = std::result::Result<T, AppError>;
