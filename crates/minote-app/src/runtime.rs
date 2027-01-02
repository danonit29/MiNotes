//! Headless application runtime methods invoked by `minote-ffi` or Rust tests without C-ABI.

use std::collections::HashSet;
use std::time::Instant;

use minote_core::{
    ColorRgba, PenEvent, PenInputProvider, PenSample, PlatformCapabilities, PointerKind,
    ScreenPoint, ThemeMode,
};
use minote_engine::{NoteDocument, Page, PageBackground, StrokeSpatialIndex, width_for_point};
use minote_graphics::{
    CanvasRenderInput, compute_tight_thumbnail_size, render_canvas_cached_into,
    render_tight_thumbnail_with_assets,
};
use minote_pdf::{PdfSource, RenderRequest};

use crate::MiNoteEngineHandle;
use crate::bridge::dto::{EngineCommand, HudSnapshotDto};
use crate::bridge::snapshot::{shape_style_to_str, tool_to_str, unpremultiply_rgba_in_place};
use crate::bridge::worker::{RenderAnchor, RenderJob};
use crate::dialog::FileDialogPort;

#[derive(Clone, Copy, Debug)]
pub struct PenInputPacket {
    pub kind_code: i32,
    pub pointer_kind: i32,
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub tilt_x: f32,
    pub tilt_y: f32,
    pub hover: bool,
    pub barrel: bool,
    pub eraser: bool,
    pub timestamp_us: u64,
}

/// Maps a caller-supplied pointer timestamp (e.g. Flutter `event.timeStamp`) onto the
/// shared monotonic microsecond clock while preserving exact inter-sample deltas during bursts.
pub fn resolve_pen_timestamp_us(
    anchor: &mut Option<(u64, u64)>,
    raw_ts_us: u64,
    now_us: u64,
) -> u64 {
    const MAX_CONTINUOUS_GAP_US: u64 = 5_000_000;
    const MAX_CLOCK_DRIFT_US: u64 = 250_000;

    if raw_ts_us == 0 {
        return match *anchor {
            Some((_, prev_mapped)) => now_us.max(prev_mapped),
            None => now_us,
        };
    }

    let mapped = match *anchor {
        Some((prev_raw, prev_mapped)) if raw_ts_us >= prev_raw => {
            let delta = raw_ts_us - prev_raw;
            if delta <= MAX_CONTINUOUS_GAP_US {
                let candidate = prev_mapped.saturating_add(delta);
                if candidate.abs_diff(now_us) <= MAX_CLOCK_DRIFT_US {
                    candidate.max(prev_mapped)
                } else {
                    now_us.max(prev_mapped)
                }
            } else {
                now_us.max(prev_mapped)
            }
        }
        Some((_, prev_mapped)) => now_us.max(prev_mapped),
        None => now_us,
    };

    *anchor = Some((raw_ts_us, mapped));
    mapped
}

fn needs_library_snapshot(cmd: &EngineCommand) -> bool {
    matches!(
        cmd,
        EngineCommand::GetState
            | EngineCommand::SetLibraryFilter { .. }
            | EngineCommand::SetLibrarySearch { .. }
            | EngineCommand::OpenDocument { .. }
            | EngineCommand::SwitchTab { .. }
            | EngineCommand::CloseTab { .. }
            | EngineCommand::GoHome
            | EngineCommand::CreateNew { .. }
            | EngineCommand::CreateFolder { .. }
            | EngineCommand::SetFolderColor { .. }
            | EngineCommand::ToggleFolderFavorite { .. }
            | EngineCommand::RenameFolder { .. }
            | EngineCommand::DeleteFolder { .. }
            | EngineCommand::ToggleFavorite { .. }
            | EngineCommand::RenameDocument { .. }
            | EngineCommand::MoveToTrash { .. }
            | EngineCommand::RestoreFromTrash { .. }
            | EngineCommand::DeleteForever { .. }
            | EngineCommand::MoveDocuments { .. }
            | EngineCommand::DuplicateDocuments { .. }
            | EngineCommand::MergePdf
            | EngineCommand::MergePdfPaths { .. }
            | EngineCommand::SplitPdf
            | EngineCommand::SplitPdfToPath { .. }
            | EngineCommand::ImportFilePath { .. }
            | EngineCommand::ExportPdf { .. }
            | EngineCommand::ExportPdfToPath { .. }
            | EngineCommand::ExportMinote { .. }
            | EngineCommand::ExportMinoteToPath { .. }
            | EngineCommand::SaveAll
    )
}

