use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};
use minote_core::{ColorRgba, PagePoint};

use crate::backend::{OutlineItem, PdfError};

/// Variable-width round-capped capsule between two page points (RNote-style ink outline).
#[derive(Clone, Copy, Debug)]
pub struct ExportCapsule {
    pub p0: PagePoint,
    pub r0: f32,
    pub p1: PagePoint,
    pub r1: f32,
}

#[derive(Clone, Debug)]
pub struct ExportStroke {
    pub points: Vec<PagePoint>,
    pub color: ColorRgba,
    pub width_pt: f32,
    pub is_highlighter: bool,
    /// When non-empty the stroke is exported as filled variable-width vector capsules.
    pub capsules: Vec<ExportCapsule>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportShapeKind {
    Line,
    Arrow,
    Rectangle,
    Ellipse,
    Triangle,
    CoordSystem2D,
    Grid,
    Diamond,
    RoundedRectangle,
    ElbowArrow,
    CurvedArrow,
}

#[derive(Clone, Debug)]
pub struct ExportShape {
    pub kind: ExportShapeKind,
    pub rect_pt: [f32; 4],
    pub color: ColorRgba,
    pub stroke_width_pt: f32,
    pub fill_color: Option<ColorRgba>,
}

#[derive(Clone, Debug)]
pub struct ExportAnnotationRect {
    pub rect_pt: [f32; 4],
    pub color: ColorRgba,
    pub text: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ExportPageOverlay {
    pub page_index: usize,
    pub is_blank_inserted: bool,
    pub width_pt: f32,
    pub height_pt: f32,
    pub strokes: Vec<ExportStroke>,
    pub highlights: Vec<ExportAnnotationRect>,
    pub shapes: Vec<ExportShape>,
}

const HIGHLIGHT_GS_NAME: &str = "GSMinoteHL";

fn real(v: f32) -> Object {
    Object::Real(f64::from(v))
}

/// Path emitter that takes page coordinates (origin top-left) and flips Y into PDF space.
struct PdfPath<'a> {
    ops: &'a mut Vec<Operation>,
    h: f32,
}

impl PdfPath<'_> {
    fn m(&mut self, x: f32, y: f32) {
        self.ops
            .push(Operation::new("m", vec![real(x), real(self.h - y)]));
    }

    fn l(&mut self, x: f32, y: f32) {
        self.ops
            .push(Operation::new("l", vec![real(x), real(self.h - y)]));
    }

    fn c(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32) {
        self.ops.push(Operation::new(
            "c",
            vec![
                real(x1),
                real(self.h - y1),
                real(x2),
                real(self.h - y2),
                real(x3),
                real(self.h - y3),
            ],
        ));
    }

    fn close(&mut self) {
        self.ops.push(Operation::new("h", vec![]));
    }

    fn capsule(&mut self, cap: &ExportCapsule) {
        const CAP_K: f32 = 4.0 / 3.0;
        let r0 = cap.r0.max(0.2);
        let r1 = cap.r1.max(0.2);
        let (s0, s1) = (cap.p0, cap.p1);
        let dx = s1.x - s0.x;
        let dy = s1.y - s0.y;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-3 {
            let k = r0 * CAP_K;
            self.m(s0.x, s0.y - r0);
            self.c(s0.x + k, s0.y - r0, s0.x + k, s0.y + r0, s0.x, s0.y + r0);
            self.c(s0.x - k, s0.y + r0, s0.x - k, s0.y - r0, s0.x, s0.y - r0);
            self.close();
            return;
        }
        let (ux, uy) = (dx / len, dy / len);
        let (nx, ny) = (-uy, ux);
        let (k0, k1) = (r0 * CAP_K, r1 * CAP_K);
        let (p0px, p0py) = (s0.x + nx * r0, s0.y + ny * r0);
        let (p0nx, p0ny) = (s0.x - nx * r0, s0.y - ny * r0);
        let (p1px, p1py) = (s1.x + nx * r1, s1.y + ny * r1);
        let (p1nx, p1ny) = (s1.x - nx * r1, s1.y - ny * r1);
        self.m(p0nx, p0ny);
        self.c(
            p0nx - ux * k0,
            p0ny - uy * k0,
            p0px - ux * k0,
            p0py - uy * k0,
            p0px,
            p0py,
        );
        self.l(p1px, p1py);
        self.c(
            p1px + ux * k1,
            p1py + uy * k1,
            p1nx + ux * k1,
            p1ny + uy * k1,
            p1nx,
            p1ny,
        );
        self.close();
    }

    fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32) {
        const K: f32 = 0.552_284_8;
        self.m(cx + rx, cy);
        self.c(cx + rx, cy + K * ry, cx + K * rx, cy + ry, cx, cy + ry);
        self.c(cx - K * rx, cy + ry, cx - rx, cy + K * ry, cx - rx, cy);
        self.c(cx - rx, cy - K * ry, cx - K * rx, cy - ry, cx, cy - ry);
        self.c(cx + K * rx, cy - ry, cx + rx, cy - K * ry, cx + rx, cy);
        self.close();
    }
}

