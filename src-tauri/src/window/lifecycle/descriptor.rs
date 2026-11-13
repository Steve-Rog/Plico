//! Declarative window descriptors and their static registry.
//!
//! Each window is declared here once; show / hide / close / destroy-and-rebuild all look it up,
//! instead of `if label == ...` branches everywhere. A new window gets lifecycle support from
//! one entry in [`DESCRIPTORS`].

use tauri::AppHandle;

use super::super::{
    build_onboarding_window, build_preference_window, build_update_window, preview, text_editor,
    CLIPBOARD_PREVIEW_WINDOW_LABEL, CLIPBOARD_WINDOW_LABEL, ONBOARDING_WINDOW_LABEL,
    PREFERENCE_WINDOW_LABEL, UPDATE_WINDOW_LABEL,
};
use crate::core::Result;

#[cfg(target_os = "windows")]
use crate::menu::context_window::{
    build_context_menu_window, build_context_submenu_window, CONTEXT_MENU_WINDOW_LABEL,
    CONTEXT_SUBMENU_WINDOW_LABEL,
};

/// Keep / destroy policy of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetainPolicy {
    /// Keep the instance forever, never destroyed when hidden (main).
    Permanent,
    /// Destroy the WebView after the user's idle seconds hidden; rebuilt when opened.
    DestroyWhenIdle,
}

impl RetainPolicy {
    /// Stable literal for the debug snapshot.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Permanent => "permanent",
            Self::DestroyWhenIdle => "destroyWhenIdle",
        }
    }
}

/// Declarative description of one window.
#[derive(Clone, Copy)]
pub struct WindowDescriptor {
    /// Tauri window label.
    pub label: &'static str,
    /// Whether lifecycle events (`window://lifecycle`) are broadcast to the frontend.
    pub emits_lifecycle: bool,
    /// Keep / destroy policy.
    pub retain_policy: RetainPolicy,
    /// Rebuild function. A destroyed `DestroyWhenIdle` window is rebuilt with it by its opening
    /// entry point;
    /// `Permanent` windows are never rebuilt: `None`.
    pub build: Option<fn(&AppHandle) -> Result<()>>,
}

/// Static declarations of every window. Add new windows here.
static DESCRIPTORS: &[WindowDescriptor] = &[
    WindowDescriptor {
        label: CLIPBOARD_WINDOW_LABEL,
        emits_lifecycle: true,
        retain_policy: RetainPolicy::Permanent,
        build: None,
    },
    WindowDescriptor {
        label: PREFERENCE_WINDOW_LABEL,
        emits_lifecycle: true,
        retain_policy: RetainPolicy::DestroyWhenIdle,
        build: Some(build_preference_window),
    },
    WindowDescriptor {
        label: ONBOARDING_WINDOW_LABEL,
        emits_lifecycle: true,
        retain_policy: RetainPolicy::DestroyWhenIdle,
        build: Some(build_onboarding_window),
    },
    WindowDescriptor {
        label: UPDATE_WINDOW_LABEL,
        emits_lifecycle: true,
        retain_policy: RetainPolicy::DestroyWhenIdle,
        build: Some(build_update_window),
    },
    WindowDescriptor {
        label: CLIPBOARD_PREVIEW_WINDOW_LABEL,
        emits_lifecycle: true,
        retain_policy: RetainPolicy::DestroyWhenIdle,
        build: Some(preview::build_clipboard_preview_window),
    },
    WindowDescriptor {
        label: text_editor::TEXT_EDITOR_WINDOW_LABEL,
        emits_lifecycle: true,
        retain_policy: RetainPolicy::DestroyWhenIdle,
        build: Some(text_editor::build_text_editor_window),
    },
    #[cfg(target_os = "windows")]
    WindowDescriptor {
        label: CONTEXT_MENU_WINDOW_LABEL,
        emits_lifecycle: true,
        retain_policy: RetainPolicy::DestroyWhenIdle,
        build: Some(build_context_menu_window),
    },
    #[cfg(target_os = "windows")]
    WindowDescriptor {
        label: CONTEXT_SUBMENU_WINDOW_LABEL,
        emits_lifecycle: true,
        retain_policy: RetainPolicy::DestroyWhenIdle,
        build: Some(build_context_submenu_window),
    },
];

/// Descriptor by label; `None` for a label not declared.
pub fn descriptor_for(label: &str) -> Option<&'static WindowDescriptor> {
    DESCRIPTORS.iter().find(|d| d.label == label)
}

/// Every window descriptor, for the lifecycle debug snapshot.
pub fn descriptors() -> &'static [WindowDescriptor] {
    DESCRIPTORS
}
