//! Document opening, tab closing, item creation, and PDF import handlers.

use minote_core::{ColorRgba, DocId, FolderId, PaperColor, PaperSize, PaperTemplate};
use minote_engine::{
    DocumentKind, LibraryFilter, NoteDocument, Page, PageLayoutMode, ViewportEngine, ZoomFit,
};
use minote_pdf::{PdfBackend, PdfSource, ReadingColors};
use minote_storage::{HistoryManager, ReadingPosition};

use crate::{
    MiNoteEngineHandle, OpenDocSession, PALETTE, initial_page_load_states, reading_pos_key,
    session_has_unsaved_doc, snapshot_page_tags,
};

impl MiNoteEngineHandle {
    pub(crate) fn open_doc_by_str(&mut self, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        if !self.sessions.contains_key(&doc_id) {
            let saved_pos = self.workspace.db.load_reading_position(doc_id).ok().flatten();
            let focus_page = saved_pos.as_ref().map_or(0, |p| p.page_index);
            let initial_pages: Vec<usize> =
                (focus_page.saturating_sub(2)..=focus_page.saturating_add(2)).collect();
            let (doc, unhydrated_page_ids) =
                match self.workspace.load_document_lazy(doc_id, &initial_pages) {
                    Ok(loaded) => loaded,
                    Err(e) => {
                        log::error!("failed to load document {doc_id}: {e}");
                        self.set_status(format!("Failed to load document: {e}"), true);
                        return;
                    }
                };
            let mut viewport = ViewportEngine::default();
            if doc.kind == DocumentKind::Whiteboard {
                viewport.layout = PageLayoutMode::Infinite;
                viewport.fit = ZoomFit::ActualSize;
                viewport.set_viewport_size(&doc.pages, self.last_canvas_w, self.last_canvas_h);
                if let Some(pos) = saved_pos {
                    viewport.zoom = pos.zoom.clamp(0.05, 10.0);
                    viewport.scroll_x = -viewport.viewport_w * 0.5;
                    viewport.scroll_y = pos.scroll_y;
                } else {
                    viewport.reset_origin();
                }
            } else {
                if doc.pages.first().is_some_and(|p| p.width_pt > p.height_pt) {
                    viewport.fit = ZoomFit::FitPage;
                }
                viewport.set_viewport_size(&doc.pages, self.last_canvas_w, self.last_canvas_h);
                if let Some(pos) = saved_pos {
                    viewport.go_to_page(&doc.pages, pos.page_index, false);
                    viewport.zoom = pos.zoom.clamp(0.2, 6.0);
                    viewport.scroll_y = pos.scroll_y.max(0.0);
                }
            }

            let mut pdf_handle = None;
            let mut outline = Vec::new();
            if let Some(pdf_path) = &doc.pdf_asset_path
                && let Ok(h) = self.pdf_backend.open(PdfSource::Path(pdf_path.clone()))
            {
                outline = self.pdf_backend.outline(h).unwrap_or_default();
                pdf_handle = Some(h);
            }

            let page_load_states = initial_page_load_states(&doc, &unhydrated_page_ids);
            let saved_page_tags = snapshot_page_tags(&doc);
            let saved_page_count = doc.pages.len();
            let saved_modified_at = doc.modified_at;
            let saved_reading_pos = Some(reading_pos_key(&viewport));
            self.sessions.insert(
                doc_id,
                OpenDocSession {
                    doc,
                    history: HistoryManager::default(),
                    viewport,
                    pdf_handle,
                    outline,
                    search_hits: Vec::new(),
                    unhydrated_page_ids,
                    page_load_states,
                    saved_page_tags,
                    saved_page_count,
                    saved_modified_at,
                    saved_reading_pos,
                    pending_saves: std::collections::HashMap::new(),
                },
            );
            self.tab_order.push(doc_id);
        }
        self.reset_transient_selection();
        self.active_doc_id = Some(doc_id);
        self.dirty_canvas = true;
        self.request_visible_pdf_tiles();
    }

