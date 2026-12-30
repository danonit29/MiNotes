use std::collections::HashMap;

use minote_core::{ColorRgba, PaperColor, PaperSize, PaperTemplate, ScreenPoint, StrokeId, ToolKind};
use minote_engine::{
    LassoState, NoteDocument, Page, PageLayoutMode, RulerState, Stroke, StrokePoint, ViewportEngine,
};
use crate::tile_cache::LruTileCache;

use crate::cache::StaticPageCache;

use super::{
    CanvasRenderInput, PageExportOptions, render_canvas_cached_into,
    render_canvas_cached_with_overscan_into, render_page_for_export,
    render_viewport_cover_thumbnail, try_render_cover_thumbnail_with_assets,
};

#[test]
fn static_page_cache_reuses_page_across_scrolls() {
    let doc = NoteDocument::new_notebook(
        "PerfTest".into(),
        PaperSize::A4Landscape,
        PaperTemplate::Grid,
        PaperColor::PureWhite,
        ColorRgba::CRIMSON,
        None,
    );
    let mut viewport = ViewportEngine::default();
    viewport.set_viewport_size(&doc.pages, 900.0, 620.0);
    let mut tile_cache = LruTileCache::new(8 * 1024 * 1024);
    let mut page_cache = StaticPageCache::new(8);
    let mut out_rgba = Vec::new();
    let lasso = LassoState::default();
    let ruler = RulerState::default();

    let mut input = CanvasRenderInput {
        doc: &doc,
        doc_key: "doc-1",
        viewport: &viewport,
        tile_cache: &mut tile_cache,
        live_stroke: None,
        laser_trail: &[],
        lasso: &lasso,
        ruler: &ruler,
        search_hits: &[],
        cursor: None,
        canvas_bg: ColorRgba::rgb(20, 20, 22),
        dpi_scale: 1.0,
        pdf_epoch: 0,
        page_pdf_epochs: None,
        live_shape: None,
        editing_text_id: None,
        assets_dir: None,
    };
    let (w1, h1) = render_canvas_cached_into(&mut input, &mut page_cache, &mut out_rgba, true);
    assert_eq!((w1, h1), (900, 620));
    assert_eq!(page_cache.entries.len(), 1);

    // Simulate scrolling without changing zoom or page contents -> cache stays 1 entry & hits!
    viewport.scroll_by(&doc.pages, 0.0, 40.0);
    let mut input2 = CanvasRenderInput {
        doc: &doc,
        doc_key: "doc-1",
        viewport: &viewport,
        tile_cache: &mut tile_cache,
        live_stroke: None,
        laser_trail: &[],
        lasso: &lasso,
        ruler: &ruler,
        search_hits: &[],
        cursor: None,
        canvas_bg: ColorRgba::rgb(20, 20, 22),
        dpi_scale: 1.0,
        pdf_epoch: 0,
        page_pdf_epochs: None,
        live_shape: None,
        editing_text_id: None,
        assets_dir: None,
    };
    let (w2, h2) = render_canvas_cached_into(&mut input2, &mut page_cache, &mut out_rgba, true);
    assert_eq!((w2, h2), (900, 620));
    assert_eq!(page_cache.entries.len(), 1);

    // Appending a new stroke updates the cached page surface incrementally (still 1 cache entry)
    let mut doc2 = doc;
    doc2.pages[0].strokes.push(Stroke::new(
        StrokeId::new(),
        ToolKind::FountainPen,
        ColorRgba::CRIMSON,
        3.0,
        vec![
            StrokePoint {
                x: 40.0,
                y: 40.0,
                pressure: 0.7,
                tilt_x: 0.0,
                tilt_y: 0.0,
                dt_ms: 0,
            },
            StrokePoint {
                x: 120.0,
                y: 90.0,
                pressure: 0.8,
                tilt_x: 0.0,
                tilt_y: 0.0,
                dt_ms: 16,
            },
        ],
    ));
    let mut input3 = CanvasRenderInput {
        doc: &doc2,
        doc_key: "doc-1",
        viewport: &viewport,
        tile_cache: &mut tile_cache,
        live_stroke: None,
        laser_trail: &[],
        lasso: &lasso,
        ruler: &ruler,
        search_hits: &[],
        cursor: None,
        canvas_bg: ColorRgba::rgb(20, 20, 22),
        dpi_scale: 1.0,
        pdf_epoch: 0,
        page_pdf_epochs: None,
        live_shape: None,
        editing_text_id: None,
        assets_dir: None,
    };
    let (w3, h3) = render_canvas_cached_into(&mut input3, &mut page_cache, &mut out_rgba, true);
    assert_eq!((w3, h3), (900, 620));
    assert_eq!(page_cache.entries.len(), 1);
}

