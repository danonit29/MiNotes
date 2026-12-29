//! Vector PDF export for variable-width ink capsules, translucent multiply highlighters and shapes.

use std::path::Path;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use minote_core::{ColorRgba, PagePoint};

use crate::backend::PdfError;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportShapeStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

#[derive(Clone, Debug)]
pub struct ExportShape {
    pub kind: ExportShapeKind,
    pub rect_pt: [f32; 4],
    pub color: ColorRgba,
    pub stroke_width_pt: f32,
    pub fill_color: Option<ColorRgba>,
    pub stroke_style: ExportShapeStyle,
}

#[derive(Clone, Debug)]
pub struct ExportAnnotationRect {
    pub rect_pt: [f32; 4],
    pub color: ColorRgba,
    pub text: Option<String>,
}

/// Rasterized or cropped image overlay for PDF export (straight RGBA8 pixels).
#[derive(Clone, Debug)]
pub struct ExportImage {
    pub rect_pt: [f32; 4],
    pub rotation_rad: f32,
    pub width_px: u32,
    pub height_px: u32,
    pub rgba8: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct ExportPageOverlay {
    pub page_index: usize,
    pub is_blank_inserted: bool,
    /// Original 0-based page index inside `source_pdf` (when exporting a PDF-backed document).
    pub pdf_page_index: Option<u32>,
    /// Additional page rotation in degrees (CW) from `PageBackground::PdfPage`.
    pub rotation_deg: i32,
    pub width_pt: f32,
    pub height_pt: f32,
    pub strokes: Vec<ExportStroke>,
    pub highlights: Vec<ExportAnnotationRect>,
    pub shapes: Vec<ExportShape>,
    pub images: Vec<ExportImage>,
}

pub(crate) const HIGHLIGHT_GS_NAME: &str = "GSMinoteHL";

fn real(v: f32) -> Object {
    Object::Real(f64::from(v))
}

/// Affine transform from visual top-left page coords `(x, y)` to PDF user space `(X, Y)`:
/// `X = a * x + c * y + e`, `Y = b * x + d * y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PageTransform {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl PageTransform {
    #[inline]
    pub(crate) fn apply(self, x: f32, y: f32) -> (f32, f32) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }
}

/// Maps visual page coordinates (origin top-left, `+x` right, `+y` down) into PDF user space,
/// honoring the effective `/CropBox`/`/MediaBox` origin and PDF `/Rotate` (clockwise degrees).
pub(crate) fn page_vis_to_pdf_user_space(page_box: [f32; 4], rotate_deg: i32) -> PageTransform {
    let bx0 = page_box[0].min(page_box[2]);
    let by0 = page_box[1].min(page_box[3]);
    let bx1 = page_box[0].max(page_box[2]);
    let by1 = page_box[1].max(page_box[3]);
    match rotate_deg.rem_euclid(360) {
        90 => PageTransform {
            a: 0.0,
            b: 1.0,
            c: 1.0,
            d: 0.0,
            e: bx0,
            f: by0,
        },
        180 => PageTransform {
            a: -1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: bx1,
            f: by0,
        },
        270 => PageTransform {
            a: 0.0,
            b: -1.0,
            c: -1.0,
            d: 0.0,
            e: bx1,
            f: by1,
        },
        _ => PageTransform {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: -1.0,
            e: bx0,
            f: by1,
        },
    }
}

