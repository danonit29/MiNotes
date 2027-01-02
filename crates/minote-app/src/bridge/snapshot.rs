//! JSON snapshot serialization and premultiplied pixel conversion helpers.

use minote_core::{PenBackendMode, ThemeMode, ToolKind, pen::PenButtonAction};
use minote_engine::{DocumentKind, LibraryFilter, PageBackground, PageLayoutMode, ShapeStrokeStyle};
use minote_pdf::{AutoPdfBackend, OutlineItem, PdfBackendKind, ReadingPreset};

use crate::MiNoteEngineHandle;
use crate::bridge::dto::{
    DocCardDto, EditingTextDto, FolderDto, OutlineDto, PageMetaDto, SearchHitDto, StateSnapshotDto,
    TabDto, TextRunDto, TreeDocDto,
};
use crate::input::shape_ops::shape_kind_to_str;

impl MiNoteEngineHandle {
    #[allow(dead_code)]
    pub(crate) fn snapshot_json(&self) -> String {
        self.snapshot_json_scoped(true)
    }

    pub(crate) fn snapshot_json_scoped(&self, include_library: bool) -> String {
        let now = chrono::Utc::now();
        let (folders, documents, tree_docs) = if include_library {
            let mut folders: Vec<FolderDto> = self
                .workspace
                .db
                .list_folders()
                .unwrap_or_default()
                .into_iter()
                .map(|f| FolderDto {
                    id: f.id.as_str_hyphenated(),
                    name: f.name,
                    count: f.item_count,
                    color_r: f.color.r,
                    color_g: f.color.g,
                    color_b: f.color.b,
                    is_favorite: f.is_favorite,
                })
                .collect();
            folders.sort_by_key(|f| match f.name.as_str() {
                "Mathematics" => (0, f.name.clone()),
                "Physics" => (1, f.name.clone()),
                "Personal" => (2, f.name.clone()),
                _ => (3, f.name.clone()),
            });

            let documents: Vec<DocCardDto> = self
                .workspace
                .db
                .list_documents(self.filter, &self.search_query)
                .unwrap_or_default()
                .into_iter()
                .map(|d| {
                    let is_pdf = d.kind == DocumentKind::PdfDocument;
                    let kind = match d.kind {
                        DocumentKind::Notebook => "notebook",
                        DocumentKind::PdfDocument => "pdf",
                        DocumentKind::Whiteboard => "whiteboard",
                        DocumentKind::TextDocument => "text",
                        DocumentKind::QuickNote => "quick_note",
                        DocumentKind::ImageAnnotation => "image",
                    };
                    let rel = format_relative_age(now, d.updated_at);
                    let unit = if d.page_count == 1 { "page" } else { "pages" };
                    let thumb_file = self.workspace.cover_thumb_path(d.id);
                    let (thumb_path, thumb_rev) = if let Ok(meta) = std::fs::metadata(&thumb_file) {
                        let rev = meta
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map_or(1, |dur| dur.as_millis() as u64);
                        (Some(thumb_file.to_string_lossy().into_owned()), rev)
                    } else {
                        (None, 0)
                    };
                    DocCardDto {
                        id: d.id.as_str_hyphenated(),
                        title: d.title,
                        subtitle: format!("{} {} • {}", d.page_count, unit, rel),
                        kind: kind.to_string(),
                        is_pdf,
                        is_favorite: d.is_favorite,
                        is_trashed: d.is_trashed,
                        spine_r: d.cover_color.r,
                        spine_g: d.cover_color.g,
                        spine_b: d.cover_color.b,
                        folder_id: d.folder_id.map(|f| f.as_str_hyphenated()),
                        page_count: d.page_count,
                        thumb_path,
                        thumb_rev,
                    }
                })
                .collect();

            let tree_docs: Vec<TreeDocDto> = self
                .workspace
                .db
                .list_documents(LibraryFilter::AllDocuments, "")
                .unwrap_or_default()
                .into_iter()
                .map(|d| TreeDocDto {
                    id: d.id.as_str_hyphenated(),
                    title: d.title,
                    folder_id: d.folder_id.map(|f| f.as_str_hyphenated()),
                    is_pdf: d.kind == DocumentKind::PdfDocument,
                })
                .collect();

            (Some(folders), Some(documents), Some(tree_docs))
        } else {
            (None, None, None)
        };

        let open_tabs = self
            .tab_order
            .iter()
            .filter_map(|id| {
                let s = self.sessions.get(id)?;
                Some(TabDto {
                    id: id.as_str_hyphenated(),
                    title: s.doc.title.clone(),
                    is_pdf: s.doc.kind == DocumentKind::PdfDocument,
                    active: Some(*id) == self.active_doc_id,
                    last_edit: format_relative_age(now, s.doc.modified_at),
                })
            })
            .collect();

        let (
            active_doc_title,
            active_is_pdf,
            active_is_text_doc,
            text_doc_body,
            can_undo,
            can_redo,
            zoom_percent,
            current_page,
            page_count,
            layout_mode,
            show_gaps,
            reading_mode,
            pages_meta,
            outline,
            search_hits,
        ) = if let Some(s) = self.active_doc_id.and_then(|id| self.sessions.get(&id)) {
            let layout = match s.viewport.layout {
                PageLayoutMode::ContinuousVertical => "continuous",
                PageLayoutMode::SinglePage => "single",
                PageLayoutMode::TwoPageSpread => "two",
                PageLayoutMode::Infinite => "infinite",
            };
            let reading = match s.doc.reading_colors.preset {
                ReadingPreset::Original => "original",
                ReadingPreset::Sepia => "sepia",
                ReadingPreset::NightDark | ReadingPreset::HighContrastYellow => "night",
            };
            let pages_meta = s
                .doc
                .pages
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let rotation_deg = match p.background {
                        PageBackground::PdfPage { rotation_deg, .. } => {
                            match rotation_deg % 360 {
                                90 => 90,
                                180 => 180,
                                270 => 270,
                                _ => 0,
                            }
                        }
                        _ => 0,
                    };
                    PageMetaDto {
                        index: i,
                        label: format!("{}", i + 1),
                        is_pdf: matches!(p.background, PageBackground::PdfPage { .. }),
                        bookmarked: p.bookmarked,
                        width_pt: p.width_pt,
                        height_pt: p.height_pt,
                        rotation_deg,
                    }
                })
                .collect();
            let outline = flatten_outline(&s.outline, 0);
            let search_hits = s
                .search_hits
                .iter()
                .map(|h| SearchHitDto {
                    page_index: h.page,
                    snippet: h.snippet.clone(),
                })
                .collect();
            (
                s.doc.title.clone(),
                s.doc.kind == DocumentKind::PdfDocument,
                s.doc.kind == DocumentKind::TextDocument,
                s.doc.text_body.clone(),
                s.history.can_undo(),
                s.history.can_redo(),
                (s.viewport.zoom * 100.0).round() as i32,
                s.viewport.current_page,
                s.doc.pages.len(),
                layout.to_string(),
                s.viewport.show_gaps,
                reading.to_string(),
                pages_meta,
                outline,
                search_hits,
            )
        } else {
            (
                String::new(),
                false,
                false,
                String::new(),
                false,
                false,
                100,
                0,
                1,
                "continuous".to_string(),
                true,
                "original".to_string(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
            )
        };

        let caps = self.platform_caps;
        let (filter_name, folder_str) = match self.filter {
            LibraryFilter::AllDocuments => ("all".to_string(), String::new()),
            LibraryFilter::Favorites => ("favorites".to_string(), String::new()),
            LibraryFilter::Trash => ("trash".to_string(), String::new()),
            LibraryFilter::Folder(fid) => ("folder".to_string(), fid.as_str_hyphenated()),
        };

        let dto = StateSnapshotDto {
            theme_mode: match self.settings.theme {
                ThemeMode::System => "system",
                ThemeMode::Dark => "dark",
                ThemeMode::Light => "light",
            }
            .to_string(),
            is_dark: !matches!(self.settings.theme, ThemeMode::Light),
            library_filter: filter_name,
            active_folder_id: folder_str,
            search_query: self.search_query.clone(),
            folders,
            documents,
            tree_docs,
            open_tabs,
            active_doc_id: self.active_doc_id.map(|id| id.as_str_hyphenated()),
            active_doc_title,
            active_is_pdf,
            active_is_text_doc,
            text_doc_body,
            active_tool: tool_to_str(self.active_tool).to_string(),
            active_color_index: self.active_color_index,
            stroke_width_pt: self.stroke_width_pt,
            can_undo,
            can_redo,
            ruler_visible: self.ruler.visible,
            zoom_percent,
            current_page,
            page_count,
            layout_mode,
            show_gaps,
            reading_mode,
            pdf_backend: PdfBackendKind::from_setting_str(&self.settings.pdf_backend)
                .as_setting_str()
                .to_string(),
            pdf_backend_active: self.pdf_backend.active_backend_id().to_string(),
            available_pdf_backends: AutoPdfBackend::available_backends()
                .into_iter()
                .map(str::to_string)
                .collect(),
            pages_meta,
            outline,
            search_hits,
            pen_backend: match self.settings.pen.backend {
                PenBackendMode::Auto => "auto",
                PenBackendMode::WindowsInk => "windows_ink",
                PenBackendMode::WinTab => "wintab",
            }
            .to_string(),
            pressure_gamma: self.settings.pen.curve.gamma,
            palm_rejection: self.settings.pen.palm_rejection,
            stroke_prediction: self.settings.pen.stroke_prediction,
            smoothing_strength: self.settings.pen.smoothing_strength,
            draw_and_hold_enabled: self.settings.pen.draw_and_hold_enabled,
            draw_and_hold_ms: self.settings.pen.draw_and_hold_ms.clamp(500, 1000),
            auto_fix_shapes_on_lift: self.settings.pen.auto_fix_shapes_on_lift,
            live_snap_label: self.stroke_builder.snapped_label.map(str::to_string),
            barrel_action: match self.settings.pen.barrel_action {
                PenButtonAction::TemporaryEraser => "eraser",
                PenButtonAction::TemporaryLasso => "lasso",
                PenButtonAction::ColorCycle => "color_cycle",
                PenButtonAction::None => "none",
            }
            .to_string(),
            active_shape_kind: shape_kind_to_str(self.active_shape_kind).to_string(),
            active_shape_style: shape_style_to_str(self.active_shape_style).to_string(),
            shape_fill_enabled: self.shape_fill_enabled,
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
            straight_highlighter: self.straight_highlighter,
            windows_ink_available: caps.windows_ink_available,
            wintab_detected: caps.wintab_driver_detected,
            live_pen_pressure: self.last_pen_pressure,
            live_pen_tilt_x: self.last_pen_tilt_x,
            live_pen_tilt_y: self.last_pen_tilt_y,
            live_pen_hover: self.last_pen_hover,
            editing_text: self.editing_text_dto(),
            selected_text_box: self.selected_lasso_text_dto(),
            status_message: self.status_message.clone(),
            status_seq: self.status_seq,
            status_is_error: self.status_is_error,
        };

        serde_json::to_string(&dto).unwrap_or_else(|_| "{}".to_string())
    }
    pub(crate) fn editing_text_screen_rect(&self) -> Option<[f32; 5]> {
        let (page_idx, _, rect_pt) = self.editing_text?;
        let s = self.active_doc_id.and_then(|id| self.sessions.get(&id))?;
        let placed = s
            .viewport
            .visible_pages(&s.doc.pages)
            .into_iter()
            .find(|p| p.page_index == page_idx)?;
        let p0 = placed
            .xform
            .page_to_screen(minote_core::PagePoint::new(rect_pt[0], rect_pt[1]));
        let p1 = placed
            .xform
            .page_to_screen(minote_core::PagePoint::new(rect_pt[2], rect_pt[3]));
        Some([
            p0.x.min(p1.x),
            p0.y.min(p1.y),
            (p1.x - p0.x).abs().max(72.0),
            (p1.y - p0.y).abs().max(30.0),
            placed.xform.scale,
        ])
    }

    fn editing_text_dto(&self) -> Option<EditingTextDto> {
        let (page_idx, text_id, rect_pt) = self.editing_text?;
        let screen_rect = self.editing_text_screen_rect()?;
        let s = self.active_doc_id.and_then(|id| self.sessions.get(&id))?;
        let page = s.doc.pages.get(page_idx)?;
        if let Some(tx) = page.texts.iter().find(|t| t.id == text_id) {
            Some(EditingTextDto {
                id: tx.id.as_str_hyphenated(),
                page_index: page_idx,
                rect_pt,
                screen_rect,
                is_new: false,
                text: tx.text.clone(),
                color_r: tx.color.r,
                color_g: tx.color.g,
                color_b: tx.color.b,
                color_a: tx.color.a,
                font_size_pt: tx.font_size_pt,
                bold: tx.bold,
                italic: tx.italic,
                align: text_align_to_str(tx.align).to_string(),
                font_family: font_family_to_str(tx.font_family).to_string(),
                bg_color: tx.bg_color.map(|c| [c.r, c.g, c.b, c.a]),
                border_color: tx.border_color.map(|c| [c.r, c.g, c.b, c.a]),
                bullet_list: tx.bullet_list,
                rotation_rad: tx.rotation_rad,
                spans: tx.spans.iter().map(text_run_to_dto).collect(),
            })
        } else {
            let col = crate::PALETTE[self.active_color_index];
            Some(EditingTextDto {
                id: text_id.as_str_hyphenated(),
                page_index: page_idx,
                rect_pt,
                screen_rect,
                is_new: true,
                text: String::new(),
                color_r: col.r,
                color_g: col.g,
                color_b: col.b,
                color_a: col.a,
                font_size_pt: 16.0,
                bold: false,
                italic: false,
                align: "left".to_string(),
                font_family: "sans".to_string(),
                bg_color: None,
                border_color: None,
                bullet_list: false,
                rotation_rad: 0.0,
                spans: Vec::new(),
            })
        }
    }

    fn selected_lasso_text_dto(&self) -> Option<EditingTextDto> {
        let page_idx = self.lasso.page_index?;
        let text_id = *self.lasso.selected_texts.first()?;
        let s = self.active_doc_id.and_then(|id| self.sessions.get(&id))?;
        let page = s.doc.pages.get(page_idx)?;
        let tx = page.texts.iter().find(|t| t.id == text_id)?;
        Some(EditingTextDto {
            id: tx.id.as_str_hyphenated(),
            page_index: page_idx,
            rect_pt: tx.rect_pt,
            screen_rect: [0.0, 0.0, (tx.rect_pt[2] - tx.rect_pt[0]).abs().max(72.0), (tx.rect_pt[3] - tx.rect_pt[1]).abs().max(30.0), 1.0],
            is_new: false,
            text: tx.text.clone(),
            color_r: tx.color.r,
            color_g: tx.color.g,
            color_b: tx.color.b,
            color_a: tx.color.a,
            font_size_pt: tx.font_size_pt,
            bold: tx.bold,
            italic: tx.italic,
            align: text_align_to_str(tx.align).to_string(),
            font_family: font_family_to_str(tx.font_family).to_string(),
            bg_color: tx.bg_color.map(|c| [c.r, c.g, c.b, c.a]),
            border_color: tx.border_color.map(|c| [c.r, c.g, c.b, c.a]),
            bullet_list: tx.bullet_list,
            rotation_rad: tx.rotation_rad,
            spans: tx.spans.iter().map(text_run_to_dto).collect(),
        })
    }
}