fn color_op(name: &str, c: ColorRgba) -> Operation {
    Operation::new(
        name,
        vec![
            Object::Real(f64::from(c.r) / 255.0),
            Object::Real(f64::from(c.g) / 255.0),
            Object::Real(f64::from(c.b) / 255.0),
        ],
    )
}

fn append_shape_ops(ops: &mut Vec<Operation>, shape: &ExportShape, h: f32) {
    let [ax, ay, bx, by] = shape.rect_pt;
    let (x0, x1) = (ax.min(bx), ax.max(bx));
    let (y0, y1) = (ay.min(by), ay.max(by));
    ops.push(Operation::new("q", vec![]));
    ops.push(Operation::new("J", vec![Object::Integer(1)]));
    ops.push(Operation::new("j", vec![Object::Integer(1)]));
    ops.push(Operation::new("w", vec![real(shape.stroke_width_pt.max(0.5))]));
    ops.push(color_op("RG", shape.color));
    let closed = matches!(
        shape.kind,
        ExportShapeKind::Rectangle
            | ExportShapeKind::RoundedRectangle
            | ExportShapeKind::Ellipse
            | ExportShapeKind::Triangle
            | ExportShapeKind::Diamond
    );
    let fill = shape.fill_color.filter(|_| closed);
    if let Some(fc) = fill {
        ops.push(color_op("rg", fc));
    }
    {
        let mut p = PdfPath { ops, h };
        match shape.kind {
            ExportShapeKind::Line => {
                p.m(ax, ay);
                p.l(bx, by);
            }
            ExportShapeKind::Arrow => {
                p.m(ax, ay);
                p.l(bx, by);
                let (dx, dy) = (bx - ax, by - ay);
                let len = (dx * dx + dy * dy).sqrt().max(1e-3);
                let (ux, uy) = (dx / len, dy / len);
                let (nx, ny) = (-uy, ux);
                let head = 7.5_f32;
                let wing = head * 0.55;
                p.m(bx, by);
                p.l(bx - ux * head + nx * wing, by - uy * head + ny * wing);
                p.m(bx, by);
                p.l(bx - ux * head - nx * wing, by - uy * head - ny * wing);
            }
            ExportShapeKind::Rectangle => {
                p.m(x0, y0);
                p.l(x1.max(x0 + 1.0), y0);
                p.l(x1.max(x0 + 1.0), y1.max(y0 + 1.0));
                p.l(x0, y1.max(y0 + 1.0));
                p.close();
            }
            ExportShapeKind::Ellipse => {
                p.ellipse(
                    (x0 + x1) * 0.5,
                    (y0 + y1) * 0.5,
                    ((x1 - x0) * 0.5).max(1.0),
                    ((y1 - y0) * 0.5).max(1.0),
                );
            }
            ExportShapeKind::Triangle => {
                p.m((x0 + x1) * 0.5, y0);
                p.l(x1, y1);
                p.l(x0, y1);
                p.close();
            }
            ExportShapeKind::Diamond => {
                let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
                p.m(cx, y0);
                p.l(x1, cy);
                p.l(cx, y1);
                p.l(x0, cy);
                p.close();
            }
            ExportShapeKind::RoundedRectangle => {
                let w = (x1 - x0).max(2.0);
                let h_r = (y1 - y0).max(2.0);
                let r = (w.min(h_r) * 0.22).clamp(2.0, 18.0);
                const K: f32 = 0.552_284_8;
                let kr = r * K;
                p.m(x0 + r, y0);
                p.l(x1 - r, y0);
                p.c(x1 - r + kr, y0, x1, y0 + r - kr, x1, y0 + r);
                p.l(x1, y1 - r);
                p.c(x1, y1 - r + kr, x1 - r + kr, y1, x1 - r, y1);
                p.l(x0 + r, y1);
                p.c(x0 + r - kr, y1, x0, y1 - r + kr, x0, y1 - r);
                p.l(x0, y0 + r);
                p.c(x0, y0 + r - kr, x0 + r - kr, y0, x0 + r, y0);
                p.close();
            }
            ExportShapeKind::ElbowArrow => {
                let mx = (ax + bx) * 0.5;
                p.m(ax, ay);
                p.l(mx, ay);
                p.l(mx, by);
                p.l(bx, by);
                let dir = if bx >= mx { 1.0_f32 } else { -1.0_f32 };
                let head = 7.5_f32;
                let wing = head * 0.55;
                p.m(bx, by);
                p.l(bx - dir * head, by - wing);
                p.m(bx, by);
                p.l(bx - dir * head, by + wing);
            }
            ExportShapeKind::CurvedArrow => {
                let (c1x, c1y) = (ax + (bx - ax) * 0.55, ay);
                let (c2x, c2y) = (ax + (bx - ax) * 0.45, by);
                p.m(ax, ay);
                p.c(c1x, c1y, c2x, c2y, bx, by);
                let (dx, dy) = (bx - c2x, by - c2y);
                let len = (dx * dx + dy * dy).sqrt().max(1e-3);
                let (ux, uy) = (dx / len, dy / len);
                let (nx, ny) = (-uy, ux);
                let head = 7.5_f32;
                let wing = head * 0.55;
                p.m(bx, by);
                p.l(bx - ux * head + nx * wing, by - uy * head + ny * wing);
                p.m(bx, by);
                p.l(bx - ux * head - nx * wing, by - uy * head - ny * wing);
            }
            ExportShapeKind::CoordSystem2D => {
                let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
                let head = 6.5_f32;
                let wing = head * 0.52;
                p.m(x0, cy);
                p.l(x1, cy);
                p.m(x1, cy);
                p.l(x1 - head, cy - wing);
                p.m(x1, cy);
                p.l(x1 - head, cy + wing);
                p.m(cx, y1);
                p.l(cx, y0);
                p.m(cx, y0);
                p.l(cx - wing, y0 + head);
                p.m(cx, y0);
                p.l(cx + wing, y0 + head);
                let tick_step = 16.0_f32;
                let tick_half = 3.0_f32;
                let mut tx = tick_step;
                while cx + tx < x1 - head {
                    p.m(cx + tx, cy - tick_half);
                    p.l(cx + tx, cy + tick_half);
                    p.m(cx - tx, cy - tick_half);
                    p.l(cx - tx, cy + tick_half);
                    tx += tick_step;
                }
                let mut ty = tick_step;
                while cy - ty > y0 + head {
                    p.m(cx - tick_half, cy - ty);
                    p.l(cx + tick_half, cy - ty);
                    p.m(cx - tick_half, cy + ty);
                    p.l(cx + tick_half, cy + ty);
                    ty += tick_step;
                }
            }
            ExportShapeKind::Grid => {
                let step = 18.0_f32;
                let mut gx = x0;
                while gx <= x1 + 0.5 {
                    p.m(gx, y0);
                    p.l(gx, y1);
                    gx += step;
                }
                let mut gy = y0;
                while gy <= y1 + 0.5 {
                    p.m(x0, gy);
                    p.l(x1, gy);
                    gy += step;
                }
            }
        }
    }
    let paint = match (fill.is_some(), shape.stroke_width_pt > 0.0) {
        (true, true) => "B",
        (true, false) => "f",
        _ => "S",
    };
    ops.push(Operation::new(paint, vec![]));
    ops.push(Operation::new("Q", vec![]));
}

