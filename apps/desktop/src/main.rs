#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_controller;
mod bootstrap;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use raw_window_handle::HasWindowHandle;
use slint::{ComponentHandle, SharedString, Timer, TimerMode};

use minote_core::{PenBackendMode, PenSample, PointerKind, ScreenPoint, ThemeMode};
use minote_platform::attach_pen_hook;

use crate::app_controller::{AppController, SharedApp};

mod slint_ui {
    #![allow(clippy::todo)]
    slint::include_modules!();
}
pub use slint_ui::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let workspace = bootstrap::init_workspace_with_samples()?;
    let ui = AppWindow::new()?;
    let ui_weak_wake = ui.as_weak();

    let controller: SharedApp = Rc::new(RefCell::new(AppController::new(workspace, move || {
        let _ = slint::invoke_from_event_loop({
            let w = ui_weak_wake.clone();
            move || {
                if let Some(app) = w.upgrade() {
                    app.window().request_redraw();
                }
            }
        });
    })));

    // Attach Win32 WM_POINTER / WinTab XP-Pen Subclass Hook when window handle is ready
    if let Ok(wh) = ui.window().window_handle().window_handle() {
        let ui_weak_pen = ui.as_weak();
        let provider = attach_pen_hook(wh, move || {
            let _ = slint::invoke_from_event_loop({
                let w = ui_weak_pen.clone();
                move || {
                    if let Some(app) = w.upgrade() {
                        app.window().request_redraw();
                    }
                }
            });
        });
        let mode = controller.borrow().settings.pen.backend;
        provider.set_backend_mode(mode);
        controller.borrow_mut().pen_provider = Some(provider);
    }

    controller.borrow_mut().sync_all_to_ui(&ui);

    // Wire UI Callbacks
    wire_callbacks(&ui, &controller);

    // Background polling timer (60-120Hz pump for PDF tiles, XP-Pen buffer, and laser decay)
    let pump_timer = Timer::default();
    {
        let ctrl = controller.clone();
        let ui_weak = ui.as_weak();
        pump_timer.start(TimerMode::Repeated, Duration::from_millis(12), move || {
            if let Some(app) = ui_weak.upgrade() {
                ctrl.borrow_mut().poll_background_events(&app);
            }
        });
    }

    // Periodic autosave every 15 seconds (non-blocking)
    let autosave_timer = Timer::default();
    {
        let ctrl = controller.clone();
        autosave_timer.start(TimerMode::Repeated, Duration::from_secs(15), move || {
            ctrl.borrow().save_all_open();
        });
    }

    // Optional smoke-test auto-exit argument for automated verification
    if let Some(ms_arg) = std::env::args()
        .skip_while(|a| a != "--smoke-exit-ms")
        .nth(1)
        .and_then(|v| v.parse::<u64>().ok())
    {
        let ui_weak = ui.as_weak();
        let ctrl = controller.clone();
        Timer::single_shot(Duration::from_millis(ms_arg.max(100)), move || {
            ctrl.borrow().save_all_open();
            if let Some(app) = ui_weak.upgrade() {
                let _ = app.hide();
            }
            let _ = slint::quit_event_loop();
        });
    }

    ui.run()?;
    controller.borrow().save_all_open();
    Ok(())
}