#[test]
fn viewport_cover_thumbnail_captures_current_pan_and_zoom() {
    let mut doc = NoteDocument::new_whiteboard("Test Board".to_string(), None);
    let mut viewport = ViewportEngine::default();
    viewport.layout = PageLayoutMode::Infinite;
    viewport.viewport_w = 800.0;
    viewport.viewport_h = 600.0;
    viewport.zoom = 2.0;
    viewport.scroll_x = 1200.0;
    viewport.scroll_y = 900.0;
    let scale = viewport.zoom * minote_core::PT_TO_PX_AT_100;
    let center_pt_x = (1200.0 + 400.0) / scale;
    let center_pt_y = (900.0 + 300.0) / scale;

    doc.pages[0].strokes.push(Stroke::new(
        StrokeId::new(),
        ToolKind::FountainPen,
        ColorRgba::CRIMSON,
        10.0,
        vec![
            StrokePoint {
                x: center_pt_x - 20.0,
                y: center_pt_y,
                pressure: 0.9,
                tilt_x: 0.0,
                tilt_y: 0.0,
                dt_ms: 0,
            },
            StrokePoint {
                x: center_pt_x + 20.0,
                y: center_pt_y,
                pressure: 0.9,
                tilt_x: 0.0,
                tilt_y: 0.0,
                dt_ms: 16,
            },
        ],
    ));
    doc.pages[0].rebuild_spatial_index();
    let _ = viewport.visible_pages(&doc.pages);

    let mut tile_cache = LruTileCache::new(16 * 1024 * 1024);
    let rgba = render_viewport_cover_thumbnail(
        &doc,
        &viewport,
        &mut tile_cache,
        ColorRgba::rgb(20, 20, 22),
        240,
        320,
    );
    assert_eq!(rgba.len(), 240 * 320 * 4);
    let center_idx = (160 * 240 + 120) * 4;
    assert!(
        i16::from(rgba[center_idx]) > i16::from(rgba[center_idx + 1]) + 40,
        "expected crimson stroke pixel at thumbnail center, got {:?}",
        &rgba[center_idx..center_idx + 4]
    );
}

#[test]
fn try_render_cover_thumbnail_returns_none_when_pdf_backdrop_missing() {
    let pdf_page = Page::new_pdf(0, 595.0, 842.0);
    let mut tile_cache = LruTileCache::new(8 * 1024 * 1024);
    assert!(
        try_render_cover_thumbnail_with_assets(
            &pdf_page,
            "missing-doc",
            &mut tile_cache,
            0,
            240,
            320,
            None,
        )
        .is_none()
    );
}