/// Registers `/GSMinoteHL` (translucent multiply) in the page resources without touching other pages.
fn ensure_page_extgstate(doc: &mut Document, page_id: ObjectId, gs_id: ObjectId) {
    fn resolve_dict(doc: &Document, obj: &Object) -> Option<Dictionary> {
        match obj {
            Object::Dictionary(d) => Some(d.clone()),
            Object::Reference(id) => doc.get_dictionary(*id).ok().cloned(),
            _ => None,
        }
    }

    let mut resources: Option<Dictionary> = None;
    let mut cursor = Some(page_id);
    for _ in 0..16 {
        let Some(id) = cursor else {
            break;
        };
        let Ok(dict) = doc.get_dictionary(id) else {
            break;
        };
        if let Ok(res) = dict.get(b"Resources") {
            resources = resolve_dict(doc, res);
            break;
        }
        cursor = dict.get(b"Parent").and_then(Object::as_reference).ok();
    }
    let mut resources = resources.unwrap_or_default();
    let mut ext = resources
        .get(b"ExtGState")
        .ok()
        .and_then(|o| resolve_dict(doc, o))
        .unwrap_or_default();
    ext.set(HIGHLIGHT_GS_NAME, Object::Reference(gs_id));
    resources.set("ExtGState", Object::Dictionary(ext));
    if let Ok(page_dict) = doc.get_dictionary_mut(page_id) {
        page_dict.set("Resources", Object::Dictionary(resources));
    }
}

pub struct LopdfEditor;

impl LopdfEditor {
    pub fn read_outline_from_bytes(bytes: &[u8]) -> Result<Vec<OutlineItem>, PdfError> {
        let doc = Document::load_mem(bytes).map_err(|e| PdfError::Parse(e.to_string()))?;
        let page_map: HashMap<ObjectId, u32> = doc
            .get_pages()
            .into_iter()
            .map(|(num, id)| (id, num.saturating_sub(1)))
            .collect();

        let Ok(catalog) = doc.catalog() else {
            return Ok(Vec::new());
        };
        let Ok(outlines_ref) = catalog.get(b"Outlines").and_then(Object::as_reference) else {
            return Ok(Vec::new());
        };
        let Ok(outlines_dict) = doc.get_dictionary(outlines_ref) else {
            return Ok(Vec::new());
        };
        let Ok(first_ref) = outlines_dict.get(b"First").and_then(Object::as_reference) else {
            return Ok(Vec::new());
        };

        Ok(Self::walk_outline_siblings(&doc, &page_map, first_ref, 0))
    }

