use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use minote_core::{
    ColorRgba, DocId, PagePoint, PageTransform, PenInputProvider, PlatformCapabilities,
    ScreenPoint, ToolKind,
};
use minote_engine::document::PageLoadState;
use minote_engine::{
    LaserTrailPoint, LassoState, LibraryFilter, NoteDocument, RulerState, ShapeKind,
    ShapeStrokeStyle, StrokeBuilder, ViewportEngine,
};
use minote_graphics::{LruTileCache, OverlayCursor, StaticPageCache};
use minote_pdf::{AutoPdfBackend, OutlineItem, PdfBackendKind, PdfHandle, PdfRenderPool, SearchHit};
use minote_storage::{AppSettings, HistoryManager, MiNoteWorkspace, ReadingPosition};

mod bridge;
mod commands;
pub mod dialog;
pub mod export;
mod input;
mod runtime;
mod seed;

pub use dialog::{FileDialogPort, NoopFileDialog};
pub use runtime::{PenInputPacket, resolve_pen_timestamp_us};

/// Primary headless MiNotes application controller (zero `unsafe`, zero OS dialogs).
pub type MiNoteApp = MiNoteEngineHandle;

use bridge::worker::FrameRenderWorker;
use input::shape_ops::ActiveLassoTransform;
use seed::seed_sample_data_if_empty;
pub(crate) const PALETTE: [ColorRgba; 6] = [
    ColorRgba::rgb(22, 22, 24),
    ColorRgba::rgb(211, 50, 64),
    ColorRgba::rgb(37, 99, 235),
    ColorRgba::rgb(22, 163, 74),
    ColorRgba::rgb(250, 204, 21),
    ColorRgba::rgb(147, 51, 234),
];

#[derive(Clone, Debug)]
pub(crate) struct PendingSaveMeta {
    pub page_count: usize,
    pub modified_at: chrono::DateTime<chrono::Utc>,
}

pub(crate) struct OpenDocSession {
    pub doc: NoteDocument,
    pub history: HistoryManager,
    pub viewport: ViewportEngine,
    pub pdf_handle: Option<PdfHandle>,
    pub outline: Vec<OutlineItem>,
    pub search_hits: Vec<SearchHit>,
    /// Pages whose `.ink` must NOT be overwritten on save (`Unloaded` or `Failed`).
    pub unhydrated_page_ids: HashSet<minote_core::PageId>,
    /// Explicit 3-state `.ink` hydration tracking per page (`Unloaded | Loaded | Failed`).
    pub page_load_states: HashMap<minote_core::PageId, PageLoadState>,
    pub saved_page_tags: HashMap<minote_core::PageId, u64>,
    pub saved_page_count: usize,
    pub saved_modified_at: chrono::DateTime<chrono::Utc>,
    pub saved_reading_pos: Option<(usize, u32, i32)>,
    pub pending_saves: HashMap<u64, PendingSaveMeta>,
}

pub(crate) fn initial_page_load_states(
    doc: &NoteDocument,
    unhydrated_page_ids: &HashSet<minote_core::PageId>,
) -> HashMap<minote_core::PageId, PageLoadState> {
    doc.pages
        .iter()
        .map(|p| {
            let state = if unhydrated_page_ids.contains(&p.id) {
                PageLoadState::Unloaded
            } else {
                PageLoadState::Loaded
            };
            (p.id, state)
        })
        .collect()
}

impl OpenDocSession {
    pub(crate) fn page_load_state(&self, page_id: minote_core::PageId) -> PageLoadState {
        if let Some(&state) = self.page_load_states.get(&page_id) {
            state
        } else if self.unhydrated_page_ids.contains(&page_id) {
            PageLoadState::Unloaded
        } else {
            PageLoadState::Loaded
        }
    }

    pub(crate) fn skip_ink_page_ids(&self) -> HashSet<minote_core::PageId> {
        let mut skip = self.unhydrated_page_ids.clone();
        for (&page_id, &state) in &self.page_load_states {
            if state != PageLoadState::Loaded {
                skip.insert(page_id);
            }
        }
        skip
    }