    pub(super) fn close_tab_by_str(&mut self, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        self.update_cover_thumb(doc_id);
        let flushed = minote_storage::workspace::flush_background_saves_timeout(
            std::time::Duration::from_secs(2),
        );
        if flushed {
            self.drain_and_apply_save_acks();
        }
        if let Some(session) = self.sessions.remove(&doc_id) {
            if !flushed {
                log::error!(
                    "flush_background_saves_timeout(2s) expired while closing doc {doc_id}; skipping synchronous save to avoid hang"
                );
                self.set_status(
                    "Save worker timed out; pending edits kept in recovery journal",
                    true,
                );
            } else if session_has_unsaved_doc(&session) {
                let skip = session.skip_ink_page_ids();
                if let Err(e) = self.workspace.save_document_selective(&session.doc, &skip) {
                    log::error!("failed to save doc {doc_id} on close: {e}");
                    self.set_status(format!("Failed to save document on close: {e}"), true);
                }
            }
            let pos_key = reading_pos_key(&session.viewport);
            if session.saved_reading_pos != Some(pos_key)
                && let Err(e) = self.workspace.db.save_reading_position(
                    doc_id,
                    ReadingPosition {
                        page_index: session.viewport.current_page,
                        zoom: session.viewport.zoom,
                        scroll_y: session.viewport.scroll_y,
                    },
                )
            {
                log::error!("failed to save reading position for {doc_id}: {e}");
                self.set_status(format!("Failed to save reading position: {e}"), true);
            }
            if let Some(h) = session.pdf_handle {
                self.pdf_backend.close(h);
            }
        }
        self.tab_order.retain(|x| *x != doc_id);
        let doc_key = doc_id.as_str_hyphenated();
        self.pdf_pool.close_doc(&doc_key);
        if let Ok(mut tc) = self.tile_cache.lock() {
            tc.invalidate_doc(&doc_key);
        }
        if self.active_doc_id == Some(doc_id) {
            self.active_doc_id = self.tab_order.last().copied();
        }
        if self.active_doc_id.is_none() {
            self.frame_buffer = Vec::new();
            self.page_cache.clear_all_including_frame();
            self.render_worker.clear_caches();
        }
        self.reset_transient_selection();
        self.dirty_canvas = true;
    }

