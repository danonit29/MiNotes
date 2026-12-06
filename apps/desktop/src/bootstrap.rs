use std::path::PathBuf;

use minote_core::{ColorRgba, DocId, PaperColor, PaperSize, PaperTemplate, Result};
use minote_engine::{
    DocumentKind, FolderItem, LibraryFilter, NoteDocument, Page, create_sample_calculus_notebook,
};
use minote_pdf::{HayroPdfBackend, PdfBackend, PdfSource, generate_sample_physics_pdf};
use minote_storage::MiNoteWorkspace;

#[must_use]
pub fn resolve_data_root() -> PathBuf {
    if let Ok(custom) = std::env::var("MINOTE_DATA_DIR")
        && !custom.trim().is_empty()
    {
        return PathBuf::from(custom);
    }
    if let Ok(cwd) = std::env::current_dir()
        && cwd.join("Cargo.toml").exists()
    {
        return cwd.join("MiNoteData");
    }
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        return exe_dir.join("MiNoteData");
    }
    PathBuf::from("MiNoteData")
}

pub fn init_workspace_with_samples() -> Result<MiNoteWorkspace> {
    let root = resolve_data_root();
    let ws = MiNoteWorkspace::open(root)?;

    let existing_docs = ws.db.list_documents(LibraryFilter::AllDocuments, "")?;
    let existing_trash = ws.db.list_documents(LibraryFilter::Trash, "")?;
    if existing_docs.is_empty() && existing_trash.is_empty() {
        let math_folder = FolderItem {
            id: Default::default(),
            name: "Mathematics".into(),
            parent_id: None,
            item_count: 0,
        };
        let physics_folder = FolderItem {
            id: Default::default(),
            name: "Physics".into(),
            parent_id: None,
            item_count: 0,
        };
        let personal_folder = FolderItem {
            id: Default::default(),
            name: "Personal".into(),
            parent_id: None,
            item_count: 0,
        };
        ws.db.upsert_folder(&math_folder)?;
        ws.db.upsert_folder(&physics_folder)?;
        ws.db.upsert_folder(&personal_folder)?;

        // 1. Sample Calculus Notes
        let calc = create_sample_calculus_notebook(Some(math_folder.id));
        ws.save_document(&calc)?;

        // 2. Sample University Physics PDF
        let pdf_doc_id = DocId::new();
        let pdf_asset = ws.doc_dir(pdf_doc_id).join("assets").join("original.pdf");
        if generate_sample_physics_pdf(&pdf_asset).is_ok() {
            let mut backend = HayroPdfBackend::new();
            if let Ok(handle) = backend.open(PdfSource::Path(pdf_asset.clone())) {
                let count = backend.page_count(handle).unwrap_or(1);
                let mut pages = Vec::with_capacity(count as usize);
                for i in 0..count {
                    let info = backend.page_info(handle, i).ok();
                    let w = info.as_ref().map_or(595.0, |x| x.width_pt);
                    let h = info.as_ref().map_or(842.0, |x| x.height_pt);
                    pages.push(Page::new_pdf(i, w, h));
                }
                backend.close(handle);

                let now = chrono::Utc::now();
                let mut pdf_doc = NoteDocument {
                    id: pdf_doc_id,
                    title: "University Physics.pdf".into(),
                    kind: DocumentKind::PdfDocument,
                    folder_id: Some(physics_folder.id),
                    cover_color: ColorRgba::rgb(38, 92, 156),
                    pages,
                    pdf_asset_path: Some(pdf_asset),
                    reading_colors: Default::default(),
                    text_body: "Kinematics Newton Laws Gauss Electrostatics".into(),
                    created_at: now,
                    modified_at: now,
                    revisions: Default::default(),
                };
                if let Some(first) = pdf_doc.pages.first_mut() {
                    first.bookmarked = true;
                }
                ws.save_document(&pdf_doc)?;
            }
        }

        // 3. Linear Algebra Notebook
        let la = NoteDocument::new_notebook(
            "Linear Algebra".into(),
            PaperSize::A4Portrait,
            PaperTemplate::DotGrid,
            PaperColor::WarmCream,
            ColorRgba::rgb(52, 168, 83),
            Some(math_folder.id),
        );
        ws.save_document(&la)?;
    }

    Ok(ws)
}