    pub(crate) fn record_page_load_result(&mut self, page_id: minote_core::PageId, loaded: bool) {
        if loaded {
            self.page_load_states.insert(page_id, PageLoadState::Loaded);
            self.unhydrated_page_ids.remove(&page_id);
        } else {
            // Keep page_id in unhydrated_page_ids so save_document_selective never overwrites .ink.
            self.page_load_states.insert(page_id, PageLoadState::Failed);
            self.unhydrated_page_ids.insert(page_id);
        }
    }
}

pub(crate) fn snapshot_page_tags(doc: &NoteDocument) -> HashMap<minote_core::PageId, u64> {
    doc.pages
        .iter()
        .enumerate()
        .map(|(idx, p)| (p.id, doc.revisions.tag_for(idx)))
        .collect()
}

pub(crate) fn session_has_unsaved_doc(s: &OpenDocSession) -> bool {
    if s.doc.modified_at != s.saved_modified_at || s.doc.pages.len() != s.saved_page_count {
        return true;
    }
    s.doc
        .pages
        .iter()
        .enumerate()
        .any(|(idx, p)| s.saved_page_tags.get(&p.id) != Some(&s.doc.revisions.tag_for(idx)))
}

pub(crate) fn reading_pos_key(viewport: &ViewportEngine) -> (usize, u32, i32) {
    (
        viewport.current_page,
        (viewport.zoom * 1000.0).round() as u32,
        viewport.scroll_y.round() as i32,
    )
}

pub struct MiNoteEngineHandle {
    pub(crate) workspace: MiNoteWorkspace,
    pub(crate) settings: AppSettings,
    pub(crate) filter: LibraryFilter,
    pub(crate) search_query: String,
    pub(crate) sessions: HashMap<DocId, OpenDocSession>,
    pub(crate) tab_order: Vec<DocId>,
    pub(crate) active_doc_id: Option<DocId>,
    pub(crate) active_tool: ToolKind,
    pub(crate) active_color_index: usize,
    pub(crate) stroke_width_pt: f32,
    pub(crate) stroke_builder: StrokeBuilder,
    pub(crate) lasso: LassoState,
    pub(crate) ruler: RulerState,
    pub(crate) laser_trail: Vec<LaserTrailPoint>,
    pub(crate) cursor: Option<OverlayCursor>,
    pub(crate) tile_cache: Arc<Mutex<LruTileCache>>,
    pub(crate) page_cache: StaticPageCache,
    pub(crate) render_worker: FrameRenderWorker,
    pub(crate) hw_pen: Option<Box<dyn PenInputProvider>>,
    pub(crate) file_dialog: Box<dyn FileDialogPort>,
    pub(crate) platform_caps: PlatformCapabilities,
    pub(crate) pdf_epoch: u64,
    pub(crate) page_pdf_epochs: HashMap<u32, u64>,
    pub(crate) last_rendered_anchor: Option<(u32, f32, f32, f32, f32, f32)>,
    pub(crate) pdf_backend: AutoPdfBackend,
    pub(crate) pdf_pool: PdfRenderPool,
    pub(crate) pdf_wakeup: Arc<AtomicBool>,
    pub(crate) last_zoom_at: Option<Instant>,
    pub(crate) pending_high_res_tiles: bool,
    pub(crate) active_zoom_gen: u64,
    pub(crate) dirty_canvas: bool,
    pub(crate) last_drag_screen: Option<ScreenPoint>,
    pub(crate) last_canvas_w: f32,
    pub(crate) last_canvas_h: f32,
    pub(crate) dpi_scale: f32,
    pub(crate) frame_buffer: Vec<u8>,
    pub(crate) thumb_buffer: Vec<u8>,
    pub(crate) live_preview_buffer: Vec<f32>,
    pub(crate) status_message: String,
    pub(crate) status_seq: u64,
    pub(crate) status_is_error: bool,
    pub(crate) last_pen_pressure: f32,
    pub(crate) last_pen_tilt_x: f32,
    pub(crate) last_pen_tilt_y: f32,
    pub(crate) last_pen_hover: bool,
    pub(crate) pen_ts_anchor: Option<(u64, u64)>,
    pub(crate) last_stylus_event_us: u64,
    pub(crate) active_pen_xform: Option<(usize, PageTransform)>,
    pub(crate) barrel_was_down: bool,
    pub(crate) active_shape_kind: ShapeKind,
    pub(crate) active_shape_style: ShapeStrokeStyle,
    pub(crate) shape_fill_enabled: bool,
    pub(crate) eraser_radius_pt: f32,
    pub(crate) eraser_deletes_tape: bool,
    pub(crate) tape_height_pt: f32,
    pub(crate) tape_color: minote_core::ColorRgba,
    pub(crate) tape_toggle_seq: u64,
    pub(crate) tape_drag: Option<(usize, PagePoint, PagePoint)>,
    pub(crate) straight_highlighter: bool,
    pub(crate) laser_seq: u64,
    pub(crate) shape_drag: Option<(usize, PagePoint, PagePoint)>,
    pub(crate) lasso_transform: Option<ActiveLassoTransform>,
    pub(crate) editing_text: Option<(usize, minote_core::ObjectId, [f32; 4])>,
    pub(crate) next_save_seq: u64,
}