fn resolve_page_box(
    doc: &Document,
    page_id: ObjectId,
    fallback_w: f32,
    fallback_h: f32,
) -> [f32; 4] {
    fn as_f32(obj: &Object) -> Option<f32> {
        match obj {
            Object::Real(v) => Some(*v as f32),
            Object::Integer(v) => Some(*v as f32),
            _ => None,
        }
    }
    fn parse_box(doc: &Document, obj: &Object) -> Option<[f32; 4]> {
        let arr = match obj {
            Object::Array(a) => a.as_slice(),
            Object::Reference(id) => doc.get_object(*id).ok()?.as_array().ok()?.as_slice(),
            _ => return None,
        };
        if arr.len() < 4 {
            return None;
        }
        Some([
            as_f32(&arr[0])?,
            as_f32(&arr[1])?,
            as_f32(&arr[2])?,
            as_f32(&arr[3])?,
        ])
    }
    fn find_inherited_box(doc: &Document, page_id: ObjectId, key: &[u8]) -> Option<[f32; 4]> {
        let mut cursor = Some(page_id);
        for _ in 0..32 {
            let id = cursor?;
            let dict = doc.get_dictionary(id).ok()?;
            if let Ok(obj) = dict.get(key)
                && let Some(b) = parse_box(doc, obj)
            {
                return Some(b);
            }
            cursor = dict.get(b"Parent").and_then(Object::as_reference).ok();
        }
        None
    }

    find_inherited_box(doc, page_id, b"CropBox")
        .or_else(|| find_inherited_box(doc, page_id, b"MediaBox"))
        .unwrap_or([0.0, 0.0, fallback_w.max(16.0), fallback_h.max(16.0)])
}

/// Path emitter that takes visual page coordinates (origin top-left) and transforms into PDF space.
struct PdfPath<'a> {
    ops: &'a mut Vec<Operation>,
    xf: PageTransform,
}