impl MiNoteEngineHandle {
    pub fn set_file_dialog(&mut self, dialog: Box<dyn FileDialogPort>) {
        self.file_dialog = dialog;
    }

    pub fn set_platform_capabilities(&mut self, caps: PlatformCapabilities) {
        self.platform_caps = caps;
    }

    pub fn attach_pen_provider(&mut self, provider: Box<dyn PenInputProvider>) {
        provider.set_backend_mode(self.settings.pen.backend);
        self.platform_caps = provider.capabilities();
        self.hw_pen = Some(provider);
    }

    #[must_use]
    pub fn has_pen_provider(&self) -> bool {
        self.hw_pen.is_some()
    }

    pub fn set_canvas_bounds(&self, x: f32, y: f32, w: f32, h: f32) {
        if let Some(hw) = &self.hw_pen {
            hw.set_canvas_bounds(x, y, w, h);
        }
    }

    pub fn emergency_dump_marker(&self, reason: &str) {
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let dir = self.workspace.doc_dir(doc_id);
        let tmp = dir.join("emergency_poison.tmp");
        let dst = dir.join("emergency_poison.json");
        let payload = format!(
            "{{\"status\":\"ENGINE_POISONED\",\"doc_id\":\"{}\",\"reason\":{}}}",
            doc_id.as_str_hyphenated(),
            serde_json::to_string(reason).unwrap_or_else(|_| "\"panic\"".to_string()),
        );
        if std::fs::create_dir_all(&dir).is_ok()
            && std::fs::write(&tmp, payload).is_ok()
            && let Err(e) = std::fs::rename(&tmp, &dst)
        {
            log::error!("emergency dump rename failed: {e}");
        }
    }

    pub fn dispatch_command_json(&mut self, raw_json: Option<&str>, poisoned: bool) -> String {
        let mut include_library = self.active_doc_id.is_none();
        if let Some(raw) = raw_json
            && let Ok(cmd) = serde_json::from_str::<EngineCommand>(raw)
        {
            if poisoned && matches!(cmd, EngineCommand::SaveAll | EngineCommand::SaveAllQuiet) {
                return r#"{"error":"ENGINE_POISONED"}"#.to_string();
            }
            if matches!(cmd, EngineCommand::SnapLiveStrokeToLine) {
                self.execute(cmd);
                let out = match self.stroke_builder.snapped_label {
                    Some(lbl) => format!("{{\"live_snap_label\":\"{lbl}\"}}"),
                    None => "{\"live_snap_label\":null}".to_string(),
                };
                return out;
            }
            include_library |= needs_library_snapshot(&cmd);
            self.execute(cmd);
        }
        self.snapshot_json_scoped(include_library)
    }

    pub fn apply_pen_packet(&mut self, packet: PenInputPacket) -> bool {
        let now_us = minote_core::monotonic_us();
        self.apply_pen_packet_with_now(packet, now_us)
    }

    pub fn apply_pen_batch(&mut self, packets: &[PenInputPacket]) -> bool {
        if packets.is_empty() {
            return false;
        }
        let now_us = minote_core::monotonic_us();
        let mut dirty_any = false;
        for &p in packets {
            if self.apply_pen_packet_with_now(p, now_us) {
                dirty_any = true;
            }
        }
        dirty_any
    }

    fn apply_pen_packet_with_now(&mut self, p: PenInputPacket, now_us: u64) -> bool {
        let mut dirty_any = false;
        if p.pointer_kind == 1
            && let Some(hw) = &self.hw_pen
        {
            let mut drained = Vec::new();
            hw.drain_events(&mut drained);
            if p.kind_code != 0 && p.kind_code != 3 {
                for ev in drained {
                    if let PenEvent::Move(sub) = ev
                        && self.handle_pen(1, sub)
                    {
                        dirty_any = true;
                    }
                }
            }
        }
        let effective_ts =
            resolve_pen_timestamp_us(&mut self.pen_ts_anchor, p.timestamp_us, now_us);
        let sample = PenSample {
            pos: ScreenPoint { x: p.x, y: p.y },
            pressure: p.pressure.clamp(0.0, 1.0),
            tilt_x: p.tilt_x.clamp(-1.0, 1.0),
            tilt_y: p.tilt_y.clamp(-1.0, 1.0),
            hover: p.hover,
            barrel_pressed: p.barrel,
            eraser_inverted: p.eraser,
            kind: match p.pointer_kind {
                1 => PointerKind::Pen,
                2 => PointerKind::Touch,
                _ => PointerKind::Mouse,
            },
            timestamp_us: effective_ts,
        };
        self.handle_pen(p.kind_code, sample) || dirty_any
    }

