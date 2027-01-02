pub mod sample_pdf;

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use lopdf::{Dictionary, Document, Object, ObjectId};

use crate::backend::{OutlineItem, PdfError};
use crate::export::pdf_export::{ExportPageOverlay, export_annotated_pdf_impl};

pub(crate) fn resolve_inherited_rotate(doc: &Document, page_id: ObjectId) -> i32 {
    let mut cursor = Some(page_id);
    for _ in 0..32 {
        let Some(id) = cursor else {
            break;
        };
        let Ok(dict) = doc.get_dictionary(id) else {
            break;
        };
        if let Ok(obj) = dict.get(b"Rotate")
            && let Ok(deg) = obj.as_i64()
        {
            return deg.rem_euclid(360) as i32;
        }
        cursor = dict.get(b"Parent").and_then(Object::as_reference).ok();
    }
    0
}

fn decode_pdf_text_string(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    String::from_utf8_lossy(bytes).to_string()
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
                    Object::String(bytes, _) => Some(decode_pdf_text_string(bytes)),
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
        let current = resolve_inherited_rotate(&doc, page_id);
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
        export_annotated_pdf_impl(source_pdf, overlays, output_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::{ColorRgba, PagePoint};

    use crate::backend::{PdfBackend, RenderRequest, Tile};
    use crate::export::pdf_export::{
        ExportCapsule, ExportShape, ExportShapeKind, ExportStroke, HIGHLIGHT_GS_NAME,
    };
    use crate::hayro::HayroPdfBackend;
    use crate::reading::ReadingColors;
    use super::sample_pdf::generate_sample_physics_pdf;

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
            pdf_page_index: Some(0),
            rotation_deg: 0,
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
                stroke_style: crate::export::ExportShapeStyle::Solid,
            })
            .collect(),
            images: Vec::new(),
        };
        LopdfEditor::export_annotated_pdf(Some(&src), &[overlay], &out).expect("export");

        let reloaded = Document::load(&out).expect("reload exported pdf");
        let pages = reloaded.get_pages();
        let page_id = *pages.get(&1).expect("page 1");
        let content = reloaded.get_page_content(page_id);
        let text = String::from_utf8_lossy(&content);
        assert!(text.contains(" c\n") || text.contains(" c "), "cubic capsule ops expected");
        assert!(text.contains("/GSMinoteHL gs"), "highlighter graphics state expected");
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
                    rotation_deg: 0,
                    target_full_px: None,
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
                pdf_page_index: Some(0),
                rotation_deg: 0,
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
                    stroke_style: crate::export::ExportShapeStyle::Solid,
                }],
                images: Vec::new(),
            }],
            &out_annotated,
        )
        .unwrap();
        assert!(out_annotated.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_inherited_rotate_walks_parent_tree() {
        let mut doc = Document::with_version("1.5");
        let root_pages_id = doc.new_object_id();
        let child_pages_id = doc.new_object_id();
        let inherited_page_id = doc.new_object_id();
        let overridden_page_id = doc.new_object_id();

        let mut root_pages = Dictionary::new();
        root_pages.set("Type", "Pages");
        root_pages.set("Rotate", Object::Integer(270));
        root_pages.set("Kids", vec![Object::Reference(child_pages_id)]);
        root_pages.set("Count", Object::Integer(2));
        doc.objects.insert(root_pages_id, Object::Dictionary(root_pages));

        let mut child_pages = Dictionary::new();
        child_pages.set("Type", "Pages");
        child_pages.set("Parent", root_pages_id);
        child_pages.set(
            "Kids",
            vec![
                Object::Reference(inherited_page_id),
                Object::Reference(overridden_page_id),
            ],
        );
        child_pages.set("Count", Object::Integer(2));
        doc.objects.insert(child_pages_id, Object::Dictionary(child_pages));

        let mut inherited_page = Dictionary::new();
        inherited_page.set("Type", "Page");
        inherited_page.set("Parent", child_pages_id);
        doc.objects.insert(inherited_page_id, Object::Dictionary(inherited_page));

        let mut overridden_page = Dictionary::new();
        overridden_page.set("Type", "Page");
        overridden_page.set("Parent", child_pages_id);
        overridden_page.set("Rotate", Object::Integer(-90));
        doc.objects.insert(overridden_page_id, Object::Dictionary(overridden_page));

        assert_eq!(resolve_inherited_rotate(&doc, inherited_page_id), 270);
        assert_eq!(resolve_inherited_rotate(&doc, overridden_page_id), 270);

        if let Ok(Object::Dictionary(d)) = doc.get_object_mut(overridden_page_id) {
            d.set("Rotate", Object::Integer(450));
        }
        assert_eq!(resolve_inherited_rotate(&doc, overridden_page_id), 90);
    }
}
