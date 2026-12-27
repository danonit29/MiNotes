//! Contextual inline Text Box commands (open, resize/move, commit, duplicate, paste, delete).

use minote_core::{ColorRgba, ObjectId, ScreenPoint};
use minote_engine::{TextAlign, TextFontFamily, TextObject, TextRun, point_hits_text};
use minote_storage::DocumentCommand;

use crate::bridge::dto::TextRunDto;
use crate::{MiNoteEngineHandle, PALETTE};

pub(crate) struct TextUpsertArgs {
    pub page_index: usize,
    pub id: String,
    pub rect_pt: [f32; 4],
    pub text: String,
    pub color_rgba: [u8; 4],
    pub font_size_pt: f32,
    pub bold: bool,
    pub italic: bool,
    pub align: String,
    pub font_family: String,
    pub bg_color: Option<[u8; 4]>,
    pub border_color: Option<[u8; 4]>,
    pub bullet_list: bool,
    pub rotation_rad: f32,
    pub spans: Vec<TextRunDto>,
}

fn parse_align(s: &str) -> TextAlign {
    match s {
        "center" => TextAlign::Center,
        "right" => TextAlign::Right,
        _ => TextAlign::Left,
    }
}

fn parse_font_family(s: &str) -> TextFontFamily {
    match s {
        "handwriting" => TextFontFamily::Handwriting,
        "serif" => TextFontFamily::Serif,
        "mono" => TextFontFamily::Mono,
        _ => TextFontFamily::Sans,
    }
}

fn opt_rgba(c: Option<[u8; 4]>) -> Option<ColorRgba> {
    c.map(|[r, g, b, a]| ColorRgba::new(r, g, b, a))
}

fn parse_spans(dtos: &[TextRunDto], max_utf16_len: usize) -> Vec<TextRun> {
    dtos.iter()
        .filter_map(|d| {
            let start = d.start.min(max_utf16_len);
            let end = d.end.min(max_utf16_len);
            (end > start).then(|| TextRun {
                start,
                end,
                color: opt_rgba(d.color),
                font_size_pt: d.font_size_pt.map(|pt| pt.clamp(8.0, 96.0)),
                bold: d.bold,
                italic: d.italic,
                font_family: d.font_family.as_deref().map(parse_font_family),
            })
        })
        .collect()
}

fn build_text_object(id: ObjectId, args: &TextUpsertArgs) -> TextObject {
    let r = args.rect_pt;
    let x0 = r[0].min(r[2]);
    let y0 = r[1].min(r[3]);
    let x1 = (x0 + (r[2] - r[0]).abs().max(72.0)).max(x0 + 72.0);
    let clean_text = args.text.trim_end().to_string();
    let line_cnt = clean_text.split('\n').count().max(1) as f32;
    let min_h = (args.font_size_pt * 1.35 * line_cnt + 8.0).max(28.0);
    let y1 = (y0 + (r[3] - r[1]).abs().max(min_h)).max(y0 + 28.0);
    let utf16_len = clean_text.encode_utf16().count();
    TextObject {
        id,
        rect_pt: [x0, y0, x1, y1],
        text: clean_text,
        color: ColorRgba::new(
            args.color_rgba[0],
            args.color_rgba[1],
            args.color_rgba[2],
            args.color_rgba[3],
        ),
        font_size_pt: args.font_size_pt.clamp(8.0, 96.0),
        bold: args.bold,
        italic: args.italic,
        align: parse_align(&args.align),
        font_family: parse_font_family(&args.font_family),
        bg_color: opt_rgba(args.bg_color),
        border_color: opt_rgba(args.border_color),
        bullet_list: args.bullet_list,
        rotation_rad: args.rotation_rad,
        spans: parse_spans(&args.spans, utf16_len),
    }
}

impl MiNoteEngineHandle {
    pub(crate) fn open_text_at(&mut self, x: f32, y: f32, only_existing: bool) {
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        self.hydrate_visible_pages(doc_id);
        let Some(s) = self.sessions.get(&doc_id) else {
            return;
        };
        let Some((page_idx, page_pt, _)) = s
            .viewport
            .hit_test_page_with_xform(&s.doc.pages, ScreenPoint { x, y })
        else {
            return;
        };
        let Some(page) = s.doc.pages.get(page_idx) else {
            return;
        };

        if let Some(existing) = page.texts.iter().rev().find(|t| point_hits_text(page_pt, t, 12.0)) {
            self.editing_text = Some((page_idx, existing.id, existing.rect_pt));
            self.dirty_canvas = true;
            return;
        }
        if only_existing {
            return;
        }

        let max_x = (page.width_pt - 16.0).max(120.0);
        let x0 = page_pt.x.clamp(16.0, (max_x - 140.0).max(16.0));
        let x1 = (x0 + 260.0).min(max_x);
        let y0 = page_pt.y.clamp(16.0, (page.height_pt - 48.0).max(16.0));
        let y1 = y0 + 44.0;
        self.editing_text = Some((page_idx, ObjectId::new(), [x0, y0, x1, y1]));
        self.dirty_canvas = true;
    }

