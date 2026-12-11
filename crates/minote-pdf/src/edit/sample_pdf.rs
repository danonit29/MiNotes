//! Generates the bundled sample textbook PDF ("University Physics") with real text & outlines.

use std::path::Path;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};

use crate::backend::PdfError;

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
