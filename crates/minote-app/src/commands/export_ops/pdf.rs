use minote_core::DocId;
use minote_pdf::LopdfEditor;

use crate::MiNoteEngineHandle;
use crate::export::pdf_builder::build_pdf_export_plan;

use super::sanitize_export_stem;

impl MiNoteEngineHandle {
    pub(in crate::commands) fn export_pdf(&mut self, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        let (title, has_pdf) = if let Some(s) = self.sessions.get(&doc_id) {
            (s.doc.title.clone(), s.doc.pdf_asset_path.is_some())
        } else if let Ok(loaded) = self.workspace.load_document(doc_id) {
            (loaded.title, loaded.pdf_asset_path.is_some())
        } else {
            self.set_status("Export failed: document not found", true);
            return;
        };
        let stem = sanitize_export_stem(&title);
        let default_name = if has_pdf {
            format!("{stem}.annotated.pdf")
        } else {
            format!("{stem}.pdf")
        };
        let Some(out_path) = self.file_dialog.save_file(&default_name, "PDF", &["pdf"]) else {
            if cfg!(target_os = "android") {
                self.set_status("Use export_pdf_to_path on Android", true);
            }
            return;
        };
        self.export_pdf_to_path(id_str, &out_path);
    }

    pub(in crate::commands) fn export_pdf_to_path(
        &mut self,
        id_str: &str,
        out_path: &std::path::Path,
    ) {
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

        let assets_dir = self.workspace.doc_dir(doc_id).join("assets");
        let (source_pdf, overlays) = build_pdf_export_plan(&doc, &assets_dir);

        match LopdfEditor::export_annotated_pdf(source_pdf, &overlays, out_path) {
            Ok(()) => self.set_status(format!("Exported PDF: {}", out_path.display()), false),
            Err(e) => self.set_status(format!("Export failed: {e}"), true),
        }
    }
}