    /// Drains buffered hardware pen packets into `StrokeBuilder`.
    /// Bitmask return: `1` = live active, `2` = live updated, `4` = stroke committed, `8` = canvas dirty.
    pub fn poll_hw_pen(&mut self) -> i32 {
        let mut events = Vec::new();
        match &self.hw_pen {
            Some(hw) => hw.drain_events(&mut events),
            None => return 0,
        }
        if events.is_empty() {
            return i32::from(self.stroke_builder.active.is_some());
        }

        let mut live_updated = false;
        let mut stroke_committed = false;
        let mut canvas_dirty = false;

        for ev in events {
            match ev {
                PenEvent::Down(sample) => {
                    if self.handle_pen(0, sample) {
                        canvas_dirty = true;
                    }
                    if self.stroke_builder.active.is_some() {
                        live_updated = true;
                    }
                }
                PenEvent::Move(sample) => {
                    if self.handle_pen(1, sample) {
                        canvas_dirty = true;
                    }
                    if self.stroke_builder.active.is_some() {
                        live_updated = true;
                    }
                }
                PenEvent::Up(sample) => {
                    let had_live = self.stroke_builder.active.is_some();
                    if self.handle_pen(2, sample) {
                        canvas_dirty = true;
                    }
                    if had_live {
                        stroke_committed = true;
                        canvas_dirty = true;
                    }
                }
                PenEvent::Hover(_) | PenEvent::Leave => {}
            }
        }

        let mut mask = 0_i32;
        if self.stroke_builder.active.is_some() {
            mask |= 1;
        }
        if live_updated {
            mask |= 2;
        }
        if stroke_committed {
            mask |= 4;
        }
        if canvas_dirty {
            mask |= 8;
        }
        mask
    }

    pub fn scroll(&mut self, dx: f32, dy: f32, ctrl: i32, x: f32, y: f32) -> bool {
        let Some(doc_id) = self.active_doc_id else {
            return false;
        };
        let Some(s) = self.sessions.get_mut(&doc_id) else {
            return false;
        };
        if ctrl == 2 {
            let factor = dy.clamp(0.5, 2.0);
            let target = s.viewport.zoom * factor;
            s.viewport
                .zoom_at_screen_point(&s.doc.pages, target, ScreenPoint { x, y });
            self.last_zoom_at = Some(Instant::now());
            self.active_zoom_gen = self.pdf_pool.bump_zoom_generation();
            self.pending_high_res_tiles = true;
        } else if ctrl != 0 {
            let factor = if dy < 0.0 { 1.12 } else { 0.89 };
            let target = s.viewport.zoom * factor;
            s.viewport
                .zoom_at_screen_point(&s.doc.pages, target, ScreenPoint { x, y });
            self.last_zoom_at = Some(Instant::now());
            self.active_zoom_gen = self.pdf_pool.bump_zoom_generation();
            self.pending_high_res_tiles = true;
        } else {
            s.viewport.scroll_by(&s.doc.pages, dx, dy);
            self.request_visible_pdf_tiles();
        }
        self.dirty_canvas = true;
        true
    }

    pub fn resize_canvas(&mut self, w: f32, h: f32) -> bool {
        let nw = w.max(64.0);
        let nh = h.max(64.0);
        if (self.last_canvas_w - nw).abs() < 0.5 && (self.last_canvas_h - nh).abs() < 0.5 {
            return false;
        }
        self.last_canvas_w = nw;
        self.last_canvas_h = nh;
        if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
        {
            s.viewport
                .set_viewport_size(&s.doc.pages, self.last_canvas_w, self.last_canvas_h);
            self.request_visible_pdf_tiles();
            self.dirty_canvas = true;
            return true;
        }
        false
    }

