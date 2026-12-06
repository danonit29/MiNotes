use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};
use minote_core::{ColorRgba, PagePoint};

use crate::backend::{OutlineItem, PdfError};

#[derive(Clone, Debug)]
pub struct ExportStroke {
    pub points: Vec<PagePoint>,
    pub color: ColorRgba,
    pub width_pt: f32,
    pub is_highlighter: bool,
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

        for stroke in &ov.strokes {
            if stroke.points.len() < 2 {
                continue;
            }
            ops.push(Operation::new("q", vec![]));
            ops.push(Operation::new("J", vec![Object::Integer(1)]));
            ops.push(Operation::new("j", vec![Object::Integer(1)]));
            ops.push(Operation::new("w", vec![Object::Real(f64::from(stroke.width_pt.max(0.5)))]));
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
                vec![Object::Real(f64::from(first.x)), Object::Real(f64::from(h - first.y))],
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
                vec![0.0_f64.into(), 740.0_f64.into(), 595.0_f64.into(), 102.0_f64.into()],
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
                vec![Object::String((*title).as_bytes().to_vec(), StringFormat::Literal)],
            ),
            Operation::new("ET", vec![]),
        ];

        // Body lines
        let mut y = 690.0_f64;
        for (line_idx, line) in lines.iter().enumerate() {
            let font = if line_idx == 0 { "F2" } else { "F1" };
            let size = if line_idx == 0 { 14.0_f64 } else { 11.5_f64 };
            ops.push(Operation::new("BT", vec![]));
            ops.push(Operation::new("rg", vec![0.12_f64.into(), 0.13_f64.into(), 0.16_f64.into()]));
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
        ops.push(Operation::new("RG", vec![0.82_f64.into(), 0.20_f64.into(), 0.25_f64.into()]));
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
        ops.push(Operation::new("rg", vec![0.45_f64.into(), 0.45_f64.into(), 0.50_f64.into()]));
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
                }],
                highlights: Vec::new(),
            }],
            &out_annotated,
        )
        .unwrap();
        assert!(out_annotated.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
