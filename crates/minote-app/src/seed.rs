//! First-launch sample library seeding (3 folders, 4 notebooks, 1 sample textbook PDF).

use minote_core::{ColorRgba, DocId, FolderId, PaperColor, PaperSize, PaperTemplate};
use minote_engine::{
    DocumentKind, FolderItem, LibraryFilter, NoteDocument, Page, create_sample_calculus_notebook,
};
use minote_pdf::{AutoPdfBackend, PdfBackend, PdfSource, ReadingColors, generate_sample_physics_pdf};
use minote_storage::MiNoteWorkspace;

pub(crate) fn seed_sample_data_if_empty(ws: &MiNoteWorkspace) -> minote_core::Result<()> {
    let existing = ws.db.list_documents(LibraryFilter::AllDocuments, "")?;
    let trash = ws.db.list_documents(LibraryFilter::Trash, "")?;
    let folders = ws.db.list_folders()?;
    if !existing.is_empty() || !trash.is_empty() || !folders.is_empty() {
        return Ok(());
    }

    let math = FolderItem {
        id: FolderId::new(),
        name: "Mathematics".into(),
        parent_id: None,
        item_count: 0,
        color: ColorRgba::rgb(245, 194, 66),
        is_favorite: false,
    };
    let physics = FolderItem {
        id: FolderId::new(),
        name: "Physics".into(),
        parent_id: None,
        item_count: 0,
        color: ColorRgba::rgb(34, 197, 94),
        is_favorite: false,
    };
    let personal = FolderItem {
        id: FolderId::new(),
        name: "Personal".into(),
        parent_id: None,
        item_count: 0,
        color: ColorRgba::rgb(239, 108, 87),
        is_favorite: false,
    };
    ws.db.upsert_folder(&math)?;
    ws.db.upsert_folder(&physics)?;
    ws.db.upsert_folder(&personal)?;

    let now = chrono::Utc::now();

    let mut calc = create_sample_calculus_notebook(Some(math.id));
    calc.modified_at = now - chrono::Duration::hours(2);
    ws.save_document(&calc)?;

    let mut em = NoteDocument::new_notebook(
        "Electromagnetism".into(),
        PaperSize::A4Landscape,
        PaperTemplate::Ruled,
        PaperColor::PureWhite,
        ColorRgba::rgb(139, 92, 246),
        Some(physics.id),
    );
    em.modified_at = now - chrono::Duration::hours(5);
    ws.save_document(&em)?;

    let pdf_doc_id = DocId::new();
    let pdf_asset = ws.doc_dir(pdf_doc_id).join("assets").join("original.pdf");
    if generate_sample_physics_pdf(&pdf_asset).is_ok() {
        let mut backend = AutoPdfBackend::new();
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
            let pdf_time = now - chrono::Duration::days(1);
            let mut pdf_doc = NoteDocument {
                id: pdf_doc_id,
                title: "University Physics.pdf".into(),
                kind: DocumentKind::PdfDocument,
                folder_id: Some(physics.id),
                cover_color: ColorRgba::rgb(38, 92, 156),
                pages,
                pdf_asset_path: Some(pdf_asset),
                reading_colors: ReadingColors::default(),
                text_body: "Kinematics Newton Laws Gauss Electrostatics".into(),
                created_at: pdf_time,
                modified_at: pdf_time,
                revisions: Default::default(),
            };
            if let Some(first) = pdf_doc.pages.first_mut() {
                first.bookmarked = true;
            }
            ws.save_document(&pdf_doc)?;
        }
    }

    let mut la = NoteDocument::new_notebook(
        "Linear Algebra".into(),
        PaperSize::A4Landscape,
        PaperTemplate::DotGrid,
        PaperColor::PureWhite,
        ColorRgba::rgb(74, 185, 112),
        Some(math.id),
    );
    la.modified_at = now - chrono::Duration::days(2);
    ws.save_document(&la)?;

    let mut de = NoteDocument::new_notebook(
        "Differential Equations".into(),
        PaperSize::A4Landscape,
        PaperTemplate::Grid,
        PaperColor::PureWhite,
        ColorRgba::rgb(168, 132, 232),
        Some(personal.id),
    );
    de.modified_at = now - chrono::Duration::days(3);
    ws.save_document(&de)?;

    Ok(())
}
