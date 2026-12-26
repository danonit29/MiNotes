//! PDF/MiNote/Image export and PDF merge/split command handlers.

mod image;
mod pdf;

use minote_core::DocId;
use minote_pdf::LopdfEditor;

use crate::MiNoteEngineHandle;

pub(super) fn sanitize_export_stem(title: &str) -> String {
    let mut base = title.trim();
    loop {
        let mut stripped = false;
        for ext in [".minote", ".pdf", ".png", ".jpg", ".jpeg"] {
            if base.len() >= ext.len() && base[base.len() - ext.len()..].eq_ignore_ascii_case(ext)
            {
                base = &base[..base.len() - ext.len()];
                stripped = true;
            }
        }
        if !stripped {
            break;
        }
    }
    let cleaned: String = base
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            other => other,
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.');
    if trimmed.is_empty() {
        "document".to_string()
    } else {
        trimmed.to_string()
    }
}

impl MiNoteEngineHandle {
    pub(super) fn export_minote(&mut self, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        self.hydrate_all_pages(doc_id);
        let doc = if let Some(s) = self.sessions.get(&doc_id) {
            s.doc.clone()
        } else if let Ok(loaded) = self.workspace.load_document(doc_id) {
            loaded
        } else {
            self.set_status("Export failed: document not found", true);
            return;
        };
        let stem = sanitize_export_stem(&doc.title);
        let Some(out_path) = rfd::FileDialog::new()
            .set_file_name(format!("{stem}.minote"))
            .add_filter("MiNotes Package", &["minote"])
            .save_file()
        else {
            return;
        };
        match self.workspace.export_minote_archive(&doc, &out_path) {
            Ok(()) => self.set_status(format!("Exported MiNotes: {}", out_path.display()), false),
            Err(e) => self.set_status(format!("Export error: {e}"), true),
        }
    }

    pub(super) fn merge_pdfs(&mut self) {
        let Some(files) = rfd::FileDialog::new()
            .add_filter("PDF", &["pdf"])
            .pick_files()
        else {
            return;
        };
        if files.len() < 2 {
            self.set_status("Select at least 2 PDFs to merge", true);
            return;
        }
        let Some(out) = rfd::FileDialog::new()
            .set_file_name("merged.pdf")
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return;
        };
        let refs: Vec<&std::path::Path> = files.iter().map(|p| p.as_path()).collect();
        match LopdfEditor::merge_pdfs(&refs, &out) {
            Ok(()) => {
                self.set_status(format!("Merged {} PDFs", files.len()), false);
                self.import_pdf_path(&out, None);
            }
            Err(e) => self.set_status(format!("Merge failed: {e}"), true),
        }
    }

    pub(super) fn split_current_pdf(&mut self) {
        let Some(id) = self.active_doc_id else {
            return;
        };
        let Some(s) = self.sessions.get(&id) else {
            return;
        };
        let Some(src) = &s.doc.pdf_asset_path else {
            return;
        };
        let page_num = (s.viewport.current_page as u32) + 1;
        let Some(out) = rfd::FileDialog::new()
            .set_file_name(format!("split_page_{page_num}.pdf"))
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return;
        };
        match LopdfEditor::split_pdf(src, &[page_num], &out) {
            Ok(()) => self.set_status(format!("Extracted page {page_num}"), false),
            Err(e) => self.set_status(format!("Split failed: {e}"), true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::image::encode_image_bytes;
    use super::pdf::paginate_text_document_overlays;
    use super::sanitize_export_stem;

    #[test]
    fn sanitize_export_stem_cleans_windows_chars_and_extensions() {
        assert_eq!(sanitize_export_stem("Lecture 01: Intro?.pdf"), "Lecture 01_ Intro_");
        assert_eq!(sanitize_export_stem("My Notes.minote.minote"), "My Notes");
        assert_eq!(sanitize_export_stem("   ...  "), "document");
        assert_eq!(sanitize_export_stem("a/b\\c*d\"e<f>g|h."), "a_b_c_d_e_f_g_h");
    }

    #[test]
    fn encode_image_bytes_writes_valid_png_and_jpeg_headers() {
        let rgba = vec![
            211, 50, 64, 255, 255, 255, 255, 0, 30, 144, 255, 128, 0, 0, 0, 255,
        ];
        let png = encode_image_bytes(2, 2, &rgba, false).expect("png encode");
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);

        let jpg = encode_image_bytes(2, 2, &rgba, true).expect("jpeg encode");
        assert_eq!(&jpg[0..2], &[0xFF, 0xD8]);
    }

    #[test]
    fn paginate_text_document_overlays_splits_long_text() {
        let body = (0..45)
            .map(|i| format!("Dòng tiếng Việt số {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let overlays = paginate_text_document_overlays(&body);
        assert_eq!(overlays.len(), 2);
        assert_eq!(overlays[0].page_index, 0);
        assert_eq!(overlays[1].page_index, 1);
    }
}
