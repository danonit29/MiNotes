use std::path::PathBuf;

/// Host-provided file dialog abstraction so `minote-app` stays free of OS UI crates (e.g. `rfd`).
pub trait FileDialogPort: Send {
    fn pick_file(&self, filter_name: &str, extensions: &[&str]) -> Option<PathBuf>;
    fn pick_files(&self, filter_name: &str, extensions: &[&str]) -> Vec<PathBuf>;
    fn pick_folder(&self) -> Option<PathBuf>;
    fn save_file(
        &self,
        default_name: &str,
        filter_name: &str,
        extensions: &[&str],
    ) -> Option<PathBuf>;
}

/// Default headless dialog implementation (used on Android and in unit/integration tests).
pub struct NoopFileDialog;

impl FileDialogPort for NoopFileDialog {
    fn pick_file(&self, _filter_name: &str, _extensions: &[&str]) -> Option<PathBuf> {
        None
    }

    fn pick_files(&self, _filter_name: &str, _extensions: &[&str]) -> Vec<PathBuf> {
        Vec::new()
    }

    fn pick_folder(&self) -> Option<PathBuf> {
        None
    }

    fn save_file(
        &self,
        _default_name: &str,
        _filter_name: &str,
        _extensions: &[&str],
    ) -> Option<PathBuf> {
        None
    }
}
