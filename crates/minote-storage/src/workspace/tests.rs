use std::collections::HashSet;

use chrono::Utc;

use minote_core::{ColorRgba, PaperColor, PaperSize, PaperTemplate, StrokeId, ToolKind};
use minote_engine::{ImageObject, NoteDocument, Page, Stroke, StrokePoint};

use super::archive::sanitize_rel_asset_path;
use super::{MiNoteWorkspace, enqueue_background_save, flush_background_saves};

#[test]
fn workspace_roundtrip_sqlite_journal_and_minote_archive() {
    let dir = std::env::temp_dir()
        .join(format!("minote_storage_test_{}", uuid::Uuid::new_v4().simple()));
    let ws = MiNoteWorkspace::open(dir.clone()).unwrap();
    let mut doc = NoteDocument::new_notebook(
        "Test Notebook".into(),
        PaperSize::A4Portrait,
        PaperTemplate::Grid,
        PaperColor::PureWhite,
        ColorRgba::CRIMSON,
        None,
    );
    doc.pages[0].strokes.push(Stroke::new(
        StrokeId::new(),
        ToolKind::FountainPen,
        ColorRgba::BLUE,
        2.5,
        vec![
            StrokePoint {
                x: 10.0,
                y: 20.0,
                pressure: 0.6,
                tilt_x: 0.0,
                tilt_y: 0.0,
                dt_ms: 0,
            },
            StrokePoint {
                x: 40.0,
                y: 50.0,
                pressure: 0.8,
                tilt_x: 0.1,
                tilt_y: 0.0,
                dt_ms: 8,
            },
        ],
    ));
    ws.save_document(&doc).unwrap();

    let loaded = ws.load_document(doc.id).unwrap();
    assert_eq!(loaded.title, "Test Notebook");
    assert_eq!(loaded.pages[0].strokes.len(), 1);

    let docs = ws
        .db
        .list_documents(minote_engine::LibraryFilter::AllDocuments, "Test")
        .unwrap();
    assert_eq!(docs.len(), 1);

    let archive = dir.join("export.minote");
    ws.export_minote_archive(&loaded, &archive).unwrap();
    let imported = ws.import_minote_archive(&archive, None).unwrap();
    assert_eq!(imported.pages[0].strokes.len(), 1);

    // Verify .minote archive preserves embedded SVG image assets and rejects path traversal.
    assert!(sanitize_rel_asset_path("../escape.svg").is_none());
    let img_rel = "assets/sticker.svg".to_string();
    let src_asset = ws.doc_dir(doc.id).join("assets").join("sticker.svg");
    std::fs::create_dir_all(src_asset.parent().unwrap()).unwrap();
    std::fs::write(&src_asset, b"<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();
    let mut doc_with_img = ws.load_document(doc.id).unwrap();
    doc_with_img.pages[0].images.push(ImageObject {
        id: minote_core::ObjectId::new(),
        rect_pt: [10.0, 20.0, 110.0, 120.0],
        asset_rel_path: img_rel.clone(),
        crop_uv: [0.0, 0.0, 1.0, 1.0],
        rotation_rad: 0.0,
    });
    ws.save_document(&doc_with_img).unwrap();
    let archive_img = dir.join("export_img.minote");
    ws.export_minote_archive(&doc_with_img, &archive_img).unwrap();
    let imported_img = ws.import_minote_archive(&archive_img, None).unwrap();
    assert_eq!(imported_img.pages[0].images.len(), 1);
    assert!(ws.doc_dir(imported_img.id).join(&img_rel).is_file());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn background_dirty_page_save_roundtrip_and_coalesce() {
    let dir = std::env::temp_dir()
        .join(format!("minote_bg_save_test_{}", uuid::Uuid::new_v4().simple()));
    let ws = MiNoteWorkspace::open(dir.clone()).unwrap();
    let mut doc = NoteDocument::new_notebook(
        "MultiPage".into(),
        PaperSize::A4Portrait,
        PaperTemplate::Blank,
        PaperColor::PureWhite,
        ColorRgba::BLACK,
        None,
    );
    doc.pages.push(Page::new_paper(
        PaperSize::A4Portrait,
        PaperTemplate::Blank,
        PaperColor::PureWhite,
    ));
    doc.pages.push(Page::new_paper(
        PaperSize::A4Portrait,
        PaperTemplate::Blank,
        PaperColor::PureWhite,
    ));
    ws.save_document(&doc).unwrap();

    let p2_id = doc.pages[1].id;
    doc.pages[1].strokes.push(Stroke::new(
        StrokeId::new(),
        ToolKind::BallpointPen,
        ColorRgba::CRIMSON,
        2.0,
        vec![
            StrokePoint {
                x: 5.0,
                y: 5.0,
                pressure: 0.5,
                tilt_x: 0.0,
                tilt_y: 0.0,
                dt_ms: 0,
            },
            StrokePoint {
                x: 25.0,
                y: 25.0,
                pressure: 0.7,
                tilt_x: 0.0,
                tilt_y: 0.0,
                dt_ms: 10,
            },
        ],
    ));
    doc.modified_at = Utc::now();

    let dirty = HashSet::from([p2_id]);
    let job = ws.prepare_background_save(&doc, &dirty).unwrap();
    assert_eq!(job.dirty_inks.len(), 1);
    assert_eq!(job.dirty_inks[0].0, p2_id);
    enqueue_background_save(job);
    ws.update_document_db_summary(&doc).unwrap();
    flush_background_saves();

    let reloaded = ws.load_document(doc.id).unwrap();
    assert_eq!(reloaded.pages.len(), 3);
    assert_eq!(reloaded.pages[0].strokes.len(), 0);
    assert_eq!(reloaded.pages[1].strokes.len(), 1);
    assert_eq!(reloaded.pages[2].strokes.len(), 0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lazy_document_load_preserves_unhydrated_ink_on_selective_save() {
    let dir = std::env::temp_dir()
        .join(format!("minote_lazy_test_{}", uuid::Uuid::new_v4().simple()));
    let ws = MiNoteWorkspace::open(dir.clone()).unwrap();
    let mut doc = NoteDocument::new_notebook(
        "LazyBook".into(),
        PaperSize::A4Portrait,
        PaperTemplate::Blank,
        PaperColor::PureWhite,
        ColorRgba::BLACK,
        None,
    );
    for _ in 0..3 {
        doc.pages.push(Page::new_paper(
            PaperSize::A4Portrait,
            PaperTemplate::Blank,
            PaperColor::PureWhite,
        ));
    }
    let sample_stroke = Stroke::new(
        StrokeId::new(),
        ToolKind::BallpointPen,
        ColorRgba::CRIMSON,
        2.0,
        vec![
            StrokePoint {
                x: 10.0,
                y: 10.0,
                pressure: 0.6,
                tilt_x: 0.0,
                tilt_y: 0.0,
                dt_ms: 0,
            },
            StrokePoint {
                x: 30.0,
                y: 30.0,
                pressure: 0.8,
                tilt_x: 0.0,
                tilt_y: 0.0,
                dt_ms: 8,
            },
        ],
    );
    doc.pages[3].strokes.push(sample_stroke);
    ws.save_document(&doc).unwrap();

    let (mut lazy_doc, unhydrated) = ws.load_document_lazy(doc.id, &[0, 1]).unwrap();
    assert!(unhydrated.contains(&doc.pages[3].id));
    assert_eq!(lazy_doc.pages[3].strokes.len(), 0);

    lazy_doc.title = "LazyBook Renamed".into();
    ws.save_document_selective(&lazy_doc, &unhydrated).unwrap();

    let full_reload = ws.load_document(doc.id).unwrap();
    assert_eq!(full_reload.title, "LazyBook Renamed");
    assert_eq!(full_reload.pages[3].strokes.len(), 1);

    let _ = std::fs::remove_dir_all(&dir);
}