    #[must_use]
    pub fn hud_json(&self) -> String {
        let (can_undo, can_redo, zoom_percent, current_page, page_count) =
            if let Some(s) = self.active_doc_id.and_then(|id| self.sessions.get(&id)) {
                (
                    s.history.can_undo(),
                    s.history.can_redo(),
                    (s.viewport.zoom * 100.0).round() as i32,
                    s.viewport.current_page,
                    s.doc.pages.len(),
                )
            } else {
                (false, false, 100, 0, 1)
            };
        let hud = HudSnapshotDto {
            can_undo,
            can_redo,
            ruler_visible: self.ruler.visible,
            zoom_percent,
            current_page,
            page_count,
            active_tool: tool_to_str(self.active_tool).to_string(),
            active_color_index: self.active_color_index,
            stroke_width_pt: self.stroke_width_pt,
            eraser_radius_pt: self.eraser_radius_pt,
            eraser_deletes_tape: self.eraser_deletes_tape,
            tape_height_pt: self.tape_height_pt,
            tape_color_rgba: [
                self.tape_color.r,
                self.tape_color.g,
                self.tape_color.b,
                self.tape_color.a,
            ],
            tape_toggle_seq: self.tape_toggle_seq,
            has_selection: self.lasso.has_selection(),
            selected_tape_count: self.lasso.selected_tapes.len(),
            selected_tape_all_revealed: self.selected_tapes_all_revealed(),
            selected_tape_color_rgba: self.selected_tape_color_rgba(),
            active_shape_style: shape_style_to_str(self.active_shape_style).to_string(),
            straight_highlighter: self.straight_highlighter,
            live_pen_pressure: self.last_pen_pressure,
            live_pen_tilt_x: self.last_pen_tilt_x,
            live_pen_tilt_y: self.last_pen_tilt_y,
            live_pen_hover: self.last_pen_hover,
            live_snap_label: self.stroke_builder.snapped_label.map(str::to_string),
            editing_text_rect: self.editing_text_screen_rect(),
        };
        serde_json::to_string(&hud).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn poll_pdf_events(&mut self) -> bool {
        self.poll_pdf()
    }

    pub fn render_frame_sync(&mut self) -> Option<(u32, u32, &[u8])> {
        self.dirty_canvas = false;
        let doc_id = self.active_doc_id?;
        self.hydrate_visible_pages(doc_id);
        let session = self.sessions.get(&doc_id)?;

        let canvas_bg = if matches!(self.settings.theme, ThemeMode::Light) {
            ColorRgba::rgb(242, 243, 246)
        } else {
            ColorRgba::rgb(20, 20, 22)
        };
        let doc_key = doc_id.as_str_hyphenated();
        let assets_dir = self.workspace.doc_dir(doc_id).join("assets");
        let mut tc = self.tile_cache.lock().ok()?;
        let mut input = CanvasRenderInput {
            doc: &session.doc,
            doc_key: &doc_key,
            viewport: &session.viewport,
            tile_cache: &mut tc,
            live_stroke: None,
            laser_trail: &self.laser_trail,
            lasso: &self.lasso,
            ruler: &self.ruler,
            search_hits: &session.search_hits,
            cursor: None,
            canvas_bg,
            dpi_scale: self.dpi_scale,
            pdf_epoch: self.pdf_epoch,
            page_pdf_epochs: Some(&self.page_pdf_epochs),
            live_shape: self.current_live_shape(),
            editing_text_id: self.editing_text.as_ref().map(|e| e.1),
            assets_dir: Some(assets_dir.as_path()),
        };
        let (frame_w, frame_h) = render_canvas_cached_into(
            &mut input,
            &mut self.page_cache,
            &mut self.frame_buffer,
            true,
        );
        Some((frame_w, frame_h, self.frame_buffer.as_slice()))
    }

    pub fn render_thumbnail_sync(&mut self, page_index: u32, w: u32, h: u32) -> Option<&[u8]> {
        let doc_id = self.active_doc_id?;
        self.hydrate_pages_by_indices(doc_id, &[page_index as usize]);
        let session = self.sessions.get(&doc_id)?;
        let page = session.doc.pages.get(page_index as usize)?;
        let doc_key = doc_id.as_str_hyphenated();
        let preset = session.doc.reading_colors.preset as u8;
        let mut tc = self.tile_cache.lock().ok()?;
        if let PageBackground::PdfPage {
            pdf_page_index,
            rotation_deg,
        } = page.background
        {
            let rot = rotation_deg % 360;
            let (disp_w_pt, disp_h_pt) =
                minote_core::displayed_dimensions_pt(page.width_pt, page.height_pt, rot);
            let (tw, th) = compute_tight_thumbnail_size(page.width_pt, page.height_pt, rot, w, h);
            let target_max_px = tw.max(th) as f32;
            let page_max_pt = disp_w_pt.max(disp_h_pt).max(1.0);
            let thumb_scale = ((target_max_px * 1.25) / page_max_pt).clamp(0.05, 0.5);
            let fw = (disp_w_pt.max(1.0) * thumb_scale).ceil().max(1.0) as u32;
            let fh = (disp_h_pt.max(1.0) * thumb_scale).ceil().max(1.0) as u32;
            let has_any_backdrop = tc
                .get_nearest_backdrop(&doc_key, pdf_page_index, fw, rot, preset, 0)
                .is_some();
            if !has_any_backdrop {
                if let Some(pdf_path) = &session.doc.pdf_asset_path {
                    self.pdf_pool.submit(
                        doc_key.clone(),
                        PdfSource::Path(pdf_path.clone()),
                        RenderRequest {
                            page: pdf_page_index,
                            scale: thumb_scale,
                            tile: None,
                            reading_colors: session.doc.reading_colors,
                            revision_tag: 0,
                            preview: true,
                            rotation_deg: rot,
                            target_full_px: Some((fw, fh)),
                        },
                    );
                }
                return None;
            }
        }
        let assets_dir = self.workspace.doc_dir(doc_id).join("assets");
        let (mut rgba, tw, th) = render_tight_thumbnail_with_assets(
            page,
            &doc_key,
            &mut tc,
            preset,
            w,
            h,
            Some(assets_dir.as_path()),
        );
        drop(tc);
        if rgba.is_empty() || tw == 0 || th == 0 {
            return None;
        }
        unpremultiply_rgba_in_place(&mut rgba);
        self.thumb_buffer = rgba;
        Some(self.thumb_buffer.as_slice())
    }

    pub fn live_stroke_points(&mut self) -> &[f32] {
        self.live_preview_buffer.clear();
        if let (Some(live), Some((active_page_idx, xf))) =
            (&self.stroke_builder.active, self.active_pen_xform)
            && live.page_index == active_page_idx
        {
            let total = live.raw_points.len() + usize::from(live.predicted_tip.is_some());
            self.live_preview_buffer.reserve(total * 3);
            for (i, pt) in live.raw_points.iter().enumerate() {
                let sp = xf.page_to_screen(pt.pos());
                let prev = if i > 0 {
                    Some(&live.raw_points[i - 1])
                } else {
                    None
                };
                let w_px = width_for_point(live.tool, live.base_width_pt, pt, prev) * xf.scale;
                self.live_preview_buffer.push(sp.x);
                self.live_preview_buffer.push(sp.y);
                self.live_preview_buffer.push(w_px.max(0.5));
            }
            if let Some(pred) = &live.predicted_tip {
                let sp = xf.page_to_screen(pred.pos());
                let prev = live.raw_points.last();
                let w_px = width_for_point(live.tool, live.base_width_pt, pred, prev) * xf.scale;
                self.live_preview_buffer.push(sp.x);
                self.live_preview_buffer.push(sp.y);
                self.live_preview_buffer.push(w_px.max(0.5));
            }
        }
        self.live_preview_buffer.as_slice()
    }

    pub fn request_render_async(&mut self) -> u64 {
        self.dirty_canvas = false;
        let Some(doc_id) = self.active_doc_id else {
            return 0;
        };
        self.hydrate_visible_pages(doc_id);
        let Some(session) = self.sessions.get(&doc_id) else {
            return 0;
        };

        let visible_list = session.viewport.visible_pages(&session.doc.pages);
        let anchor = visible_list
            .iter()
            .find(|p| p.page_index == session.viewport.current_page)
            .or_else(|| visible_list.first())
            .map(|p| RenderAnchor {
                page_index: p.page_index as u32,
                origin_x: p.xform.origin_x,
                origin_y: p.xform.origin_y,
                scale: p.xform.scale,
                overscan_x: 0.0,
                overscan_y: 0.0,
            });
        let visible_indices: HashSet<usize> =
            visible_list.into_iter().map(|p| p.page_index).collect();
        let mut light_doc = NoteDocument {
            id: session.doc.id,
            title: String::new(),
            kind: session.doc.kind,
            folder_id: session.doc.folder_id,
            cover_color: session.doc.cover_color,
            pages: Vec::with_capacity(session.doc.pages.len()),
            pdf_asset_path: None,
            reading_colors: session.doc.reading_colors,
            text_body: String::new(),
            created_at: session.doc.created_at,
            modified_at: session.doc.modified_at,
            revisions: session.doc.revisions.clone(),
        };
        for (idx, p) in session.doc.pages.iter().enumerate() {
            if visible_indices.contains(&idx) {
                light_doc.pages.push(p.clone());
            } else {
                light_doc.pages.push(Page {
                    id: p.id,
                    width_pt: p.width_pt,
                    height_pt: p.height_pt,
                    background: p.background.clone(),
                    strokes: Vec::new(),
                    shapes: Vec::new(),
                    texts: Vec::new(),
                    images: Vec::new(),
                    tapes: Vec::new(),
                    bookmarked: p.bookmarked,
                    spatial_index: StrokeSpatialIndex::default(),
                });
            }
        }

        let canvas_bg = if matches!(self.settings.theme, ThemeMode::Light) {
            ColorRgba::rgb(242, 243, 246)
        } else {
            ColorRgba::rgb(20, 20, 22)
        };
        let job = RenderJob {
            generation: 0,
            doc: light_doc,
            doc_key: doc_id.as_str_hyphenated(),
            viewport: session.viewport.clone(),
            laser_trail: self.laser_trail.clone(),
            lasso: self.lasso.clone(),
            ruler: self.ruler.clone(),
            search_hits: session.search_hits.clone(),
            canvas_bg,
            dpi_scale: self.dpi_scale,
            pdf_epoch: self.pdf_epoch,
            page_pdf_epochs: self.page_pdf_epochs.clone(),
            anchor,
            live_shape: self.current_live_shape(),
            editing_text_id: self.editing_text.as_ref().map(|e| e.1),
            assets_dir: Some(self.workspace.doc_dir(doc_id).join("assets")),
        };
        self.render_worker.submit(job)
    }

    pub fn poll_rendered_frame(&mut self) -> Option<(u32, u32, u64, &[u8])> {
        let (width, height, generation, anchor) = self
            .render_worker
            .take_ready_and_swap(&mut self.frame_buffer)?;
        self.last_rendered_anchor = anchor.map(|a| {
            (
                a.page_index,
                a.origin_x,
                a.origin_y,
                a.scale,
                a.overscan_x,
                a.overscan_y,
            )
        });
        Some((width, height, generation, self.frame_buffer.as_slice()))
    }

    #[must_use]
    pub fn rendered_frame_anchor(&self) -> Option<(u32, f32, f32, f32, f32, f32)> {
        self.last_rendered_anchor
    }

    pub fn page_screen_xform(&mut self, page_index: u32) -> Option<(f32, f32, f32)> {
        let doc_id = self.active_doc_id?;
        let s = self.sessions.get_mut(&doc_id)?;
        let placements = s.viewport.layout_pages(&s.doc.pages);
        let found = placements
            .iter()
            .find(|p| p.page_index == page_index as usize)?;
        Some((found.xform.origin_x, found.xform.origin_y, found.xform.scale))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_pen_timestamp_preserves_burst_deltas() {
        let mut anchor = None;
        let t0 = resolve_pen_timestamp_us(&mut anchor, 1_000, 100_000);
        let t1 = resolve_pen_timestamp_us(&mut anchor, 5_000, 100_000);
        let t2 = resolve_pen_timestamp_us(&mut anchor, 9_000, 100_000);
        let t3 = resolve_pen_timestamp_us(&mut anchor, 13_000, 100_000);
        assert_eq!([t0, t1, t2, t3], [100_000, 104_000, 108_000, 112_000]);
    }

    #[test]
    fn resolve_pen_timestamp_handles_zero_backwards_pause_and_drift() {
        let mut anchor = None;
        assert_eq!(resolve_pen_timestamp_us(&mut anchor, 0, 50_000), 50_000);
        assert_eq!(anchor, None);

        assert_eq!(resolve_pen_timestamp_us(&mut anchor, 10_000, 100_000), 100_000);
        assert_eq!(resolve_pen_timestamp_us(&mut anchor, 0, 95_000), 100_000);
        assert_eq!(resolve_pen_timestamp_us(&mut anchor, 8_000, 120_000), 120_000);
        assert_eq!(
            resolve_pen_timestamp_us(&mut anchor, 6_010_000, 6_120_000),
            6_120_000
        );
        assert_eq!(
            resolve_pen_timestamp_us(&mut anchor, 6_020_000, 6_500_000),
            6_500_000
        );
    }
}
