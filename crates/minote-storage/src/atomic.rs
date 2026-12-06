use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use minote_core::{MiNoteError, Result};
use uuid::Uuid;

/// Crash-resilient atomic file write: write to `.tmp_<uuid>.tmp`, flush, validate length, then rename.
pub fn atomic_write_bytes(dst: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = dst
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data");
    let tmp_name = format!("{file_name}.tmp_{}.tmp", Uuid::new_v4().simple());
    let tmp_path = dst.with_file_name(tmp_name);

    let write_res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp_path)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(MiNoteError::Io(e));
    }

    let meta = fs::metadata(&tmp_path)?;
    if meta.len() != bytes.len() as u64 {
        let _ = fs::remove_file(&tmp_path);
        return Err(MiNoteError::Storage(format!(
            "atomic write verification mismatch for {}",
            dst.display()
        )));
    }

    if let Err(e) = fs::rename(&tmp_path, dst) {
        let _ = fs::remove_file(&tmp_path);
        return Err(MiNoteError::Io(e));
    }
    Ok(())
}