fn text_run_to_dto(r: &minote_engine::TextRun) -> TextRunDto {
    TextRunDto {
        start: r.start,
        end: r.end,
        color: r.color.map(|c| [c.r, c.g, c.b, c.a]),
        font_size_pt: r.font_size_pt,
        bold: r.bold,
        italic: r.italic,
        font_family: r.font_family.map(|f| font_family_to_str(f).to_string()),
    }
}

fn text_align_to_str(a: minote_engine::TextAlign) -> &'static str {
    match a {
        minote_engine::TextAlign::Left => "left",
        minote_engine::TextAlign::Center => "center",
        minote_engine::TextAlign::Right => "right",
    }
}

fn font_family_to_str(f: minote_engine::TextFontFamily) -> &'static str {
    match f {
        minote_engine::TextFontFamily::Sans => "sans",
        minote_engine::TextFontFamily::Handwriting => "handwriting",
        minote_engine::TextFontFamily::Serif => "serif",
        minote_engine::TextFontFamily::Mono => "mono",
    }
}

pub(crate) fn shape_style_to_str(s: ShapeStrokeStyle) -> &'static str {
    match s {
        ShapeStrokeStyle::Solid => "solid",
        ShapeStrokeStyle::Dashed => "dashed",
        ShapeStrokeStyle::Dotted => "dotted",
    }
}