    fn walk_outline_siblings(
        doc: &Document,
        page_map: &HashMap<ObjectId, u32>,
        mut cur: ObjectId,
        depth: usize,
    ) -> Vec<OutlineItem> {
        if depth > 16 {
            return Vec::new();
        }
        let mut items = Vec::new();
        let mut guard = 0;
        while guard < 512 {
            guard += 1;
            let Ok(dict) = doc.get_dictionary(cur) else {
                break;
            };
            let title = dict
                .get(b"Title")
                .ok()
                .and_then(|o| match o {
                    Object::String(bytes, _) => Some(String::from_utf8_lossy(bytes).to_string()),
                    _ => None,
                })
                .unwrap_or_else(|| "Section".to_string());

            let page_index = Self::resolve_outline_page(doc, page_map, dict);
            let children = dict
                .get(b"First")
                .and_then(Object::as_reference)
                .map(|child_ref| Self::walk_outline_siblings(doc, page_map, child_ref, depth + 1))
                .unwrap_or_default();

            items.push(OutlineItem {
                title,
                page_index,
                children,
            });

            match dict.get(b"Next").and_then(Object::as_reference) {
                Ok(next_ref) if next_ref != cur => cur = next_ref,
                _ => break,
            }
        }
        items
    }

    fn resolve_outline_page(
        doc: &Document,
        page_map: &HashMap<ObjectId, u32>,
        dict: &Dictionary,
    ) -> Option<u32> {
        if let Ok(dest) = dict.get(b"Dest")
            && let Ok(arr) = dest.as_array()
            && let Some(first) = arr.first()
            && let Ok(page_id) = first.as_reference()
        {
            return page_map.get(&page_id).copied();
        }
        if let Ok(action_ref) = dict.get(b"A").and_then(Object::as_reference)
            && let Ok(action_dict) = doc.get_dictionary(action_ref)
            && let Ok(arr) = action_dict.get(b"D").and_then(Object::as_array)
            && let Some(first) = arr.first()
            && let Ok(page_id) = first.as_reference()
        {
            return page_map.get(&page_id).copied();
        }
        None
    }