impl MiNoteEngineHandle {
    pub fn new(root: PathBuf) -> minote_core::Result<Self> {
        let workspace = MiNoteWorkspace::open(root)?;
        seed_sample_data_if_empty(&workspace)?;
        let settings = workspace.load_settings();
        let smoothing = settings.pen.smoothing_strength;
        let pdf_kind = PdfBackendKind::from_setting_str(&settings.pdf_backend);
        let pdf_backend = AutoPdfBackend::with_kind(pdf_kind);
        let wakeup = Arc::new(AtomicBool::new(false));
        let wakeup_clone = wakeup.clone();
        let pdf_pool = PdfRenderPool::new_with_kind(2, pdf_kind, move || {
            wakeup_clone.store(true, Ordering::Release);
        });

        let tile_cache_bytes = if cfg!(target_os = "android") {
            64 * 1024 * 1024
        } else {
            128 * 1024 * 1024
        };
        let tile_cache = Arc::new(Mutex::new(LruTileCache::new(tile_cache_bytes)));
        let render_worker = FrameRenderWorker::new(tile_cache.clone());

        Ok(Self {
            workspace,
            settings,
            filter: LibraryFilter::AllDocuments,
            search_query: String::new(),
            sessions: HashMap::new(),
            tab_order: Vec::new(),
            active_doc_id: None,
            active_tool: ToolKind::BallpointPen,
            active_color_index: 1,
            stroke_width_pt: 3.0,
            stroke_builder: StrokeBuilder::new(smoothing),
            lasso: LassoState::default(),
            ruler: RulerState::default(),
            laser_trail: Vec::new(),
            cursor: None,
            tile_cache,
            page_cache: StaticPageCache::with_limits(2, 24 * 1024 * 1024),
            render_worker,
            hw_pen: None,
            file_dialog: Box::new(NoopFileDialog),
            platform_caps: PlatformCapabilities::default(),
            pdf_epoch: 0,
            page_pdf_epochs: HashMap::new(),
            last_rendered_anchor: None,
            pdf_backend,
            pdf_pool,
            pdf_wakeup: wakeup,
            last_zoom_at: None,
            pending_high_res_tiles: false,
            active_zoom_gen: 0,
            dirty_canvas: true,
            last_drag_screen: None,
            last_canvas_w: 1024.0,
            last_canvas_h: 720.0,
            dpi_scale: 1.0,
            frame_buffer: Vec::new(),
            thumb_buffer: Vec::new(),
            live_preview_buffer: Vec::new(),
            status_message: "Ready".to_string(),
            status_seq: 0,
            status_is_error: false,
            last_pen_pressure: 0.0,
            last_pen_tilt_x: 0.0,
            last_pen_tilt_y: 0.0,
            last_pen_hover: false,
            pen_ts_anchor: None,
            last_stylus_event_us: 0,
            active_pen_xform: None,
            barrel_was_down: false,
            active_shape_kind: ShapeKind::Rectangle,
            active_shape_style: ShapeStrokeStyle::Solid,
            shape_fill_enabled: false,
            eraser_radius_pt: 13.0,
            eraser_deletes_tape: false,
            tape_height_pt: 26.0,
            tape_color: minote_core::ColorRgba::new(244, 214, 128, 255),
            tape_toggle_seq: 0,
            tape_drag: None,
            straight_highlighter: true,
            laser_seq: 0,
            shape_drag: None,
            lasso_transform: None,
            editing_text: None,
            next_save_seq: 1,
        })
    }