impl PdfPath<'_> {
    fn m(&mut self, x: f32, y: f32) {
        let (px, py) = self.xf.apply(x, y);
        self.ops.push(Operation::new("m", vec![real(px), real(py)]));
    }

    fn l(&mut self, x: f32, y: f32) {
        let (px, py) = self.xf.apply(x, y);
        self.ops.push(Operation::new("l", vec![real(px), real(py)]));
    }

    fn c(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32) {
        let (px1, py1) = self.xf.apply(x1, y1);
        let (px2, py2) = self.xf.apply(x2, y2);
        let (px3, py3) = self.xf.apply(x3, y3);
        self.ops.push(Operation::new(
            "c",
            vec![
                real(px1),
                real(py1),
                real(px2),
                real(py2),
                real(px3),
                real(py3),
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
        self.c(p0nx - ux * k0, p0ny - uy * k0, p0px - ux * k0, p0py - uy * k0, p0px, p0py);
        self.l(p1px, p1py);
        self.c(p1px + ux * k1, p1py + uy * k1, p1nx + ux * k1, p1ny + uy * k1, p1nx, p1ny);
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

fn append_shape_ops(ops: &mut Vec<Operation>, shape: &ExportShape, xf: PageTransform) {
    let [ax, ay, bx, by] = shape.rect_pt;
    let (x0, x1) = (ax.min(bx), ax.max(bx));
    let (y0, y1) = (ay.min(by), ay.max(by));
    ops.push(Operation::new("q", vec![]));
    ops.push(Operation::new("J", vec![Object::Integer(1)]));
    ops.push(Operation::new("j", vec![Object::Integer(1)]));
    ops.push(Operation::new("w", vec![real(shape.stroke_width_pt.max(0.5))]));
    match shape.stroke_style {
        ExportShapeStyle::Solid => {}
        ExportShapeStyle::Dashed => {
            let w = shape.stroke_width_pt.max(0.5);
            ops.push(Operation::new(
                "d",
                vec![Object::Array(vec![real(w * 3.2), real(w * 2.2)]), real(0.0)],
            ));
        }
        ExportShapeStyle::Dotted => {
            let w = shape.stroke_width_pt.max(0.5);
            ops.push(Operation::new(
                "d",
                vec![Object::Array(vec![real(0.5), real(w * 2.1)]), real(0.0)],
            ));
        }
    }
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
        let mut p = PdfPath { ops, xf };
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

/// Registers `/GSMinoteHL` and image XObjects in the page resources without touching other pages.
fn ensure_page_resources(
    doc: &mut Document,
    page_id: ObjectId,
    gs_id: ObjectId,
    xobjects: &[(String, ObjectId)],
) {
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
    if !xobjects.is_empty() {
        let mut xobj_dict = resources
            .get(b"XObject")
            .ok()
            .and_then(|o| resolve_dict(doc, o))
            .unwrap_or_default();
        for (name, id) in xobjects {
            xobj_dict.set(name.as_bytes(), Object::Reference(*id));
        }
        resources.set("XObject", Object::Dictionary(xobj_dict));
    }
    if let Ok(page_dict) = doc.get_dictionary_mut(page_id) {
        page_dict.set("Resources", Object::Dictionary(resources));
    }
}

struct PreparedImage {
    name: String,
    id: ObjectId,
    rect_pt: [f32; 4],
    rotation_rad: f32,
}

fn prepare_page_images(doc: &mut Document, images: &[ExportImage]) -> Vec<PreparedImage> {
    let mut out = Vec::new();
    for (idx, img) in images.iter().enumerate() {
        let expected_len = (img.width_px as usize)
            .saturating_mul(img.height_px as usize)
            .saturating_mul(4);
        if img.width_px == 0 || img.height_px == 0 || img.rgba8.len() != expected_len {
            continue;
        }
        let px_count = (img.width_px as usize) * (img.height_px as usize);
        let mut rgb = Vec::with_capacity(px_count * 3);
        let mut alpha = Vec::with_capacity(px_count);
        let mut has_alpha = false;
        for px in img.rgba8.as_chunks::<4>().0 {
            rgb.extend_from_slice(&px[0..3]);
            alpha.push(px[3]);
            if px[3] < 255 {
                has_alpha = true;
            }
        }
        let smask_id = if has_alpha {
            let smask_dict = dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => i64::from(img.width_px),
                "Height" => i64::from(img.height_px),
                "ColorSpace" => "DeviceGray",
                "BitsPerComponent" => 8_i64,
            };
            let mut smask_stream = Stream::new(smask_dict, alpha);
            let _ = smask_stream.compress();
            Some(doc.add_object(smask_stream))
        } else {
            None
        };
        let mut img_dict = dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => i64::from(img.width_px),
            "Height" => i64::from(img.height_px),
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8_i64,
        };
        if let Some(sm_id) = smask_id {
            img_dict.set("SMask", sm_id);
        }
        let mut img_stream = Stream::new(img_dict, rgb);
        let _ = img_stream.compress();
        let img_id = doc.add_object(img_stream);
        out.push(PreparedImage {
            name: format!("ImMinote{idx}"),
            id: img_id,
            rect_pt: img.rect_pt,
            rotation_rad: img.rotation_rad,
        });
    }
    out
}

fn create_blank_pdf_page(
    doc: &mut Document,
    pages_id: ObjectId,
    hl_gs_id: ObjectId,
    ov: &ExportPageOverlay,
) -> Result<ObjectId, PdfError> {
    let page_images = prepare_page_images(doc, &ov.images);
    let page_id = doc.new_object_id();
    let mut page_dict = Dictionary::new();
    page_dict.set("Type", "Page");
    page_dict.set("Parent", pages_id);
    page_dict.set(
        "MediaBox",
        vec![
            Object::Real(0.0),
            Object::Real(0.0),
            Object::Real(f64::from(ov.width_pt.max(16.0))),
            Object::Real(f64::from(ov.height_pt.max(16.0))),
        ],
    );
    let mut resources = dictionary! {
        "ExtGState" => dictionary! { HIGHLIGHT_GS_NAME => hl_gs_id },
    };
    if !page_images.is_empty() {
        let mut xobj_dict = Dictionary::new();
        for img in &page_images {
            xobj_dict.set(img.name.as_bytes(), Object::Reference(img.id));
        }
        resources.set("XObject", Object::Dictionary(xobj_dict));
    }
    page_dict.set("Resources", resources);
    let page_box = [0.0, 0.0, ov.width_pt.max(16.0), ov.height_pt.max(16.0)];
    let xf = page_vis_to_pdf_user_space(page_box, 0);
    let ops = build_overlay_ops(ov, &page_images, xf);
    let content = Content { operations: ops };
    let encoded = content.encode().map_err(|e| PdfError::Edit(e.to_string()))?;
    let content_id = doc.add_object(Stream::new(Dictionary::new(), encoded));
    page_dict.set("Contents", content_id);
    doc.objects.insert(page_id, Object::Dictionary(page_dict));
    Ok(page_id)
}

fn attach_overlay_to_existing_page(
    doc: &mut Document,
    page_id: ObjectId,
    hl_gs_id: ObjectId,
    ov: &ExportPageOverlay,
) -> Result<(), PdfError> {
    let page_images = prepare_page_images(doc, &ov.images);
    let page_box = resolve_page_box(doc, page_id, ov.width_pt, ov.height_pt);
    let pdf_rotate = crate::edit::resolve_inherited_rotate(doc, page_id);
    let effective_rotate = (pdf_rotate + ov.rotation_deg).rem_euclid(360);
    if ov.rotation_deg.rem_euclid(360) != 0
        && let Ok(dict) = doc.get_dictionary_mut(page_id)
    {
        dict.set("Rotate", Object::Integer(i64::from(effective_rotate)));
    }
    let xf = page_vis_to_pdf_user_space(page_box, effective_rotate);
    let ops = build_overlay_ops(ov, &page_images, xf);
    if ops.is_empty() {
        return Ok(());
    }
    let xobjs: Vec<(String, ObjectId)> =
        page_images.iter().map(|i| (i.name.clone(), i.id)).collect();
    ensure_page_resources(doc, page_id, hl_gs_id, &xobjs);
    doc.add_to_page_content(page_id, Content { operations: ops })
        .map_err(|e| PdfError::Edit(e.to_string()))?;
    Ok(())
}

pub(crate) fn export_annotated_pdf_impl(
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
            kids.push(Object::Reference(create_blank_pdf_page(
                &mut doc, pages_id, hl_gs_id, ov,
            )?));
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
        let mut seen_pdf_pages = std::collections::HashSet::new();
        let has_structural = overlays.iter().any(|ov| ov.is_blank_inserted)
            || overlays.iter().any(|ov| {
                let idx = ov.pdf_page_index.unwrap_or(ov.page_index as u32);
                !seen_pdf_pages.insert(idx)
            });

        if !has_structural {
            for ov in overlays {
                let page_num = ov.pdf_page_index.unwrap_or(ov.page_index as u32) + 1;
                if let Some(&page_id) = pages.get(&page_num) {
                    attach_overlay_to_existing_page(&mut doc, page_id, hl_gs_id, ov)?;
                }
            }
        } else {
            let root_id = doc
                .trailer
                .get(b"Root")
                .and_then(Object::as_reference)
                .map_err(|e| PdfError::Edit(e.to_string()))?;
            let pages_id = doc
                .get_dictionary(root_id)
                .and_then(|d| d.get(b"Pages"))
                .and_then(Object::as_reference)
                .map_err(|e| PdfError::Edit(e.to_string()))?;

            let mut used_source = std::collections::HashSet::new();
            let mut new_kids: Vec<Object> = Vec::with_capacity(overlays.len());
            for ov in overlays {
                if ov.is_blank_inserted {
                    let blank_id = create_blank_pdf_page(&mut doc, pages_id, hl_gs_id, ov)?;
                    new_kids.push(Object::Reference(blank_id));
                    continue;
                }
                let page_num = ov.pdf_page_index.unwrap_or(ov.page_index as u32) + 1;
                let Some(&src_page_id) = pages.get(&page_num) else {
                    continue;
                };
                let target_page_id = if used_source.insert(src_page_id) {
                    if let Ok(d) = doc.get_dictionary_mut(src_page_id) {
                        d.set("Parent", Object::Reference(pages_id));
                    }
                    src_page_id
                } else {
                    let mut cloned = doc
                        .get_dictionary(src_page_id)
                        .map_err(|e| PdfError::Edit(e.to_string()))?
                        .clone();
                    cloned.set("Parent", Object::Reference(pages_id));
                    doc.add_object(Object::Dictionary(cloned))
                };
                attach_overlay_to_existing_page(&mut doc, target_page_id, hl_gs_id, ov)?;
                new_kids.push(Object::Reference(target_page_id));
            }
            if let Ok(pages_dict) = doc.get_dictionary_mut(pages_id) {
                pages_dict.set("Count", new_kids.len() as i64);
                pages_dict.set("Kids", new_kids);
            }
        }
    }

    doc.save(output_path).map_err(|e| PdfError::Edit(e.to_string()))?;
    Ok(())
}

fn append_image_ops(ops: &mut Vec<Operation>, img: &PreparedImage, xf: PageTransform) {
    let x_min = img.rect_pt[0].min(img.rect_pt[2]);
    let x_max = img.rect_pt[0].max(img.rect_pt[2]);
    let y_min = img.rect_pt[1].min(img.rect_pt[3]);
    let y_max = img.rect_pt[1].max(img.rect_pt[3]);
    let w = (x_max - x_min).max(1.0);
    let h_box = (y_max - y_min).max(1.0);
    let cx = (x_min + x_max) * 0.5;
    let cy = (y_min + y_max) * 0.5;
    let (ca, sa) = (img.rotation_rad.cos(), img.rotation_rad.sin());
    // Image unit square in visual Y-down space: +u = right, +v = up (-y).
    let iu_x = ca * w;
    let iu_y = sa * w;
    let iv_x = sa * h_box;
    let iv_y = -ca * h_box;
    let it_x = cx - 0.5 * (iu_x + iv_x);
    let it_y = cy - 0.5 * (iu_y + iv_y);
    // Compose M_vis_to_pdf * M_img_to_vis once so /Rotate is never double-applied.
    let a = xf.a * iu_x + xf.c * iu_y;
    let b = xf.b * iu_x + xf.d * iu_y;
    let c = xf.a * iv_x + xf.c * iv_y;
    let d = xf.b * iv_x + xf.d * iv_y;
    let (e, f) = xf.apply(it_x, it_y);
    ops.push(Operation::new("q", vec![]));
    ops.push(Operation::new(
        "cm",
        vec![real(a), real(b), real(c), real(d), real(e), real(f)],
    ));
    ops.push(Operation::new("Do", vec![Object::Name(img.name.as_bytes().to_vec())]));
    ops.push(Operation::new("Q", vec![]));
}

fn build_overlay_ops(
    ov: &ExportPageOverlay,
    page_images: &[PreparedImage],
    xf: PageTransform,
) -> Vec<Operation> {
    let mut ops = Vec::new();

    for hl in &ov.highlights {
        let [x0, y0, x1, y1] = hl.rect_pt;
        ops.push(Operation::new("q", vec![]));
        ops.push(Operation::new(
            "gs",
            vec![Object::Name(HIGHLIGHT_GS_NAME.as_bytes().to_vec())],
        ));
        ops.push(color_op("rg", hl.color));
        {
            let mut p = PdfPath { ops: &mut ops, xf };
            p.m(x0, y0);
            p.l(x1, y0);
            p.l(x1, y1);
            p.l(x0, y1);
            p.close();
        }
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
            let mut p = PdfPath { ops: &mut ops, xf };
            p.m(stroke.points[0].x, stroke.points[0].y);
            for pt in stroke.points.iter().skip(1) {
                p.l(pt.x, pt.y);
            }
        }
        ops.push(Operation::new("S", vec![]));
        ops.push(Operation::new("Q", vec![]));
    }

    for img in page_images {
        append_image_ops(&mut ops, img, xf);
    }

    for shape in &ov.shapes {
        append_shape_ops(&mut ops, shape, xf);
    }

    for stroke in ov.strokes.iter().filter(|s| !s.is_highlighter) {
        if !stroke.capsules.is_empty() {
            ops.push(Operation::new("q", vec![]));
            ops.push(color_op("rg", stroke.color));
            for batch in stroke.capsules.chunks(64) {
                {
                    let mut p = PdfPath { ops: &mut ops, xf };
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
        ops.push(Operation::new("w", vec![real(stroke.width_pt.max(0.5))]));
        ops.push(color_op("RG", stroke.color));
        {
            let mut p = PdfPath { ops: &mut ops, xf };
            p.m(stroke.points[0].x, stroke.points[0].y);
            for pt in stroke.points.iter().skip(1) {
                p.l(pt.x, pt.y);
            }
        }
        ops.push(Operation::new("S", vec![]));
        ops.push(Operation::new("Q", vec![]));
    }
    ops
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_rgba_image_with_smask_xobject() {
        let dir = std::env::temp_dir().join(format!(
            "minote_pdf_img_export_{}",
            minote_core::ObjectId::new().0
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let out_pdf = dir.join("with_image.pdf");
        let overlay = ExportPageOverlay {
            page_index: 0,
            is_blank_inserted: true,
            pdf_page_index: None,
            rotation_deg: 0,
            width_pt: 595.0,
            height_pt: 842.0,
            strokes: Vec::new(),
            highlights: Vec::new(),
            shapes: Vec::new(),
            images: vec![ExportImage {
                rect_pt: [50.0, 100.0, 250.0, 200.0],
                rotation_rad: 0.25,
                width_px: 2,
                height_px: 2,
                rgba8: vec![
                    211, 50, 64, 255, // opaque red
                    0, 0, 0, 0, // transparent
                    30, 144, 255, 180, // semi-transparent blue
                    255, 255, 255, 255,
                ],
            }],
        };

        export_annotated_pdf_impl(None, &[overlay], &out_pdf).unwrap();
        let loaded = Document::load(&out_pdf).unwrap();
        let pages = loaded.get_pages();
        let page_id = pages.get(&1).copied().unwrap();
        let res = loaded
            .get_dictionary(page_id)
            .unwrap()
            .get(b"Resources")
            .unwrap()
            .as_dict()
            .unwrap();
        let xobjs = res.get(b"XObject").unwrap().as_dict().unwrap();
        assert!(xobjs.get(b"ImMinote0").is_ok());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preserves_page_alignment_when_blank_page_inserted_in_pdf() {
        let dir = std::env::temp_dir().join(format!(
            "minote_pdf_blank_insert_{}",
            minote_core::ObjectId::new().0
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let src_pdf = dir.join("src.pdf");
        let out_pdf = dir.join("out.pdf");

        // Build a 2-page source PDF.
        let src_overlays = vec![
            ExportPageOverlay {
                page_index: 0,
                is_blank_inserted: true,
                pdf_page_index: None,
                width_pt: 595.0,
                height_pt: 842.0,
                ..Default::default()
            },
            ExportPageOverlay {
                page_index: 1,
                is_blank_inserted: true,
                pdf_page_index: None,
                width_pt: 595.0,
                height_pt: 842.0,
                ..Default::default()
            },
        ];
        export_annotated_pdf_impl(None, &src_overlays, &src_pdf).unwrap();

        // Insert a blank page between original page 0 and page 1, annotate original page 1.
        let mixed = vec![
            ExportPageOverlay {
                page_index: 0,
                is_blank_inserted: false,
                pdf_page_index: Some(0),
                width_pt: 595.0,
                height_pt: 842.0,
                ..Default::default()
            },
            ExportPageOverlay {
                page_index: 1,
                is_blank_inserted: true,
                pdf_page_index: None,
                width_pt: 595.0,
                height_pt: 842.0,
                ..Default::default()
            },
            ExportPageOverlay {
                page_index: 2,
                is_blank_inserted: false,
                pdf_page_index: Some(1),
                width_pt: 595.0,
                height_pt: 842.0,
                strokes: vec![ExportStroke {
                    points: vec![PagePoint::new(10.0, 10.0), PagePoint::new(100.0, 100.0)],
                    color: ColorRgba::CRIMSON,
                    width_pt: 3.0,
                    is_highlighter: false,
                    capsules: Vec::new(),
                }],
                ..Default::default()
            },
        ];

        export_annotated_pdf_impl(Some(&src_pdf), &mixed, &out_pdf).unwrap();
        let reloaded = Document::load(&out_pdf).unwrap();
        let pages = reloaded.get_pages();
        assert_eq!(pages.len(), 3);
        let p2_content = reloaded.get_page_content(*pages.get(&2).unwrap());
        let p3_content = reloaded.get_page_content(*pages.get(&3).unwrap());
        let p2_text = String::from_utf8_lossy(&p2_content);
        let p3_text = String::from_utf8_lossy(&p3_content);
        assert!(
            p2_text.trim().is_empty(),
            "inserted blank page should remain clean, got: {p2_text:?}"
        );
        assert!(
            p3_text.contains(" l\n") && p3_text.contains("\nS\n"),
            "annotation should land on page 3 (original page 1), got: {p3_text:?}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn page_vis_to_pdf_user_space_handles_all_rotations_and_nonzero_mediabox() {
        // Non-zero origin MediaBox [10, 20, 210, 420] => width = 200, height = 400.
        let b = [10.0_f32, 20.0, 210.0, 420.0];

        let xf0 = page_vis_to_pdf_user_space(b, 0);
        assert_eq!(xf0.apply(0.0, 0.0), (10.0, 420.0));
        assert_eq!(xf0.apply(200.0, 400.0), (210.0, 20.0));

        let xf90 = page_vis_to_pdf_user_space(b, 90);
        assert_eq!(xf90.apply(0.0, 0.0), (10.0, 20.0));
        assert_eq!(xf90.apply(400.0, 0.0), (10.0, 420.0));
        assert_eq!(xf90.apply(0.0, 200.0), (210.0, 20.0));
        assert_eq!(xf90.apply(400.0, 200.0), (210.0, 420.0));

        let xf180 = page_vis_to_pdf_user_space(b, 180);
        assert_eq!(xf180.apply(0.0, 0.0), (210.0, 20.0));
        assert_eq!(xf180.apply(200.0, 0.0), (10.0, 20.0));
        assert_eq!(xf180.apply(0.0, 400.0), (210.0, 420.0));
        assert_eq!(xf180.apply(200.0, 400.0), (10.0, 420.0));

        let xf270 = page_vis_to_pdf_user_space(b, 270);
        assert_eq!(xf270.apply(0.0, 0.0), (210.0, 420.0));
        assert_eq!(xf270.apply(400.0, 0.0), (210.0, 20.0));
        assert_eq!(xf270.apply(0.0, 200.0), (10.0, 420.0));
        assert_eq!(xf270.apply(400.0, 200.0), (10.0, 20.0));

        // Negative angle normalizes properly (-90 == 270).
        assert_eq!(page_vis_to_pdf_user_space(b, -90), xf270);
    }

    #[test]
    fn append_image_ops_applies_single_rotation_transform() {
        let img = PreparedImage {
            name: "Im0".to_string(),
            id: (1, 0),
            rect_pt: [0.0, 0.0, 100.0, 50.0],
            rotation_rad: 0.0,
        };
        let b = [10.0_f32, 20.0, 210.0, 420.0];
        let xf90 = page_vis_to_pdf_user_space(b, 90);
        let mut ops = Vec::new();
        append_image_ops(&mut ops, &img, xf90);
        let cm = ops
            .iter()
            .find(|op| op.operator == "cm")
            .expect("cm op");
        let vals: Vec<f32> = cm
            .operands
            .iter()
            .map(|o| o.as_float().unwrap())
            .collect();
        // Image +u = (0, 100), +v = (-50, 0), origin (0, 1) -> visual (0, 0) -> PDF (10, 20).
        assert_eq!(vals, vec![0.0, 100.0, -50.0, 0.0, 60.0, 20.0]);
    }
}