    pub fn rotate_page(pdf_path: &Path, page_one_based: u32, delta_deg: i32) -> Result<(), PdfError> {
        let mut doc = Document::load(pdf_path).map_err(|e| PdfError::Edit(e.to_string()))?;
        let pages = doc.get_pages();
        let Some(&page_id) = pages.get(&page_one_based) else {
            return Err(PdfError::PageOutOfBounds(page_one_based.saturating_sub(1)));
        };
        let current = doc
            .get_dictionary(page_id)
            .ok()
            .and_then(|d| d.get(b"Rotate").ok())
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0) as i32;
        let next = (current + delta_deg).rem_euclid(360);
        if let Ok(Object::Dictionary(dict)) = doc.get_object_mut(page_id) {
            dict.set("Rotate", Object::Integer(i64::from(next)));
        }
        doc.save(pdf_path).map_err(|e| PdfError::Edit(e.to_string()))?;
        Ok(())
    }

    pub fn delete_pages(pdf_path: &Path, pages_one_based: &[u32]) -> Result<(), PdfError> {
        let mut doc = Document::load(pdf_path).map_err(|e| PdfError::Edit(e.to_string()))?;
        doc.delete_pages(pages_one_based);
        doc.save(pdf_path).map_err(|e| PdfError::Edit(e.to_string()))?;
        Ok(())
    }

    pub fn merge_pdfs(inputs: &[&Path], output: &Path) -> Result<(), PdfError> {
        if inputs.is_empty() {
            return Err(PdfError::Edit("No input PDF files provided".into()));
        }
        let mut max_id = 1;
        let mut documents_pages: BTreeMap<ObjectId, Object> = BTreeMap::new();
        let mut documents_objects: BTreeMap<ObjectId, Object> = BTreeMap::new();

        for path in inputs {
            let mut doc = Document::load(path).map_err(|e| PdfError::Edit(e.to_string()))?;
            doc.renumber_objects_with(max_id);
            max_id = doc.max_id + 1;
            for (_, object_id) in doc.get_pages() {
                if let Ok(obj) = doc.get_object(object_id) {
                    documents_pages.insert(object_id, obj.clone());
                }
            }
            documents_objects.extend(doc.objects);
        }

        let mut merged = Document::with_version("1.5");
        let pages_id = merged.new_object_id();
        let mut kids = Vec::new();
        for (page_id, obj) in documents_pages {
            if let Ok(mut dict) = obj.as_dict().cloned() {
                dict.set("Parent", pages_id);
                merged.objects.insert(page_id, Object::Dictionary(dict));
                kids.push(Object::Reference(page_id));
            }
        }
        for (id, obj) in documents_objects {
            merged.objects.entry(id).or_insert(obj);
        }
        let mut pages_dict = Dictionary::new();
        pages_dict.set("Type", "Pages");
        pages_dict.set("Count", kids.len() as i64);
        pages_dict.set("Kids", kids);
        merged.objects.insert(pages_id, Object::Dictionary(pages_dict));

        let catalog_id = merged.new_object_id();
        let mut catalog = Dictionary::new();
        catalog.set("Type", "Catalog");
        catalog.set("Pages", pages_id);
        merged.objects.insert(catalog_id, Object::Dictionary(catalog));
        merged.trailer.set("Root", catalog_id);
        merged.max_id = max_id.max(catalog_id.0);
        merged.compress();
        merged.save(output).map_err(|e| PdfError::Edit(e.to_string()))?;
        Ok(())
    }

    pub fn split_pdf(input: &Path, one_based_pages: &[u32], output: &Path) -> Result<(), PdfError> {
        let mut doc = Document::load(input).map_err(|e| PdfError::Edit(e.to_string()))?;
        let all_pages: Vec<u32> = doc.get_pages().keys().copied().collect();
        let to_delete: Vec<u32> = all_pages
            .into_iter()
            .filter(|p| !one_based_pages.contains(p))
            .collect();
        if to_delete.len() == doc.get_pages().len() {
            return Err(PdfError::Edit("Split selection cannot be empty".into()));
        }
        doc.delete_pages(&to_delete);
        doc.save(output).map_err(|e| PdfError::Edit(e.to_string()))?;
        Ok(())
    }

    /// Exports vector ink strokes & highlights into a real PDF file without rasterizing pages.
    pub fn export_annotated_pdf(
        source_pdf: Option<&Path>,
        overlays: &[ExportPageOverlay],
        output_path: &Path,
    ) -> Result<(), PdfError> {
        let mut doc = match source_pdf {
            Some(path) => Document::load(path).map_err(|e| PdfError::Edit(e.to_string()))?,
            None => Document::with_version("1.5"),
        };
        let hl_gs_id = doc.add_object(dictionary! {
            "Type" => "ExtGState",
            "ca" => 0.37_f64,
            "CA" => 0.37_f64,
            "BM" => "Multiply",
        });

        if source_pdf.is_none() {
            let pages_id = doc.new_object_id();
            let mut kids = Vec::new();
            for ov in overlays {
                let page_id = doc.new_object_id();
                let mut page_dict = Dictionary::new();
                page_dict.set("Type", "Page");
                page_dict.set("Parent", pages_id);
                page_dict.set(
                    "MediaBox",
                    vec![
                        Object::Real(0.0),
                        Object::Real(0.0),
                        Object::Real(f64::from(ov.width_pt)),
                        Object::Real(f64::from(ov.height_pt)),
                    ],
                );
                page_dict.set(
                    "Resources",
                    dictionary! {
                        "ExtGState" => dictionary! { HIGHLIGHT_GS_NAME => hl_gs_id },
                    },
                );
                let ops = Self::build_overlay_ops(ov);
                let content = Content { operations: ops };
                let encoded = content.encode().map_err(|e| PdfError::Edit(e.to_string()))?;
                let content_id = doc.add_object(Stream::new(Dictionary::new(), encoded));
                page_dict.set("Contents", content_id);
                doc.objects.insert(page_id, Object::Dictionary(page_dict));
                kids.push(Object::Reference(page_id));
            }
            let mut pages_dict = Dictionary::new();
            pages_dict.set("Type", "Pages");
            pages_dict.set("Count", kids.len() as i64);
            pages_dict.set("Kids", kids);
            doc.objects.insert(pages_id, Object::Dictionary(pages_dict));
            let catalog_id = doc.add_object(dictionary! {
                "Type" => "Catalog",
                "Pages" => pages_id,
            });
            doc.trailer.set("Root", catalog_id);
        } else {
            let pages = doc.get_pages();
            for ov in overlays {
                let page_num = (ov.page_index as u32) + 1;
                if let Some(&page_id) = pages.get(&page_num) {
                    let ops = Self::build_overlay_ops(ov);
                    if ops.is_empty() {
                        continue;
                    }
                    ensure_page_extgstate(&mut doc, page_id, hl_gs_id);
                    doc.add_to_page_content(page_id, Content { operations: ops })
                        .map_err(|e| PdfError::Edit(e.to_string()))?;
                }
            }
        }

        doc.save(output_path).map_err(|e| PdfError::Edit(e.to_string()))?;
        Ok(())
    }

    fn build_overlay_ops(ov: &ExportPageOverlay) -> Vec<Operation> {
        let mut ops = Vec::new();
        let h = ov.height_pt;

        for hl in &ov.highlights {
            let [x0, y0, x1, y1] = hl.rect_pt;
            let pdf_y = h - y1;
            let rh = (y1 - y0).max(1.0);
            let rw = (x1 - x0).max(1.0);
            ops.push(Operation::new("q", vec![]));
            ops.push(Operation::new(
                "gs",
                vec![Object::Name(HIGHLIGHT_GS_NAME.as_bytes().to_vec())],
            ));
            ops.push(Operation::new(
                "rg",
                vec![
                    Object::Real(f64::from(hl.color.r) / 255.0),
                    Object::Real(f64::from(hl.color.g) / 255.0),
                    Object::Real(f64::from(hl.color.b) / 255.0),
                ],
            ));
            ops.push(Operation::new(
                "re",
                vec![
                    Object::Real(f64::from(x0)),
                    Object::Real(f64::from(pdf_y)),
                    Object::Real(f64::from(rw)),
                    Object::Real(f64::from(rh)),
                ],
            ));
            ops.push(Operation::new("f", vec![]));
            ops.push(Operation::new("Q", vec![]));
        }

        // Highlighter strokes sit underneath ink, translucent + multiply like the on-screen canvas.
        for stroke in ov.strokes.iter().filter(|s| s.is_highlighter) {
            if stroke.points.len() < 2 {
                continue;
            }
            ops.push(Operation::new("q", vec![]));
            ops.push(Operation::new(
                "gs",
                vec![Object::Name(HIGHLIGHT_GS_NAME.as_bytes().to_vec())],
            ));
            ops.push(Operation::new("J", vec![Object::Integer(2)]));
            ops.push(Operation::new("j", vec![Object::Integer(1)]));
            ops.push(Operation::new("w", vec![real(stroke.width_pt.max(1.0))]));
            ops.push(color_op("RG", stroke.color));
            {
                let mut p = PdfPath { ops: &mut ops, h };
                p.m(stroke.points[0].x, stroke.points[0].y);
                for pt in stroke.points.iter().skip(1) {
                    p.l(pt.x, pt.y);
                }
            }
            ops.push(Operation::new("S", vec![]));
            ops.push(Operation::new("Q", vec![]));
        }

        for shape in &ov.shapes {
            append_shape_ops(&mut ops, shape, h);
        }

        for stroke in ov.strokes.iter().filter(|s| !s.is_highlighter) {
            if !stroke.capsules.is_empty() {
                ops.push(Operation::new("q", vec![]));
                ops.push(color_op("rg", stroke.color));
                for batch in stroke.capsules.chunks(64) {
                    {
                        let mut p = PdfPath { ops: &mut ops, h };
                        for cap in batch {
                            p.capsule(cap);
                        }
                    }
                    ops.push(Operation::new("f", vec![]));
                }
                ops.push(Operation::new("Q", vec![]));
                continue;
            }
            if stroke.points.len() < 2 {
                continue;
            }
            ops.push(Operation::new("q", vec![]));
            ops.push(Operation::new("J", vec![Object::Integer(1)]));
            ops.push(Operation::new("j", vec![Object::Integer(1)]));
            ops.push(Operation::new(
                "w",
                vec![Object::Real(f64::from(stroke.width_pt.max(0.5)))],
            ));
            ops.push(Operation::new(
                "RG",
                vec![
                    Object::Real(f64::from(stroke.color.r) / 255.0),
                    Object::Real(f64::from(stroke.color.g) / 255.0),
                    Object::Real(f64::from(stroke.color.b) / 255.0),
                ],
            ));
            let first = stroke.points[0];
            ops.push(Operation::new(
                "m",
                vec![
                    Object::Real(f64::from(first.x)),
                    Object::Real(f64::from(h - first.y)),
                ],
            ));
            for p in stroke.points.iter().skip(1) {
                ops.push(Operation::new(
                    "l",
                    vec![Object::Real(f64::from(p.x)), Object::Real(f64::from(h - p.y))],
                ));
            }
            ops.push(Operation::new("S", vec![]));
            ops.push(Operation::new("Q", vec![]));
        }
        ops
    }
}