    pub(crate) fn set_editing_text_bounds(&mut self, page_index: usize, id_str: &str, rect_pt: [f32; 4]) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let oid = ObjectId::from_uuid(uuid);
        if let Some((cur_page, cur_id, cur_rect)) = self.editing_text.as_mut()
            && *cur_page == page_index
            && *cur_id == oid
        {
            *cur_rect = rect_pt;
        } else {
            self.editing_text = Some((page_index, oid, rect_pt));
            self.dirty_canvas = true;
        }
    }

    pub(crate) fn commit_text_object(&mut self, args: TextUpsertArgs, clear_editing: bool) {
        let Ok(uuid) = uuid::Uuid::parse_str(&args.id) else {
            if clear_editing {
                self.editing_text = None;
                self.dirty_canvas = true;
            }
            return;
        };
        let oid = ObjectId::from_uuid(uuid);
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        self.hydrate_visible_pages(doc_id);
        let jp = self.workspace.journal_path(doc_id);
        let Some(s) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        let Some(page) = s.doc.pages.get(args.page_index) else {
            return;
        };
        let existing = page.texts.iter().find(|t| t.id == oid).cloned();
        let trimmed_empty = args.text.trim().is_empty();

        if trimmed_empty {
            if let Some(old) = existing {
                s.history.execute(
                    DocumentCommand::PatchPageContent {
                        page_index: args.page_index,
                        removed_strokes: Vec::new(),
                        added_strokes: Vec::new(),
                        removed_shapes: Vec::new(),
                        added_shapes: Vec::new(),
                        removed_texts: vec![old],
                        added_texts: Vec::new(),
                        removed_images: Vec::new(),
                        added_images: Vec::new(),
                        removed_tapes: Vec::new(),
                        added_tapes: Vec::new(),
                    },
                    &mut s.doc,
                    Some(&jp),
                );
                s.doc.modified_at = chrono::Utc::now();
            }
        } else {
            let next = build_text_object(oid, &args);
            if let Some(old) = existing {
                if old != next {
                    s.history.execute(
                        DocumentCommand::PatchPageContent {
                            page_index: args.page_index,
                            removed_strokes: Vec::new(),
                            added_strokes: Vec::new(),
                            removed_shapes: Vec::new(),
                            added_shapes: Vec::new(),
                            removed_texts: vec![old],
                            added_texts: vec![next],
                            removed_images: Vec::new(),
                            added_images: Vec::new(),
                            removed_tapes: Vec::new(),
                            added_tapes: Vec::new(),
                        },
                        &mut s.doc,
                        Some(&jp),
                    );
                    s.doc.modified_at = chrono::Utc::now();
                }
            } else {
                s.history.execute(
                    DocumentCommand::AddText {
                        page_index: args.page_index,
                        text: next,
                    },
                    &mut s.doc,
                    Some(&jp),
                );
                s.doc.modified_at = chrono::Utc::now();
            }
        }

        if clear_editing {
            self.editing_text = None;
        }
        self.dirty_canvas = true;
    }

    pub(crate) fn duplicate_text_object(&mut self, args: TextUpsertArgs) {
        if args.text.trim().is_empty() {
            return;
        }
        let page_index = args.page_index;
        self.commit_text_object(args, false);
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        self.hydrate_visible_pages(doc_id);
        let jp = self.workspace.journal_path(doc_id);
        let Some(s) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        let Some(page) = s.doc.pages.get(page_index) else {
            return;
        };
        let Some((_, orig_id, _)) = self.editing_text else {
            return;
        };
        let Some(mut dup) = page.texts.iter().find(|t| t.id == orig_id).cloned() else {
            return;
        };
        dup.id = ObjectId::new();
        let dx = 18.0_f32;
        let dy = 18.0_f32;
        let w = (dup.rect_pt[2] - dup.rect_pt[0]).abs();
        let h = (dup.rect_pt[3] - dup.rect_pt[1]).abs();
        let nx0 = (dup.rect_pt[0] + dx).min((page.width_pt - w - 8.0).max(8.0));
        let ny0 = (dup.rect_pt[1] + dy).min((page.height_pt - h - 8.0).max(8.0));
        dup.rect_pt = [nx0, ny0, nx0 + w, ny0 + h];
        let dup_id = dup.id;
        let dup_rect = dup.rect_pt;
        s.history.execute(
            DocumentCommand::AddText {
                page_index,
                text: dup,
            },
            &mut s.doc,
            Some(&jp),
        );
        s.doc.modified_at = chrono::Utc::now();
        self.editing_text = Some((page_index, dup_id, dup_rect));
        self.dirty_canvas = true;
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paste_text_object(
        &mut self,
        width_pt: f32,
        height_pt: f32,
        mut args: TextUpsertArgs,
        screen_x: Option<f32>,
        screen_y: Option<f32>,
    ) {
        if args.text.trim().is_empty() {
            return;
        }
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        self.hydrate_visible_pages(doc_id);
        let jp = self.workspace.journal_path(doc_id);
        let Some(s) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        let target = screen_x
            .zip(screen_y)
            .and_then(|(sx, sy)| s.viewport.hit_test_page(&s.doc.pages, ScreenPoint { x: sx, y: sy }));
        let (page_idx, anchor_pt) = if let Some((idx, pt)) = target {
            (idx, pt)
        } else {
            let idx = s.viewport.current_page.min(s.doc.pages.len().saturating_sub(1));
            let center = ScreenPoint {
                x: self.last_canvas_w * 0.42,
                y: self.last_canvas_h * 0.38,
            };
            let pt = s
                .viewport
                .hit_test_page(&s.doc.pages, center)
                .map_or(minote_core::PagePoint::new(80.0, 80.0), |(_, p)| p);
            (idx, pt)
        };
        let Some(page) = s.doc.pages.get(page_idx) else {
            return;
        };
        let w = width_pt.clamp(72.0, (page.width_pt - 16.0).max(120.0));
        let h = height_pt.clamp(28.0, (page.height_pt - 16.0).max(80.0));
        let x0 = if s.viewport.layout == minote_engine::PageLayoutMode::Infinite {
            anchor_pt.x
        } else {
            anchor_pt.x.clamp(12.0, (page.width_pt - w - 12.0).max(12.0))
        };
        let y0 = if s.viewport.layout == minote_engine::PageLayoutMode::Infinite {
            anchor_pt.y
        } else {
            anchor_pt.y.clamp(12.0, (page.height_pt - h - 12.0).max(12.0))
        };
        args.page_index = page_idx;
        args.rect_pt = [x0, y0, x0 + w, y0 + h];
        let new_id = ObjectId::new();
        let obj = build_text_object(new_id, &args);
        let final_rect = obj.rect_pt;
        s.history.execute(
            DocumentCommand::AddText {
                page_index: page_idx,
                text: obj,
            },
            &mut s.doc,
            Some(&jp),
        );
        s.doc.modified_at = chrono::Utc::now();
        self.lasso.clear();
        self.editing_text = Some((page_idx, new_id, final_rect));
        self.dirty_canvas = true;
    }

    pub(crate) fn delete_text_object(&mut self, page_index: usize, id_str: &str) {
        self.editing_text = None;
        if let Ok(uuid) = uuid::Uuid::parse_str(id_str) {
            let oid = ObjectId::from_uuid(uuid);
            if let Some(doc_id) = self.active_doc_id {
                let jp = self.workspace.journal_path(doc_id);
                if let Some(s) = self.sessions.get_mut(&doc_id)
                    && let Some(page) = s.doc.pages.get(page_index)
                    && let Some(old) = page.texts.iter().find(|t| t.id == oid).cloned()
                {
                    s.history.execute(
                        DocumentCommand::PatchPageContent {
                            page_index,
                            removed_strokes: Vec::new(),
                            added_strokes: Vec::new(),
                            removed_shapes: Vec::new(),
                            added_shapes: Vec::new(),
                            removed_texts: vec![old],
                            added_texts: Vec::new(),
                            removed_images: Vec::new(),
                            added_images: Vec::new(),
                            removed_tapes: Vec::new(),
                            added_tapes: Vec::new(),
                        },
                        &mut s.doc,
                        Some(&jp),
                    );
                    s.doc.modified_at = chrono::Utc::now();
                }
            }
        }
        self.dirty_canvas = true;
    }

    pub(crate) fn add_quick_text_at(&mut self, x: f32, y: f32, text: String, font_size_pt: Option<f32>, bold: Option<bool>) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
            && let Some((page_idx, page_pt)) =
                s.viewport.hit_test_page(&s.doc.pages, ScreenPoint { x, y })
        {
            let jp = self.workspace.journal_path(id);
            s.history.execute(
                DocumentCommand::AddText {
                    page_index: page_idx,
                    text: TextObject {
                        id: ObjectId::new(),
                        rect_pt: [page_pt.x, page_pt.y, page_pt.x + 260.0, page_pt.y + 80.0],
                        text: trimmed.to_string(),
                        color: PALETTE[self.active_color_index],
                        font_size_pt: font_size_pt.unwrap_or(14.0).clamp(8.0, 72.0),
                        bold: bold.unwrap_or(false),
                        ..Default::default()
                    },
                },
                &mut s.doc,
                Some(&jp),
            );
            self.dirty_canvas = true;
        }
    }
}
