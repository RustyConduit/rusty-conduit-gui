//! Native file dialogs whose result the page never sees as a path.
//!
//! [`FileDialogHandle`] shows the dialog from Rust, and [`DialogPathRegistry`] keeps the chosen
//! path. The page gets an opaque token and the file's name, and hands the token to the command that
//! reads or writes the file. A page that was taken over therefore cannot name a file of its own
//! choice: the user has to pick it in a dialog the page does not control.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
#[cfg(any(windows, target_os = "macos"))]
use tauri::Manager as _;
use tauri::{AppHandle, Runtime};
use tauri_plugin_dialog::DialogExt as _;
use uuid::Uuid;

use crate::controller::AppError;
#[cfg(any(windows, target_os = "macos"))]
use crate::window::MAIN_WINDOW;

/// Picks remembered at once. The oldest is forgotten first.
const MAX_PICKS: usize = 64;

/// What the user picked a file for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathAccess {
    /// Read an existing file.
    Open,
    /// Create or replace a file.
    Save,
}

/// What a dialog shows.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogOptions {
    pub title: String,
    /// The file name a save dialog starts with. Anything before the last separator is dropped.
    #[serde(default)]
    pub default_name: Option<String>,
    #[serde(default)]
    pub filters: Vec<FileFilter>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FileFilter {
    pub name: String,
    pub extensions: Vec<String>,
}

/// A picked file, as the page sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedFile {
    /// Names the file in the commands that read or write it, until the app quits.
    pub token: String,
    /// The file name without its directory, only for display.
    pub display_name: String,
}

struct Pick {
    token: Uuid,
    access: PathAccess,
    path: PathBuf,
}

/// The files picked in a native dialog, by token.
#[derive(Default)]
pub struct DialogPathRegistry(Mutex<VecDeque<Pick>>);

impl DialogPathRegistry {
    /// Remembers `path` for `access` and returns what the page may know about it.
    pub fn register(&self, access: PathAccess, path: PathBuf) -> PickedFile {
        let token = Uuid::new_v4();
        let display_name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let mut picks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if picks.len() == MAX_PICKS {
            picks.pop_front();
        }
        picks.push_back(Pick { token, access, path });
        PickedFile { token: token.to_string(), display_name }
    }

    /// The path behind `token`, if the user picked it for `access`. A token stays valid, so a
    /// preview can be followed by its import and a failed attempt by another.
    pub fn resolve(&self, token: &str, access: PathAccess) -> Result<PathBuf, AppError> {
        let picks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let pick = Uuid::parse_str(token)
            .ok()
            .and_then(|token| picks.iter().find(|pick| pick.token == token))
            .ok_or_else(|| AppError::Invalid("choose the file again with Browse".into()))?;
        if pick.access != access {
            return Err(AppError::Invalid(
                match access {
                    PathAccess::Open => "this file was chosen for saving, not for opening",
                    PathAccess::Save => "this file was chosen for opening, not for saving",
                }
                .into(),
            ));
        }
        Ok(pick.path.clone())
    }
}

/// Native dialogs, behind a trait so tests never open one.
pub trait FileDialogs: Send + Sync + 'static {
    /// Blocks until the user picks a file or cancels (`None`). Never called on the main thread.
    fn pick(&self, access: PathAccess, options: DialogOptions) -> Result<Option<PathBuf>, String>;
}

/// Managed Tauri state holding the dialog implementation.
#[derive(Clone)]
pub struct FileDialogHandle(Arc<dyn FileDialogs>);

impl FileDialogHandle {
    pub fn new(dialogs: impl FileDialogs) -> Self {
        Self(Arc::new(dialogs))
    }

    /// Shows a dialog and registers what was picked.
    pub fn pick(
        &self,
        registry: &DialogPathRegistry,
        access: PathAccess,
        options: DialogOptions,
    ) -> Result<Option<PickedFile>, AppError> {
        let path = self.0.pick(access, options).map_err(AppError::Io)?;
        Ok(path.map(|path| registry.register(access, path)))
    }
}

/// The dialogs of `tauri-plugin-dialog`, attached to the Manage Window.
pub struct PluginDialogs<R: Runtime>(pub AppHandle<R>);

impl<R: Runtime> FileDialogs for PluginDialogs<R> {
    fn pick(&self, access: PathAccess, options: DialogOptions) -> Result<Option<PathBuf>, String> {
        let mut dialog = self.0.dialog().file().set_title(options.title);
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(window) = self.0.get_webview_window(MAIN_WINDOW) {
            dialog = dialog.set_parent(&window);
        }
        if let Some(name) = options.default_name.as_deref().and_then(|n| Path::new(n).file_name()) {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
        for filter in &options.filters {
            let extensions: Vec<&str> = filter.extensions.iter().map(String::as_str).collect();
            dialog = dialog.add_filter(&filter.name, &extensions);
        }
        let picked = match access {
            PathAccess::Open => dialog.blocking_pick_file(),
            PathAccess::Save => dialog.set_can_create_directories(true).blocking_save_file(),
        };
        picked
            .map(|file| file.into_path().map_err(|e| format!("the chosen file cannot be used: {e}")))
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_resolve_only_for_the_access_they_were_picked_for() {
        let registry = DialogPathRegistry::default();
        let open = registry.register(PathAccess::Open, "/secret-dir/in.json".into());
        let save = registry.register(PathAccess::Save, "/secret-dir/out.json".into());
        assert_eq!((open.display_name.as_str(), save.display_name.as_str()), ("in.json", "out.json"));
        assert!(!format!("{open:?}{save:?}").contains("secret-dir"));

        for _ in 0..2 {
            assert_eq!(registry.resolve(&open.token, PathAccess::Open).unwrap(), Path::new("/secret-dir/in.json"));
            assert_eq!(registry.resolve(&save.token, PathAccess::Save).unwrap(), Path::new("/secret-dir/out.json"));
        }
        assert!(registry.resolve(&open.token, PathAccess::Save).is_err());
        assert!(registry.resolve(&save.token, PathAccess::Open).is_err());
    }

    #[test]
    fn raw_paths_and_unknown_tokens_are_refused_without_being_echoed() {
        let registry = DialogPathRegistry::default();
        registry.register(PathAccess::Open, "/etc/hosts".into());
        for token in ["/etc/hosts", "", "hosts", &Uuid::new_v4().to_string(), &Uuid::nil().to_string()] {
            let error = registry.resolve(token, PathAccess::Open).unwrap_err().to_string();
            assert!(token.is_empty() || !error.contains(token), "{error}");
        }
    }

    #[test]
    fn the_oldest_pick_is_forgotten_first() {
        let registry = DialogPathRegistry::default();
        let picks: Vec<PickedFile> = (0..=MAX_PICKS)
            .map(|i| registry.register(PathAccess::Open, format!("/f/{i}").into()))
            .collect();
        assert!(registry.resolve(&picks[0].token, PathAccess::Open).is_err());
        assert!(registry.resolve(&picks[1].token, PathAccess::Open).is_ok());
        assert!(registry.resolve(&picks[MAX_PICKS].token, PathAccess::Open).is_ok());
    }
}
