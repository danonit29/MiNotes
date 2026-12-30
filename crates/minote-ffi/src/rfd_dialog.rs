#[cfg(not(target_os = "android"))]
use std::path::PathBuf;

#[cfg(not(target_os = "android"))]
use minote_app::FileDialogPort;

#[cfg(not(target_os = "android"))]
pub(crate) struct RfdFileDialog;

#[cfg(not(target_os = "android"))]
impl FileDialogPort for RfdFileDialog {
    fn pick_file(&self, filter_name: &str, extensions: &[&str]) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .add_filter(filter_name, extensions)
            .pick_file()
    }

    fn pick_files(&self, filter_name: &str, extensions: &[&str]) -> Vec<PathBuf> {
        rfd::FileDialog::new()
            .add_filter(filter_name, extensions)
            .pick_files()
            .unwrap_or_default()
    }

    fn pick_folder(&self) -> Option<PathBuf> {
        rfd::FileDialog::new().pick_folder()
    }

    fn save_file(
        &self,
        default_name: &str,
        filter_name: &str,
        extensions: &[&str],
    ) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_file_name(default_name)
            .add_filter(filter_name, extensions)
            .save_file()
    }
}