fn wire_callbacks(ui: &AppWindow, controller: &SharedApp) {
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_toggle_theme(move || {
            if let Some(app) = ui_w.upgrade() {
                let mut c = ctrl.borrow_mut();
                c.settings.theme = match c.settings.theme {
                    ThemeMode::Dark => ThemeMode::Light,
                    ThemeMode::Light | ThemeMode::System => ThemeMode::Dark,
                };
                c.apply_theme_to_ui(&app);
                let _ = c.workspace.save_settings(&c.settings);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_set_theme_mode(move |idx| {
            if let Some(app) = ui_w.upgrade() {
                let mut c = ctrl.borrow_mut();
                c.settings.theme = match idx {
                    0 => ThemeMode::System,
                    2 => ThemeMode::Light,
                    _ => ThemeMode::Dark,
                };
                c.apply_theme_to_ui(&app);
                let _ = c.workspace.save_settings(&c.settings);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_select_library_filter(move |kind, fid| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().set_library_filter(&app, &kind, &fid);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_library_search_changed(move |q| {
            if let Some(app) = ui_w.upgrade() {
                let mut c = ctrl.borrow_mut();
                c.search_query = q.to_string();
                c.refresh_library_ui(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_retry_load_library(move || {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow().refresh_library_ui(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_open_document(move |id| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().open_document_by_str(&app, &id);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_switch_tab(move |id| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().open_document_by_str(&app, &id);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_close_tab(move |id| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().close_tab_by_str(&app, &id);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_go_home(move || {
            if let Some(app) = ui_w.upgrade() {
                let c = ctrl.borrow();
                c.save_all_open();
                app.set_in_editor(false);
                c.refresh_library_ui(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_create_new(move |kind| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().create_new_item(&app, &kind);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_create_folder_confirm(move |name| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().create_folder(&app, &name);
                app.set_new_folder_name(SharedString::default());
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_toggle_favorite(move |id| {
            if let Some(app) = ui_w.upgrade()
                && let Ok(u) = uuid::Uuid::parse_str(&id)
            {
                let c = ctrl.borrow();
                let cur = c
                    .workspace
                    .db
                    .list_documents(minote_engine::LibraryFilter::AllDocuments, "")
                    .ok()
                    .and_then(|list| list.into_iter().find(|d| d.id.0 == u))
                    .is_some_and(|d| d.is_favorite);
                let _ = c.workspace.db.set_favorite(minote_core::DocId::from_uuid(u), !cur);
                c.refresh_library_ui(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_move_to_trash(move |id| {
            if let Some(app) = ui_w.upgrade()
                && let Ok(u) = uuid::Uuid::parse_str(&id)
            {
                let c = ctrl.borrow();
                let _ = c.workspace.db.set_trashed(minote_core::DocId::from_uuid(u), true);
                c.refresh_library_ui(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_restore_from_trash(move |id| {
            if let Some(app) = ui_w.upgrade()
                && let Ok(u) = uuid::Uuid::parse_str(&id)
            {
                let c = ctrl.borrow();
                let _ = c.workspace.db.set_trashed(minote_core::DocId::from_uuid(u), false);
                c.refresh_library_ui(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_delete_forever(move |id| {
            if let Some(app) = ui_w.upgrade()
                && let Ok(u) = uuid::Uuid::parse_str(&id)
            {
                let c = ctrl.borrow();
                let _ = c
                    .workspace
                    .db
                    .delete_permanently(minote_core::DocId::from_uuid(u));
                c.refresh_library_ui(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_export_doc_pdf(move |id| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().export_doc_pdf(&app, &id);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_export_doc_minote(move |id| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().export_doc_minote(&app, &id);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_select_tool(move |t| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().select_tool(&app, &t);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_select_color(move |i| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().set_color_index(&app, i.max(0) as usize);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_set_stroke_width(move |w| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().set_stroke_width(&app, w);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_undo(move || {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().undo(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_redo(move || {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().redo(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_zoom_in(move || {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().zoom_step(&app, 1.15);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_zoom_out(move || {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().zoom_step(&app, 0.87);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_zoom_fit_width(move || {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().zoom_fit_width(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_cycle_layout_mode(move || {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().cycle_layout(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_toggle_page_gaps(move || {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().toggle_gaps(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_cycle_reading_mode(move || {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().cycle_reading_mode(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_insert_blank_page(move || {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().insert_blank_page(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_rotate_current_page(move || {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().rotate_current_page(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_go_to_page(move |idx| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().go_to_page(&app, idx.max(0) as usize);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_prev_page(move || {
            if let Some(app) = ui_w.upgrade() {
                let cur = app.get_current_page_index();
                if cur > 0 {
                    ctrl.borrow_mut().go_to_page(&app, (cur - 1) as usize);
                }
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_next_page(move || {
            if let Some(app) = ui_w.upgrade() {
                let cur = app.get_current_page_index();
                let count = app.get_page_count();
                if cur + 1 < count {
                    ctrl.borrow_mut().go_to_page(&app, (cur + 1) as usize);
                }
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_toggle_bookmark(move |idx| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().toggle_bookmark(&app, idx.max(0) as usize);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_pdf_search_submit(move |q| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().search_pdf(&app, &q);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_merge_pdf_action(move || {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().merge_pdf_action(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_split_pdf_action(move || {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().split_pdf_action(&app);
            }
        });
    }
    {
        let ctrl = controller.clone();
        ui.on_update_text_doc_body(move |txt| {
            ctrl.borrow_mut().update_text_doc_body(&txt);
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_commit_text_overlay(move |txt| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().commit_text_overlay(&app, &txt);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_canvas_pointer_event(move |kind, x, y, pressure| {
            if let Some(app) = ui_w.upgrade() {
                let sample = PenSample {
                    pos: ScreenPoint { x, y },
                    pressure,
                    kind: PointerKind::Mouse,
                    timestamp_us: std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_micros() as u64),
                    ..Default::default()
                };
                ctrl.borrow_mut().handle_pen_or_pointer(&app, &kind, sample);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_canvas_scroll_event(move |dx, dy, ctrl_held, x, y| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().handle_scroll(&app, dx, dy, ctrl_held, x, y);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_canvas_resized(move |w, h| {
            if let Some(app) = ui_w.upgrade() {
                ctrl.borrow_mut().resize_canvas(&app, w, h);
            }
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_set_pen_backend(move |idx| {
            if let Some(app) = ui_w.upgrade() {
                let mut c = ctrl.borrow_mut();
                c.settings.pen.backend = match idx {
                    1 => PenBackendMode::WindowsInk,
                    2 => PenBackendMode::WinTab,
                    _ => PenBackendMode::Auto,
                };
                if let Some(p) = &c.pen_provider {
                    p.set_backend_mode(c.settings.pen.backend);
                }
                c.sync_settings_to_ui(&app);
                let _ = c.workspace.save_settings(&c.settings);
            }
        });
    }
    {
        let ctrl = controller.clone();
        ui.on_set_pressure_gamma(move |g| {
            let mut c = ctrl.borrow_mut();
            c.settings.pen.curve.gamma = g;
            let _ = c.workspace.save_settings(&c.settings);
        });
    }
    {
        let ctrl = controller.clone();
        ui.on_set_palm_rejection(move |v| {
            let mut c = ctrl.borrow_mut();
            c.settings.pen.palm_rejection = v;
            let _ = c.workspace.save_settings(&c.settings);
        });
    }
    {
        let ctrl = controller.clone();
        ui.on_set_stroke_prediction(move |v| {
            let mut c = ctrl.borrow_mut();
            c.settings.pen.stroke_prediction = v;
            let _ = c.workspace.save_settings(&c.settings);
        });
    }
    {
        let ctrl = controller.clone();
        let ui_w = ui.as_weak();
        ui.on_pen_test_sample(move |_x, _y, p| {
            if let Some(app) = ui_w.upgrade() {
                let c = ctrl.borrow();
                let eval = c.settings.pen.curve.evaluate(p);
                app.set_live_pen_readout(
                    format!(
                        "Simulated Pressure: {:.0}% (Curved: {:.0}%) | Gamma: {:.2}",
                        p * 100.0,
                        eval * 100.0,
                        c.settings.pen.curve.gamma
                    )
                    .into(),
                );
            }
        });
    }
}