pub(crate) fn tool_to_str(t: ToolKind) -> &'static str {
    match t {
        ToolKind::Hand => "hand",
        ToolKind::FountainPen => "fountain",
        ToolKind::BallpointPen => "ballpoint",
        ToolKind::Pencil => "pencil",
        ToolKind::BrushPen => "brush",
        ToolKind::Highlighter => "highlighter",
        ToolKind::WholeEraser => "whole_eraser",
        ToolKind::PartialEraser => "partial_eraser",
        ToolKind::Lasso => "lasso",
        ToolKind::Shape => "shape",
        ToolKind::SmartShape => "smart_shape",
        ToolKind::LaserPointer => "laser",
        ToolKind::Ruler => "ruler",
        ToolKind::TextTool => "text",
        ToolKind::ImageTool => "image",
        ToolKind::TapeTool => "tape",
    }
}

fn format_relative_age(
    now: chrono::DateTime<chrono::Utc>,
    then: chrono::DateTime<chrono::Utc>,
) -> String {
    let age = now.signed_duration_since(then);
    if age.num_days() >= 1 {
        format!("{} d ago", age.num_days())
    } else if age.num_hours() >= 1 {
        format!("{} h ago", age.num_hours())
    } else if age.num_minutes() >= 1 {
        format!("{} m ago", age.num_minutes())
    } else {
        "just now".to_string()
    }
}

fn flatten_outline(items: &[OutlineItem], indent: usize) -> Vec<OutlineDto> {
    let mut out = Vec::new();
    for it in items {
        out.push(OutlineDto {
            title: it.title.clone(),
            page_index: it.page_index.map_or(-1, |p| p as i32),
            indent,
        });
        out.extend(flatten_outline(&it.children, indent + 1));
    }
    out
}

pub(crate) use minote_graphics::unpremultiply_rgba_in_place;
