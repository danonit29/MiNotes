use std::path::PathBuf;
use std::sync::Mutex;

use minote_app::export::pdf_builder::build_pdf_export_plan;
use minote_app::{MiNoteApp, PenInputPacket};
use minote_core::{
    PenBackendMode, PenEvent, PenInputProvider, PenSample, PlatformCapabilities, PointerKind,
    ScreenPoint,
};
use minote_engine::NoteDocument;

struct FakePenProvider {
    events: Mutex<Vec<PenEvent>>,
}

impl FakePenProvider {
    fn with_events(events: Vec<PenEvent>) -> Self {
        Self {
            events: Mutex::new(events),
        }
    }
}

impl PenInputProvider for FakePenProvider {
    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities {
            windows_ink_available: true,
            wintab_driver_detected: false,
        }
    }

    fn drain_events(&self, out: &mut Vec<PenEvent>) {
        let mut guard = self.events.lock().expect("lock fake pen");
        out.extend(guard.drain(..));
    }

    fn set_backend_mode(&self, _mode: PenBackendMode) {}
    fn set_canvas_bounds(&self, _x: f32, _y: f32, _w: f32, _h: f32) {}
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("minote_app_test_{name}_{}", uuid::Uuid::new_v4()));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

#[test]
fn headless_app_creates_notebook_draws_stroke_undoes_and_redoes() {
    let dir = temp_dir("ink_undo");
    let mut app = MiNoteApp::new(dir.clone()).expect("init headless app");
    app.resize_canvas(800.0, 600.0);

    let created = app.dispatch_command_json(Some(r#"{"cmd":"create_new","kind":"notebook"}"#), false);
    assert!(created.contains("\"active_doc_id\""), "expected snapshot json");
    app.resize_canvas(800.0, 600.0);

    let batch = [
        PenInputPacket {
            kind_code: 0,
            pointer_kind: 1,
            x: 200.0,
            y: 200.0,
            pressure: 0.4,
            tilt_x: 0.0,
            tilt_y: 0.0,
            hover: false,
            barrel: false,
            eraser: false,
            timestamp_us: 10_000,
        },
        PenInputPacket {
            kind_code: 1,
            pointer_kind: 1,
            x: 260.0,
            y: 220.0,
            pressure: 0.7,
            tilt_x: 0.1,
            tilt_y: 0.0,
            hover: false,
            barrel: false,
            eraser: false,
            timestamp_us: 18_000,
        },
        PenInputPacket {
            kind_code: 2,
            pointer_kind: 1,
            x: 320.0,
            y: 240.0,
            pressure: 0.5,
            tilt_x: 0.0,
            tilt_y: 0.0,
            hover: false,
            barrel: false,
            eraser: false,
            timestamp_us: 26_000,
        },
    ];
    app.apply_pen_batch(&batch);

    let hud_after_draw: serde_json::Value =
        serde_json::from_str(&app.hud_json()).expect("hud json");
    assert_eq!(hud_after_draw["can_undo"], serde_json::json!(true));
    assert_eq!(hud_after_draw["can_redo"], serde_json::json!(false));

    app.dispatch_command_json(Some(r#"{"cmd":"undo"}"#), false);
    let hud_after_undo: serde_json::Value =
        serde_json::from_str(&app.hud_json()).expect("hud json");
    assert_eq!(hud_after_undo["can_undo"], serde_json::json!(false));
    assert_eq!(hud_after_undo["can_redo"], serde_json::json!(true));

    app.dispatch_command_json(Some(r#"{"cmd":"redo"}"#), false);
    let hud_after_redo: serde_json::Value =
        serde_json::from_str(&app.hud_json()).expect("hud json");
    assert_eq!(hud_after_redo["can_undo"], serde_json::json!(true));

    app.save_all_open();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fake_pen_provider_drains_through_app_without_ffi() {
    let dir = temp_dir("pen_provider");
    let mut app = MiNoteApp::new(dir.clone()).expect("init app");
    app.dispatch_command_json(Some(r#"{"cmd":"create_new","kind":"whiteboard"}"#), false);
    app.resize_canvas(800.0, 600.0);

    let events = vec![
        PenEvent::Down(PenSample {
            pos: ScreenPoint { x: 200.0, y: 200.0 },
            pressure: 0.6,
            kind: PointerKind::Pen,
            timestamp_us: 100_000,
            ..Default::default()
        }),
        PenEvent::Move(PenSample {
            pos: ScreenPoint { x: 250.0, y: 230.0 },
            pressure: 0.7,
            kind: PointerKind::Pen,
            timestamp_us: 108_000,
            ..Default::default()
        }),
        PenEvent::Up(PenSample {
            pos: ScreenPoint { x: 300.0, y: 260.0 },
            pressure: 0.5,
            kind: PointerKind::Pen,
            timestamp_us: 116_000,
            ..Default::default()
        }),
    ];
    app.attach_pen_provider(Box::new(FakePenProvider::with_events(events)));

    let mask = app.poll_hw_pen();
    assert_ne!(mask & 4, 0, "expected committed stroke bit");
    let hud: serde_json::Value = serde_json::from_str(&app.hud_json()).expect("hud json");
    assert_eq!(hud["can_undo"], serde_json::json!(true));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pdf_builder_produces_paginated_text_and_whiteboard_overlays() {
    let dir = temp_dir("pdf_builder");
    let mut text_doc = NoteDocument::new_text_document("Text Note".to_string(), None);
    text_doc.text_body = (0..45)
        .map(|i| format!("Line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let (src, overlays) = build_pdf_export_plan(&text_doc, &dir);
    assert!(src.is_none());
    assert_eq!(overlays.len(), 2);

    let wb_doc = NoteDocument::new_whiteboard("WB".to_string(), None);
    let (src_wb, overlays_wb) = build_pdf_export_plan(&wb_doc, &dir);
    assert!(src_wb.is_none());
    assert_eq!(overlays_wb.len(), 1);
    assert!(overlays_wb[0].is_blank_inserted);

    let _ = std::fs::remove_dir_all(&dir);
}