    pub(super) fn create_new_item(&mut self, kind: &str) {
        let folder_id = match self.filter {
            LibraryFilter::Folder(fid) => Some(fid),
            _ => None,
        };
        match kind {
            "import" => {
                #[cfg(not(target_os = "android"))]
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("PDF & MiNotes", &["pdf", "minote"])
                    .pick_file()
                {
                    self.import_file_from_path(&path);
                }
                #[cfg(target_os = "android")]
                self.set_status("Use Android file picker to import files", true);
            }
            "notebook" => {
                let doc = NoteDocument::new_notebook(
                    "Untitled Notebook".into(),
                    PaperSize::A4Landscape,
                    PaperTemplate::Ruled,
                    PaperColor::PureWhite,
                    PALETTE[1],
                    folder_id,
                );
                let id = doc.id.as_str_hyphenated();
                match self.workspace.save_document(&doc) {
                    Ok(()) => self.open_doc_by_str(&id),
                    Err(e) => {
                        log::error!("failed to create notebook: {e}");
                        self.set_status(format!("Failed to create notebook: {e}"), true);
                    }
                }
            }
            "quick_note" => {
                let doc = NoteDocument::new_notebook(
                    format!("Quick Note {}", chrono::Local::now().format("%H:%M")),
                    PaperSize::A4Landscape,
                    PaperTemplate::Ruled,
                    PaperColor::WarmCream,
                    PALETTE[4],
                    folder_id,
                );
                let id = doc.id.as_str_hyphenated();
                match self.workspace.save_document(&doc) {
                    Ok(()) => self.open_doc_by_str(&id),
                    Err(e) => {
                        log::error!("failed to create quick note: {e}");
                        self.set_status(format!("Failed to create quick note: {e}"), true);
                    }
                }
            }
            "whiteboard" => {
                let doc = NoteDocument::new_whiteboard("Infinite Whiteboard".into(), folder_id);
                let id = doc.id.as_str_hyphenated();
                match self.workspace.save_document(&doc) {
                    Ok(()) => self.open_doc_by_str(&id),
                    Err(e) => {
                        log::error!("failed to create whiteboard: {e}");
                        self.set_status(format!("Failed to create whiteboard: {e}"), true);
                    }
                }
            }
            "text" => {
                let doc = NoteDocument::new_text_document("New Text Note".into(), folder_id);
                let id = doc.id.as_str_hyphenated();
                match self.workspace.save_document(&doc) {
                    Ok(()) => self.open_doc_by_str(&id),
                    Err(e) => {
                        log::error!("failed to create text note: {e}");
                        self.set_status(format!("Failed to create text note: {e}"), true);
                    }
                }
            }
            "image" => {
                let doc = NoteDocument::new_notebook(
                    "Image Annotation".into(),
                    PaperSize::A4Landscape,
                    PaperTemplate::Blank,
                    PaperColor::PureWhite,
                    PALETTE[2],
                    folder_id,
                );
                let id = doc.id.as_str_hyphenated();
                match self.workspace.save_document(&doc) {
                    Ok(()) => self.open_doc_by_str(&id),
                    Err(e) => {
                        log::error!("failed to create image annotation: {e}");
                        self.set_status(format!("Failed to create image annotation: {e}"), true);
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn import_file_from_path(&mut self, path: &std::path::Path) {
        let folder_id = match self.filter {
            LibraryFilter::Folder(fid) => Some(fid),
            _ => None,
        };
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "minote" {
            match self.workspace.import_minote_archive(path, folder_id) {
                Ok(doc) => {
                    let id = doc.id.as_str_hyphenated();
                    self.open_doc_by_str(&id);
                }
                Err(e) => self.set_status(format!("Import failed: {e}"), true),
            }
        } else if ext == "pdf" {
            self.import_pdf_path(path, folder_id);
        } else {
            self.set_status(format!("Unsupported file type: {ext}"), true);
        }
    }

    pub(super) fn import_pdf_path(&mut self, src: &std::path::Path, folder_id: Option<FolderId>) {
        let doc_id = DocId::new();
        let dst = self.workspace.doc_dir(doc_id).join("assets").join("original.pdf");
        if let Some(p) = dst.parent()
            && let Err(e) = std::fs::create_dir_all(p)
        {
            log::error!("failed to create PDF asset directory {}: {e}", p.display());
            self.set_status(format!("Failed to prepare PDF folder: {e}"), true);
            return;
        }
        if let Err(e) = std::fs::copy(src, &dst) {
            log::error!("failed to copy PDF from {} to {}: {e}", src.display(), dst.display());
            self.set_status(format!("Failed to import PDF: {e}"), true);
            return;
        }
        let handle = match self.pdf_backend.open(PdfSource::Path(dst.clone())) {
            Ok(h) => h,
            Err(e) => {
                log::error!("failed to open imported PDF {}: {e}", dst.display());
                self.set_status(format!("Failed to open PDF: {e}"), true);
                return;
            }
        };
        let count = self.pdf_backend.page_count(handle).unwrap_or(1);
        let mut pages = Vec::with_capacity(count as usize);
        for i in 0..count {
            let info = self.pdf_backend.page_info(handle, i).ok();
            let w = info.as_ref().map_or(595.0, |x| x.width_pt);
            let h = info.as_ref().map_or(842.0, |x| x.height_pt);
            pages.push(Page::new_pdf(i, w, h));
        }
        self.pdf_backend.close(handle);

        let title = src
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported.pdf")
            .to_string();
        let now = chrono::Utc::now();
        let doc = NoteDocument {
            id: doc_id,
            title,
            kind: DocumentKind::PdfDocument,
            folder_id,
            cover_color: ColorRgba::rgb(38, 92, 156),
            pages,
            pdf_asset_path: Some(dst),
            reading_colors: ReadingColors::default(),
            text_body: String::new(),
            created_at: now,
            modified_at: now,
            revisions: Default::default(),
        };
        match self.workspace.save_document(&doc) {
            Ok(()) => self.open_doc_by_str(&doc_id.as_str_hyphenated()),
            Err(e) => {
                log::error!("failed to save imported PDF {doc_id}: {e}");
                self.set_status(format!("Failed to save imported PDF: {e}"), true);
            }
        }
    }

    pub(super) fn move_docs_to_folder(&mut self, ids: &[String], folder_id: Option<&str>) {
        let target_folder = folder_id
            .and_then(|s| uuid::Uuid::parse_str(s).ok())
            .map(FolderId::from_uuid);
        for id_str in ids {
            let Ok(u) = uuid::Uuid::parse_str(id_str) else {
                continue;
            };
            let doc_id = DocId::from_uuid(u);
            if let Err(e) = self.workspace.db.set_folder(doc_id, target_folder) {
                log::error!("failed to move document {doc_id}: {e}");
                self.set_status(format!("Failed to move document: {e}"), true);
                continue;
            }
            if let Some(s) = self.sessions.get_mut(&doc_id) {
                s.doc.folder_id = target_folder;
                if let Err(e) = self
                    .workspace
                    .save_document_selective(&s.doc, &s.unhydrated_page_ids)
                {
                    log::error!("failed to save moved document {doc_id}: {e}");
                    self.set_status(format!("Failed to save moved document: {e}"), true);
                }
            }
        }
    }

    pub(super) fn duplicate_docs(&mut self, ids: &[String]) {
        for id_str in ids {
            let Ok(u) = uuid::Uuid::parse_str(id_str) else {
                continue;
            };
            let src_id = DocId::from_uuid(u);
            self.hydrate_all_pages(src_id);
            let mut doc = if let Some(s) = self.sessions.get(&src_id) {
                s.doc.clone()
            } else {
                match self.workspace.load_document(src_id) {
                    Ok(loaded) => loaded,
                    Err(e) => {
                        log::error!("failed to load document {src_id} for duplicate: {e}");
                        self.set_status(format!("Failed to duplicate document: {e}"), true);
                        continue;
                    }
                }
            };

            let new_id = DocId::new();
            let now = chrono::Utc::now();
            doc.id = new_id;
            doc.title = format!("{} (Copy)", doc.title);
            doc.created_at = now;
            doc.modified_at = now;
            let src_assets = self.workspace.doc_dir(src_id).join("assets");
            let dst_assets = self.workspace.doc_dir(new_id).join("assets");
            if src_assets.is_dir() {
                if let Err(e) = std::fs::create_dir_all(&dst_assets) {
                    log::error!("failed to create assets dir for duplicate {new_id}: {e}");
                    self.set_status(format!("Failed to copy document assets: {e}"), true);
                } else if let Ok(entries) = std::fs::read_dir(&src_assets) {
                    for entry in entries.flatten() {
                        let src_file = entry.path();
                        if src_file.is_file() {
                            let dst_file = dst_assets.join(entry.file_name());
                            if let Err(e) = std::fs::copy(&src_file, &dst_file) {
                                log::error!(
                                    "failed to copy asset {} to {}: {e}",
                                    src_file.display(),
                                    dst_file.display()
                                );
                                self.set_status(format!("Failed to copy asset: {e}"), true);
                            }
                        }
                    }
                }
            }
            if doc.pdf_asset_path.is_some() {
                let candidate = dst_assets.join("original.pdf");
                if candidate.is_file() {
                    doc.pdf_asset_path = Some(candidate);
                } else if let Some(src_pdf) = &doc.pdf_asset_path {
                    if let Err(e) = std::fs::create_dir_all(&dst_assets) {
                        log::error!("failed to create PDF assets dir for {new_id}: {e}");
                        self.set_status(format!("Failed to copy PDF asset: {e}"), true);
                    } else if let Err(e) = std::fs::copy(src_pdf, &candidate) {
                        log::error!("failed to copy PDF asset to {}: {e}", candidate.display());
                        self.set_status(format!("Failed to copy PDF asset: {e}"), true);
                    } else {
                        doc.pdf_asset_path = Some(candidate);
                    }
                }
            }
            match self.workspace.save_document(&doc) {
                Ok(()) => {
                    crate::bridge::cover_thumb::write_cover_thumbnail(
                        &self.workspace,
                        &doc,
                        &self.tile_cache,
                        &mut self.pdf_backend,
                        None,
                        None,
                    );
                }
                Err(e) => {
                    log::error!("failed to save duplicated document {new_id}: {e}");
                    self.set_status(format!("Failed to duplicate document: {e}"), true);
                }
            }
        }
    }
}
