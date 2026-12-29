//! PDF/MiNote/Image export and PDF merge/split command handlers.

mod image;
mod pdf;

use minote_core::DocId;
use minote_engine::PageBackground;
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
    } else if is_windows_reserved_name(trimmed) {
        format!("{trimmed}_file")
    } else {
        trimmed.to_string()
    }
}

fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let upper = stem.to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    if let Some(num) = upper.strip_prefix("COM").or_else(|| upper.strip_prefix("LPT")) {
        return num.len() == 1 && matches!(num.as_bytes()[0], b'1'..=b'9');
    }
    false
}

impl MiNoteEngineHandle {
    pub(super) fn export_minote(&mut self, id_str: &str) {
        #[cfg(target_os = "android")]
        {
            let _ = id_str;
            self.set_status("Use export_minote_to_path on Android", true);
        }
        #[cfg(not(target_os = "android"))]
        {
            let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
                return;
            };
            let doc_id = DocId::from_uuid(uuid);
            let title = if let Some(s) = self.sessions.get(&doc_id) {
                s.doc.title.clone()
            } else if let Ok(loaded) = self.workspace.load_document(doc_id) {
                loaded.title
            } else {
                self.set_status("Export failed: document not found", true);
                return;
            };
            let stem = sanitize_export_stem(&title);
            let Some(out_path) = rfd::FileDialog::new()
                .set_file_name(format!("{stem}.minote"))
                .add_filter("MiNotes Package", &["minote"])
                .save_file()
            else {
                return;
            };
            self.export_minote_to_path(id_str, &out_path);
        }
    }

    pub(super) fn export_minote_to_path(&mut self, id_str: &str, out_path: &std::path::Path) {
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
        match self.workspace.export_minote_archive(&doc, out_path) {
            Ok(()) => self.set_status(format!("Exported MiNotes: {}", out_path.display()), false),
            Err(e) => self.set_status(format!("Export error: {e}"), true),
        }
    }

    pub(super) fn merge_pdfs(&mut self) {
        #[cfg(target_os = "android")]
        self.set_status("Use merge_pdfs_to_path on Android", true);
        #[cfg(not(target_os = "android"))]
        {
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
            self.merge_pdfs_to_path(&files, &out);
        }
    }

    pub(super) fn merge_pdfs_to_path(
        &mut self,
        files: &[std::path::PathBuf],
        out: &std::path::Path,
    ) {
        if files.len() < 2 {
            self.set_status("Select at least 2 PDFs to merge", true);
            return;
        }
        let refs: Vec<&std::path::Path> = files.iter().map(|p| p.as_path()).collect();
        match LopdfEditor::merge_pdfs(&refs, out) {
            Ok(()) => {
                self.set_status(format!("Merged {} PDFs", files.len()), false);
                self.import_pdf_path(out, None);
            }
            Err(e) => self.set_status(format!("Merge failed: {e}"), true),
        }
    }

    pub(super) fn split_current_pdf(&mut self) {
        #[cfg(target_os = "android")]
        self.set_status("Use split_current_pdf_to_path on Android", true);
        #[cfg(not(target_os = "android"))]
        {
            let Some(id) = self.active_doc_id else {
                return;
            };
            let page_num = {
                let Some(s) = self.sessions.get(&id) else {
                    return;
                };
                if s.doc.pdf_asset_path.is_none() {
                    return;
                }
                match s
                    .doc
                    .pages
                    .get(s.viewport.current_page)
                    .map(|p| &p.background)
                {
                    Some(PageBackground::PdfPage { pdf_page_index, .. }) => {
                        Some(pdf_page_index + 1)
                    }
                    Some(PageBackground::Paper { .. }) => None,
                    None => return,
                }
            };
            let Some(page_num) = page_num else {
                self.set_status("Current page is a blank note page, not a PDF page", true);
                return;
            };
            let Some(out) = rfd::FileDialog::new()
                .set_file_name(format!("split_page_{page_num}.pdf"))
                .add_filter("PDF", &["pdf"])
                .save_file()
            else {
                return;
            };
            self.split_current_pdf_to_path(&out);
        }
    }

    pub(super) fn split_current_pdf_to_path(&mut self, out: &std::path::Path) {
        let Some(id) = self.active_doc_id else {
            return;
        };
        let (src, page_num) = {
            let Some(s) = self.sessions.get(&id) else {
                return;
            };
            let Some(src) = s.doc.pdf_asset_path.clone() else {
                return;
            };
            match s
                .doc
                .pages
                .get(s.viewport.current_page)
                .map(|p| &p.background)
            {
                Some(PageBackground::PdfPage { pdf_page_index, .. }) => {
                    (src, Some(pdf_page_index + 1))
                }
                Some(PageBackground::Paper { .. }) => (src, None),
                None => return,
            }
        };
        let Some(page_num) = page_num else {
            self.set_status("Current page is a blank note page, not a PDF page", true);
            return;
        };
        match LopdfEditor::split_pdf(&src, &[page_num], out) {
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
        assert_eq!(sanitize_export_stem("CON.pdf"), "CON_file");
        assert_eq!(sanitize_export_stem("nul"), "nul_file");
        assert_eq!(sanitize_export_stem("com1.minote"), "com1_file");
        assert_eq!(sanitize_export_stem("LPT9.png"), "LPT9_file");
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