#[test]
fn per_page_pdf_epoch_keeps_other_cached_pages_and_deep_zoom_uses_clipped_scratch() {
    let mut doc = NoteDocument::new_whiteboard("PDF Multi".to_string(), None);
    doc.pages = vec![Page::new_pdf(0, 595.0, 842.0), Page::new_pdf(1, 595.0, 842.0)];
    let mut viewport = ViewportEngine::default();
    viewport.set_viewport_size(&doc.pages, 900.0, 1400.0);
    let mut tile_cache = LruTileCache::new(8 * 1024 * 1024);
    let mut page_cache = StaticPageCache::new(8);
    let mut out_rgba = Vec::new();
    let lasso = LassoState::default();
    let ruler = RulerState::default();
    let mut page_epochs = HashMap::new();
    page_epochs.insert(0, 1);
    page_epochs.insert(1, 1);

    let mut input = CanvasRenderInput {
        doc: &doc,
        doc_key: "doc-pdf",
        viewport: &viewport,
        tile_cache: &mut tile_cache,
        live_stroke: None,
        laser_trail: &[],
        lasso: &lasso,
        ruler: &ruler,
        search_hits: &[],
        cursor: None,
        canvas_bg: ColorRgba::rgb(20, 20, 22),
        dpi_scale: 1.0,
        pdf_epoch: 0,
        page_pdf_epochs: Some(&page_epochs),
        live_shape: None,
        editing_text_id: None,
        assets_dir: None,
    };
    render_canvas_cached_into(&mut input, &mut page_cache, &mut out_rgba, true);
    assert_eq!(page_cache.entries.len(), 2);

    // Bumping only page 1 epoch leaves page 0's cached surface intact (2 -> 3 entries: page 0 + old/new page 1).
    page_epochs.insert(1, 2);
    let mut input2 = CanvasRenderInput {
        doc: &doc,
        doc_key: "doc-pdf",
        viewport: &viewport,
        tile_cache: &mut tile_cache,
        live_stroke: None,
        laser_trail: &[],
        lasso: &lasso,
        ruler: &ruler,
        search_hits: &[],
        cursor: None,
        canvas_bg: ColorRgba::rgb(20, 20, 22),
        dpi_scale: 1.0,
        pdf_epoch: 0,
        page_pdf_epochs: Some(&page_epochs),
        live_shape: None,
        editing_text_id: None,
        assets_dir: None,
    };
    render_canvas_cached_into(&mut input2, &mut page_cache, &mut out_rgba, true);
    assert_eq!(page_cache.entries.len(), 3);

    // Deep zoom (> 2560px) renders via viewport-clipped scratch without adding a huge cache entry.
    viewport.zoom_at_screen_point(&doc.pages, 4.0, ScreenPoint { x: 450.0, y: 400.0 });
    let before_deep = page_cache.entries.len();
    let mut input_deep = CanvasRenderInput {
        doc: &doc,
        doc_key: "doc-pdf",
        viewport: &viewport,
        tile_cache: &mut tile_cache,
        live_stroke: None,
        laser_trail: &[],
        lasso: &lasso,
        ruler: &ruler,
        search_hits: &[],
        cursor: None,
        canvas_bg: ColorRgba::rgb(20, 20, 22),
        dpi_scale: 1.0,
        pdf_epoch: 0,
        page_pdf_epochs: Some(&page_epochs),
        live_shape: None,
        editing_text_id: None,
        assets_dir: None,
    };
    render_canvas_cached_into(&mut input_deep, &mut page_cache, &mut out_rgba, true);
    assert_eq!(page_cache.entries.len(), before_deep);
    assert!(page_cache.clipped_scratch.is_some());

    let (ow, oh, ox_l, oy_l) = render_canvas_cached_with_overscan_into(
        &mut input_deep,
        &mut page_cache,
        &mut out_rgba,
        true,
        (96.0, 200.0),
    );
    assert_eq!((ow, oh), (900 + 192, 1400 + 400));
    assert!((ox_l - 96.0).abs() < 1e-4);
    assert!((oy_l - 200.0).abs() < 1e-4);
}

#[test]
fn render_page_for_export_supports_crop_and_clamps_max_edge() {
    let mut page = Page::new_paper(
        PaperSize::A4Portrait,
        PaperTemplate::Grid,
        PaperColor::PureWhite,
    );
    page.strokes.push(Stroke::new(
        StrokeId::new(),
        ToolKind::BallpointPen,
        ColorRgba::CRIMSON,
        8.0,
        vec![
            StrokePoint {
                x: 100.0,
                y: 120.0,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
                dt_ms: 0,
            },
            StrokePoint {
                x: 200.0,
                y: 120.0,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
                dt_ms: 16,
            },
        ],
    ));

    let (w, h, rgba) = render_page_for_export(
        &page,
        PageExportOptions {
            scale: 2.0,
            crop_bounds_pt: Some([80.0, 100.0, 220.0, 140.0]),
            pdf_backdrop: None,
            assets_dir: None,
            max_edge_px: 2048,
            include_paper_pattern: true,
        },
    );
    assert_eq!((w, h), (280, 80));
    assert_eq!(rgba.len(), (w * h * 4) as usize);
    let center_idx = (((h / 2) * w + (w / 2)) * 4) as usize;
    assert!(
        i16::from(rgba[center_idx]) > i16::from(rgba[center_idx + 1]) + 50,
        "expected crimson stroke at center of cropped export, got {:?}",
        &rgba[center_idx..center_idx + 4]
    );

    let (cw, ch, _) = render_page_for_export(
        &page,
        PageExportOptions {
            scale: 8.0,
            crop_bounds_pt: None,
            pdf_backdrop: None,
            assets_dir: None,
            max_edge_px: 512,
            include_paper_pattern: false,
        },
    );
    assert!(cw <= 512 && ch <= 512);
}