/// Generates a rich multi-page sample textbook PDF ("University Physics") with real text & outlines.
pub fn generate_sample_physics_pdf(output_path: &Path) -> Result<(), PdfError> {
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_regular_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let font_bold_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica-Bold",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_regular_id,
            "F2" => font_bold_id,
        }
    });

    let chapters = [
        (
            "Chapter 1: Kinematics and Vector Motion",
            vec![
                "1.1 Position, Velocity, and Acceleration Vectors",
                "In three dimensions, the position vector r(t) specifies a particle location.",
                "Instantaneous velocity is the time derivative v(t) = dr/dt.",
                "Projectile motion combines uniform horizontal velocity with constant gravity g.",
                "Key Equation: y(t) = y0 + v0y*t - 0.5*g*t^2.",
            ],
        ),
        (
            "Chapter 2: Newton Laws & Conservation of Momentum",
            vec![
                "2.1 Newton Second Law: Net Force F = dp/dt = m*a",
                "Work done by a variable force along path C equals integral F . dr.",
                "Mechanical energy E = K + U remains conserved in conservative fields.",
                "Impulse J equals change in linear momentum Delta p.",
                "Use the Pen or Highlighter tool to annotate these derivations directly!",
            ],
        ),
        (
            "Chapter 3: Electrostatics & Gauss Law",
            vec![
                "3.1 Electric Flux and Maxwell First Equation",
                "Electric flux Phi_E through a closed surface equals Q_enc / epsilon_0.",
                "Electric field outside a uniformly charged sphere behaves like a point charge.",
                "Potential difference Delta V = - integral E . dl.",
                "Try PDF Search (e.g. search 'Gauss' or 'velocity') in the left sidebar.",
            ],
        ),
    ];

    let mut page_ids = Vec::new();
    for (idx, (title, lines)) in chapters.iter().enumerate() {
        let mut ops = vec![
            // Header banner
            Operation::new("q", vec![]),
            Operation::new("rg", vec![0.10_f64.into(), 0.25_f64.into(), 0.45_f64.into()]),
            Operation::new(
                "re",
                vec![
                    0.0_f64.into(),
                    740.0_f64.into(),
                    595.0_f64.into(),
                    102.0_f64.into(),
                ],
            ),
            Operation::new("f", vec![]),
            Operation::new("Q", vec![]),
            // White title text
            Operation::new("BT", vec![]),
            Operation::new("rg", vec![1.0_f64.into(), 1.0_f64.into(), 1.0_f64.into()]),
            Operation::new("Tf", vec!["F2".into(), 18.0_f64.into()]),
            Operation::new("Td", vec![48.0_f64.into(), 785.0_f64.into()]),
            Operation::new(
                "Tj",
                vec![Object::String(
                    (*title).as_bytes().to_vec(),
                    StringFormat::Literal,
                )],
            ),
            Operation::new("ET", vec![]),
        ];

        // Body lines
        let mut y = 690.0_f64;
        for (line_idx, line) in lines.iter().enumerate() {
            let font = if line_idx == 0 { "F2" } else { "F1" };
            let size = if line_idx == 0 { 14.0_f64 } else { 11.5_f64 };
            ops.push(Operation::new("BT", vec![]));
            ops.push(Operation::new(
                "rg",
                vec![0.12_f64.into(), 0.13_f64.into(), 0.16_f64.into()],
            ));
            ops.push(Operation::new("Tf", vec![font.into(), size.into()]));
            ops.push(Operation::new("Td", vec![48.0_f64.into(), y.into()]));
            ops.push(Operation::new(
                "Tj",
                vec![Object::String((*line).as_bytes().to_vec(), StringFormat::Literal)],
            ));
            ops.push(Operation::new("ET", vec![]));
            y -= 28.0;
        }

        // Vector figure diagram box
        ops.push(Operation::new("q", vec![]));
        ops.push(Operation::new(
            "RG",
            vec![0.82_f64.into(), 0.20_f64.into(), 0.25_f64.into()],
        ));
        ops.push(Operation::new("w", vec![1.8_f64.into()]));
        ops.push(Operation::new("m", vec![80.0_f64.into(), 320.0_f64.into()]));
        ops.push(Operation::new(
            "c",
            vec![
                180.0_f64.into(),
                460.0_f64.into(),
                360.0_f64.into(),
                260.0_f64.into(),
                500.0_f64.into(),
                420.0_f64.into(),
            ],
        ));
        ops.push(Operation::new("S", vec![]));
        ops.push(Operation::new("Q", vec![]));

        // Page footer
        let footer = format!("University Physics - Page {}", idx + 1);
        ops.push(Operation::new("BT", vec![]));
        ops.push(Operation::new(
            "rg",
            vec![0.45_f64.into(), 0.45_f64.into(), 0.50_f64.into()],
        ));
        ops.push(Operation::new("Tf", vec!["F1".into(), 9.5_f64.into()]));
        ops.push(Operation::new("Td", vec![48.0_f64.into(), 40.0_f64.into()]));
        ops.push(Operation::new(
            "Tj",
            vec![Object::String(footer.into_bytes(), StringFormat::Literal)],
        ));
        ops.push(Operation::new("ET", vec![]));

        let content_bytes = Content { operations: ops }
            .encode()
            .map_err(|e| PdfError::Edit(e.to_string()))?;
        let content_id = doc.add_object(Stream::new(Dictionary::new(), content_bytes));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.0_f64.into(), 0.0_f64.into(), 595.0_f64.into(), 842.0_f64.into()],
            "Resources" => resources_id,
            "Contents" => content_id,
        });
        page_ids.push(page_id);
    }

    let kids: Vec<Object> = page_ids.iter().copied().map(Object::Reference).collect();
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Count" => kids.len() as i64,
            "Kids" => kids,
        }),
    );

    // Real PDF Outline tree
    let outline_root_id = doc.new_object_id();
    let item_ids: Vec<ObjectId> = (0..chapters.len()).map(|_| doc.new_object_id()).collect();
    for (i, (title, _)) in chapters.iter().enumerate() {
        let mut dict = dictionary! {
            "Title" => Object::String((*title).as_bytes().to_vec(), StringFormat::Literal),
            "Parent" => outline_root_id,
            "Dest" => vec![Object::Reference(page_ids[i]), Object::Name(b"Fit".to_vec())],
        };
        if i > 0 {
            dict.set("Prev", item_ids[i - 1]);
        }
        if i + 1 < item_ids.len() {
            dict.set("Next", item_ids[i + 1]);
        }
        doc.objects.insert(item_ids[i], Object::Dictionary(dict));
    }
    doc.objects.insert(
        outline_root_id,
        Object::Dictionary(dictionary! {
            "Type" => "Outlines",
            "First" => item_ids[0],
            "Last" => item_ids[item_ids.len() - 1],
            "Count" => item_ids.len() as i64,
        }),
    );

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
        "Outlines" => outline_root_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(output_path).map_err(|e| PdfError::Edit(e.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{PdfBackend, RenderRequest, Tile};
    use crate::hayro_backend::HayroPdfBackend;
    use crate::reading::ReadingColors;

    #[test]
    fn export_vector_capsules_shapes_and_highlighter_produce_valid_pdf() {
        let dir = std::env::temp_dir().join("minote_pdf_export_vec_test");
        let _ = std::fs::create_dir_all(&dir);
        let src = dir.join("src.pdf");
        generate_sample_physics_pdf(&src).expect("generate sample pdf");
        let out = dir.join("out.pdf");

        let caps: Vec<ExportCapsule> = (0..150)
            .map(|i| {
                let t = i as f32;
                ExportCapsule {
                    p0: PagePoint::new(60.0 + t, 100.0),
                    r0: 0.5 + t * 0.01,
                    p1: PagePoint::new(61.0 + t, 100.0),
                    r1: 0.6 + t * 0.01,
                }
            })
            .collect();
        let overlay = ExportPageOverlay {
            page_index: 0,
            is_blank_inserted: false,
            width_pt: 595.0,
            height_pt: 842.0,
            strokes: vec![
                ExportStroke {
                    points: vec![PagePoint::new(50.0, 300.0), PagePoint::new(300.0, 300.0)],
                    color: ColorRgba::YELLOW,
                    width_pt: 12.0,
                    is_highlighter: true,
                    capsules: Vec::new(),
                },
                ExportStroke {
                    points: Vec::new(),
                    color: ColorRgba::BLACK,
                    width_pt: 3.0,
                    is_highlighter: false,
                    capsules: caps,
                },
            ],
            highlights: Vec::new(),
            shapes: [
                ExportShapeKind::Line,
                ExportShapeKind::Arrow,
                ExportShapeKind::Rectangle,
                ExportShapeKind::Ellipse,
                ExportShapeKind::Triangle,
                ExportShapeKind::Diamond,
                ExportShapeKind::RoundedRectangle,
                ExportShapeKind::ElbowArrow,
                ExportShapeKind::CurvedArrow,
                ExportShapeKind::CoordSystem2D,
                ExportShapeKind::Grid,
            ]
            .into_iter()
            .map(|kind| ExportShape {
                kind,
                rect_pt: [100.0, 400.0, 300.0, 560.0],
                color: ColorRgba::BLUE,
                stroke_width_pt: 1.5,
                fill_color: None,
            })
            .collect(),
        };
        LopdfEditor::export_annotated_pdf(Some(&src), &[overlay], &out).expect("export");

        let reloaded = Document::load(&out).expect("reload exported pdf");
        let pages = reloaded.get_pages();
        let page_id = *pages.get(&1).expect("page 1");
        let content = reloaded.get_page_content(page_id);
        let text = String::from_utf8_lossy(&content);
        assert!(
            text.contains(" c\n") || text.contains(" c "),
            "cubic capsule ops expected"
        );
        assert!(
            text.contains("/GSMinoteHL gs"),
            "highlighter graphics state expected"
        );
        let (res, _) = reloaded.get_page_resources(page_id).expect("resources");
        let ext = res
            .and_then(|r| r.get(b"ExtGState").ok())
            .and_then(|o| o.as_dict().ok())
            .expect("ExtGState dict");
        assert!(ext.has(HIGHLIGHT_GS_NAME.as_bytes()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sample_pdf_open_render_tile_search_outline() {
        let dir = std::env::temp_dir().join("minote_pdf_test");
        let pdf_path = dir.join("physics_test.pdf");
        generate_sample_physics_pdf(&pdf_path).expect("generate sample pdf");

        let mut backend = HayroPdfBackend::new();
        let handle = backend
            .open(crate::backend::PdfSource::Path(pdf_path.clone()))
            .expect("open sample pdf");
        assert_eq!(backend.page_count(handle).unwrap(), 3);

        let outline = backend.outline(handle).unwrap();
        assert_eq!(outline.len(), 3);
        assert_eq!(outline[0].page_index, Some(0));

        let hits = backend.search(handle, "Gauss", false).unwrap();
        assert!(!hits.is_empty());
        assert_eq!(hits[0].page, 2);

        let full = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 1.5,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 1,
                    preview: false,
                },
            )
            .unwrap();
        assert!(full.width > 500 && full.height > 700);
        assert_eq!(full.rgba_premul.len(), (full.width * full.height * 4) as usize);

        let tile = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 2.0,
                    tile: Some(Tile {
                        x: 0,
                        y: 0,
                        width: 512,
                        height: 512,
                    }),
                    reading_colors: ReadingColors::default(),
                    revision_tag: 2,
                    preview: false,
                },
            )
            .unwrap();
        assert_eq!(tile.width, 512);
        assert_eq!(tile.height, 512);

        let out_annotated = dir.join("physics_annotated.pdf");
        LopdfEditor::export_annotated_pdf(
            Some(&pdf_path),
            &[ExportPageOverlay {
                page_index: 0,
                is_blank_inserted: false,
                width_pt: 595.0,
                height_pt: 842.0,
                strokes: vec![ExportStroke {
                    points: vec![PagePoint::new(100.0, 100.0), PagePoint::new(220.0, 140.0)],
                    color: ColorRgba::CRIMSON,
                    width_pt: 3.0,
                    is_highlighter: false,
                    capsules: Vec::new(),
                }],
                highlights: Vec::new(),
                shapes: vec![ExportShape {
                    kind: ExportShapeKind::CoordSystem2D,
                    rect_pt: [300.0, 200.0, 500.0, 380.0],
                    color: ColorRgba::CRIMSON,
                    stroke_width_pt: 1.5,
                    fill_color: None,
                }],
            }],
            &out_annotated,
        )
        .unwrap();
        assert!(out_annotated.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