    pub(crate) fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_message = msg.into();
        self.status_is_error = is_error;
        self.status_seq = self.status_seq.wrapping_add(1);
    }

    pub(crate) fn drain_and_apply_save_acks(&mut self) {
        let acks = minote_storage::workspace::drain_save_acks();
        let mut last_err: Option<String> = None;
        for ack in acks {
            let Some(s) = self.sessions.get_mut(&ack.doc_id) else {
                // Session already closed; safely ignore late acknowledgement.
                continue;
            };
            match ack.result {
                Ok(acked_revs) => {
                    let meta = s.pending_saves.remove(&ack.save_seq);
                    s.pending_saves.retain(|&seq, _| seq > ack.save_seq);
                    for (page_id, acked_rev) in acked_revs {
                        let current_rev = s
                            .doc
                            .pages
                            .iter()
                            .enumerate()
                            .find(|(_, p)| p.id == page_id)
                            .map(|(idx, _)| s.doc.revisions.tag_for(idx));
                        if current_rev == Some(acked_rev) {
                            s.saved_page_tags.insert(page_id, acked_rev);
                        }
                    }
                    if let Some(meta) = meta {
                        if s.doc.pages.len() == meta.page_count {
                            s.saved_page_count = meta.page_count;
                        }
                        if s.doc.modified_at == meta.modified_at {
                            s.saved_modified_at = meta.modified_at;
                        }
                    }
                    if let Err(e) = self.workspace.update_document_db_summary(&s.doc) {
                        log::warn!(
                            "failed to update db summary after save ack for doc {}: {e}",
                            ack.doc_id
                        );
                    }
                }
                Err(err) => {
                    s.pending_saves.remove(&ack.save_seq);
                    log::error!("background save failed for doc {}: {err}", ack.doc_id);
                    last_err = Some(format!("Save failed: {err}"));
                }
            }
        }
        if let Some(msg) = last_err {
            self.set_status(msg, true);
        }
    }

    pub(crate) fn save_all_open_quiet_async(&mut self) {
        self.drain_and_apply_save_acks();
        let mut last_err: Option<String> = None;
        for (id, s) in &mut self.sessions {
            if session_has_unsaved_doc(s) {
                let dirty_page_ids: HashSet<minote_core::PageId> = s
                    .doc
                    .pages
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, p)| {
                        (s.page_load_state(p.id) == PageLoadState::Loaded
                            && !s.unhydrated_page_ids.contains(&p.id)
                            && s.saved_page_tags.get(&p.id) != Some(&s.doc.revisions.tag_for(idx)))
                            .then_some(p.id)
                    })
                    .collect();
                let save_seq = self.next_save_seq;
                self.next_save_seq = self.next_save_seq.wrapping_add(1).max(1);
                let checkpoint_seq = minote_storage::history::OperationJournal::current_op_seq()
                    .max(s.history.last_op_seq());
                match self.workspace.prepare_background_save_with_meta(
                    &s.doc,
                    &dirty_page_ids,
                    save_seq,
                    checkpoint_seq,
                ) {
                    Ok(job) => {
                        s.pending_saves.insert(
                            save_seq,
                            PendingSaveMeta {
                                page_count: s.doc.pages.len(),
                                modified_at: s.doc.modified_at,
                            },
                        );
                        minote_storage::enqueue_background_save(job);
                    }
                    Err(e) => {
                        log::error!("failed to prepare background save for doc {id}: {e}");
                        last_err = Some(format!("Save preparation failed: {e}"));
                    }
                }
            }
            let pos_key = reading_pos_key(&s.viewport);
            if s.saved_reading_pos != Some(pos_key) {
                let _ = self.workspace.db.save_reading_position(
                    *id,
                    ReadingPosition {
                        page_index: s.viewport.current_page,
                        zoom: s.viewport.zoom,
                        scroll_y: s.viewport.scroll_y,
                    },
                );
                s.saved_reading_pos = Some(pos_key);
            }
        }
        if let Some(msg) = last_err {
            self.set_status(msg, true);
        }
    }

    pub fn save_all_open(&self) {
        minote_storage::flush_background_saves();
        for (id, s) in &self.sessions {
            if session_has_unsaved_doc(s) {
                let skip = s.skip_ink_page_ids();
                let _ = self.workspace.save_document_selective(&s.doc, &skip);
            }
            let pos_key = reading_pos_key(&s.viewport);
            if s.saved_reading_pos != Some(pos_key) {
                let _ = self.workspace.db.save_reading_position(
                    *id,
                    ReadingPosition {
                        page_index: s.viewport.current_page,
                        zoom: s.viewport.zoom,
                        scroll_y: s.viewport.scroll_y,
                    },
                );
            }
        }
        let _ = self.workspace.save_settings(&self.settings);
    }

    pub(crate) fn hydrate_pages_by_indices(&mut self, doc_id: DocId, indices: &[usize]) {
        let Some(s) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        if s.unhydrated_page_ids.is_empty() {
            return;
        }
        for &idx in indices {
            let Some(page_id) = s.doc.pages.get(idx).map(|p| p.id) else {
                continue;
            };
            if s.page_load_state(page_id) != PageLoadState::Unloaded {
                continue;
            }
            match self.workspace.load_page_ink(doc_id, page_id) {
                Ok(strokes) => {
                    s.record_page_load_result(page_id, true);
                    if !strokes.is_empty()
                        && let Some(page) = s.doc.pages.get_mut(idx)
                    {
                        page.strokes = strokes;
                        page.rebuild_spatial_index();
                    }
                }
                Err(e) => {
                    s.record_page_load_result(page_id, false);
                    log::warn!("failed to hydrate page {page_id:?} in doc {doc_id:?}: {e}");
                }
            }
        }
    }

    pub(crate) fn hydrate_visible_pages(&mut self, doc_id: DocId) {
        let indices: Vec<usize> = match self.sessions.get(&doc_id) {
            Some(s) if !s.unhydrated_page_ids.is_empty() => s
                .viewport
                .visible_pages(&s.doc.pages)
                .into_iter()
                .map(|p| p.page_index)
                .collect(),
            _ => return,
        };
        if !indices.is_empty() {
            self.hydrate_pages_by_indices(doc_id, &indices);
        }
    }

    pub(crate) fn hydrate_all_pages(&mut self, doc_id: DocId) {
        let len = match self.sessions.get(&doc_id) {
            Some(s) if !s.unhydrated_page_ids.is_empty() => s.doc.pages.len(),
            _ => return,
        };
        let all: Vec<usize> = (0..len).collect();
        self.hydrate_pages_by_indices(doc_id, &all);
    }

    pub(crate) fn update_cover_thumb(&mut self, doc_id: DocId) {
        let Some(s) = self.sessions.get(&doc_id) else {
            return;
        };
        let canvas_bg = if matches!(self.settings.theme, minote_core::ThemeMode::Light) {
            minote_core::ColorRgba::rgb(242, 243, 246)
        } else {
            minote_core::ColorRgba::rgb(20, 20, 22)
        };
        let viewport_ctx = matches!(
            s.doc.kind,
            minote_engine::DocumentKind::Whiteboard
                | minote_engine::DocumentKind::QuickNote
                | minote_engine::DocumentKind::Notebook
        )
        .then(|| (s.viewport.clone(), canvas_bg));
        bridge::cover_thumb::spawn_cover_thumbnail_update(
            &self.workspace,
            &s.doc,
            &self.tile_cache,
            &mut self.pdf_backend,
            s.pdf_handle,
            viewport_ctx,
            &self.pdf_wakeup,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::{PaperColor, PaperSize, PaperTemplate};
    use minote_engine::Page;

    fn make_session(doc: NoteDocument, unhydrated_page_ids: HashSet<minote_core::PageId>) -> OpenDocSession {
        let page_load_states = initial_page_load_states(&doc, &unhydrated_page_ids);
        let saved_page_tags = snapshot_page_tags(&doc);
        let saved_page_count = doc.pages.len();
        let saved_modified_at = doc.modified_at;
        OpenDocSession {
            doc,
            history: HistoryManager::default(),
            viewport: ViewportEngine::default(),
            pdf_handle: None,
            outline: Vec::new(),
            search_hits: Vec::new(),
            unhydrated_page_ids,
            page_load_states,
            saved_page_tags,
            saved_page_count,
            saved_modified_at,
            saved_reading_pos: None,
            pending_saves: HashMap::new(),
        }
    }

    #[test]
    fn toggle_bookmark_marks_session_unsaved_and_bumps_revision() {
        let doc = NoteDocument::new_whiteboard("Bookmarks".to_string(), None);
        let mut session = make_session(doc, HashSet::new());
        assert!(!session_has_unsaved_doc(&session));
        let tag_before = session.doc.revisions.tag_for(0);

        assert!(commands::toggle_page_bookmark(&mut session, 0));
        assert!(session.doc.pages[0].bookmarked);
        assert_ne!(session.doc.revisions.tag_for(0), tag_before);
        assert!(session_has_unsaved_doc(&session));

        assert!(!commands::toggle_page_bookmark(&mut session, 99));
    }

    #[test]
    fn page_load_state_failed_stays_protected_from_overwrite() {
        let mut doc = NoteDocument::new_whiteboard("Lazy".to_string(), None);
        let p0 = doc.pages[0].id;
        doc.pages.push(Page::new_paper(
            PaperSize::A4Portrait,
            PaperTemplate::Blank,
            PaperColor::PureWhite,
        ));
        let p1 = doc.pages[1].id;
        doc.pages.push(Page::new_paper(
            PaperSize::A4Portrait,
            PaperTemplate::Blank,
            PaperColor::PureWhite,
        ));
        let p2 = doc.pages[2].id;

        let unhydrated = HashSet::from([p1, p2]);
        let mut session = make_session(doc, unhydrated);

        assert_eq!(session.page_load_state(p0), PageLoadState::Loaded);
        assert_eq!(session.page_load_state(p1), PageLoadState::Unloaded);
        assert_eq!(session.page_load_state(p2), PageLoadState::Unloaded);

        // Simulate load_page_ink returning Err for p1 and Ok for p2.
        session.record_page_load_result(p1, false);
        session.record_page_load_result(p2, true);

        assert_eq!(session.page_load_state(p1), PageLoadState::Failed);
        assert_eq!(session.page_load_state(p2), PageLoadState::Loaded);

        let skip = session.skip_ink_page_ids();
        assert!(!skip.contains(&p0));
        assert!(skip.contains(&p1), "Failed page must be skipped on save");
        assert!(!skip.contains(&p2));
        assert!(session.unhydrated_page_ids.contains(&p1));
        assert!(!session.unhydrated_page_ids.contains(&p2));
    }

    #[test]
    fn set_pdf_backend_wires_snapshot_epoch_and_tile_cache() {
        let dir = std::env::temp_dir().join(format!(
            "minote_app_pdf_backend_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut app = MiNoteEngineHandle::new(dir.clone()).expect("init app");
        let snap0: serde_json::Value =
            serde_json::from_str(&app.snapshot_json_scoped(false)).expect("parse snapshot0");
        assert_eq!(snap0["pdf_backend"], "auto");
        assert_eq!(snap0["pdf_backend_active"], "hayro");
        assert_eq!(
            snap0["available_pdf_backends"],
            serde_json::json!(["auto", "hayro"])
        );

        let epoch_before = app.pdf_epoch;
        app.execute(crate::bridge::dto::EngineCommand::SetPdfBackend {
            backend: "pdfium".to_string(),
        });
        assert!(app.pdf_epoch > epoch_before);
        assert_eq!(app.settings.pdf_backend, "pdfium");
        let snap1: serde_json::Value =
            serde_json::from_str(&app.snapshot_json_scoped(false)).expect("parse snapshot1");
        assert_eq!(snap1["pdf_backend"], "pdfium");
        assert_eq!(snap1["pdf_backend_active"], "hayro");
        assert!(app.dirty_canvas);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
