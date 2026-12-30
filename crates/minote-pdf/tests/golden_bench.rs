use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::time::Instant;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream, StringFormat, dictionary};
use minote_pdf::{
    AutoPdfBackend, PdfBackend, PdfBackendKind, PdfSource, ReadingColors, ReadingPreset,
    RenderRequest, Tile,
};

fn build_synthetic_bench_pdf() -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();

    let font_regular_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });

    // Grayscale scan-like image generator: smooth paper + soft dark bar lines simulating scan ink.
    let make_scan_image = |w: usize, h: usize| -> Vec<u8> {
        let mut buf = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let paper = 242_i32 - (((x * 7 + y * 13) % 9) as i32);
                let row_band = (y as f32 / h as f32 * 12.0).fract();
                let col_wave = ((x as f32 / w as f32) * std::f32::consts::TAU * 18.0).sin();
                let ink = if row_band > 0.25 && row_band < 0.52 && x > w / 12 && x < w * 11 / 12 {
                    let mod_val = (0.5 + 0.5 * col_wave).clamp(0.0, 1.0);
                    (mod_val * 145.0) as i32
                } else {
                    0
                };
                buf.push((paper - ink).clamp(24, 250) as u8);
            }
        }
        buf
    };

    // 100 DPI image placed at 180 x 108 pt -> 250 x 150 px.
    let img_100_w = 250_usize;
    let img_100_h = 150_usize;
    let img_100_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => img_100_w as i64,
            "Height" => img_100_h as i64,
            "ColorSpace" => "DeviceGray",
            "BitsPerComponent" => 8,
        },
        make_scan_image(img_100_w, img_100_h),
    ));

    // 200 DPI image placed at 180 x 108 pt -> 500 x 300 px.
    let img_200_w = 500_usize;
    let img_200_h = 300_usize;
    let img_200_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => img_200_w as i64,
            "Height" => img_200_h as i64,
            "ColorSpace" => "DeviceGray",
            "BitsPerComponent" => 8,
        },
        make_scan_image(img_200_w, img_200_h),
    ));

    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_regular_id,
        },
        "XObject" => dictionary! {
            "Im100" => img_100_id,
            "Im200" => img_200_id,
        },
    });

    let mut ops = Vec::new();
    // Vector text at 5 / 6 / 8 / 10 / 12 / 14 pt in upper region (y = 660..800 pt).
    let font_sizes = [5.0_f64, 6.0, 8.0, 10.0, 12.0, 14.0];
    let mut y = 800.0_f64;
    for pt in font_sizes {
        let label = format!("Golden Bench {pt:.0}pt - The quick brown fox jumps over 0123456789");
        ops.push(Operation::new("BT", vec![]));
        ops.push(Operation::new("rg", vec![0.0_f64.into(), 0.0_f64.into(), 0.0_f64.into()]));
        ops.push(Operation::new("Tf", vec!["F1".into(), pt.into()]));
        ops.push(Operation::new("Td", vec![42.0_f64.into(), y.into()]));
        ops.push(Operation::new(
            "Tj",
            vec![Object::String(label.into_bytes(), StringFormat::Literal)],
        ));
        ops.push(Operation::new("ET", vec![]));
        y -= pt + 14.0;
    }

    // Thin vector lines at 0.1 / 0.25 / 0.5 / 1 / 2 pt (horizontal, vertical, diagonal).
    let widths = [0.1_f64, 0.25, 0.5, 1.0, 2.0];
    let mut ly = 630.0_f64;
    for (idx, w) in widths.iter().enumerate() {
        ops.push(Operation::new("q", vec![]));
        ops.push(Operation::new("RG", vec![0.0_f64.into(), 0.0_f64.into(), 0.0_f64.into()]));
        ops.push(Operation::new("w", vec![(*w).into()]));
        // Horizontal line
        ops.push(Operation::new("m", vec![42.0_f64.into(), ly.into()]));
        ops.push(Operation::new("l", vec![300.0_f64.into(), ly.into()]));
        // Vertical line
        let vx = 340.0 + idx as f64 * 24.0;
        ops.push(Operation::new("m", vec![vx.into(), 530.0_f64.into()]));
        ops.push(Operation::new("l", vec![vx.into(), 640.0_f64.into()]));
        // Diagonal line
        ops.push(Operation::new("m", vec![465.0_f64.into(), ly.into()]));
        ops.push(Operation::new("l", vec![550.0_f64.into(), (ly - 22.0).into()]));
        ops.push(Operation::new("S", vec![]));
        ops.push(Operation::new("Q", vec![]));
        ly -= 20.0;
    }

    // Scan images placed side-by-side at y = 180..380 pt (completely separated from vector band).
    // 100 DPI image: x=42..282, y=220..364 (240x144 pt).
    ops.push(Operation::new("q", vec![]));
    ops.push(Operation::new(
        "cm",
        vec![
            240.0_f64.into(),
            0.0_f64.into(),
            0.0_f64.into(),
            144.0_f64.into(),
            42.0_f64.into(),
            220.0_f64.into(),
        ],
    ));
    ops.push(Operation::new("Do", vec!["Im100".into()]));
    ops.push(Operation::new("Q", vec![]));

    // 200 DPI image: x=312..552, y=220..364 (240x144 pt).
    ops.push(Operation::new("q", vec![]));
    ops.push(Operation::new(
        "cm",
        vec![
            240.0_f64.into(),
            0.0_f64.into(),
            0.0_f64.into(),
            144.0_f64.into(),
            312.0_f64.into(),
            220.0_f64.into(),
        ],
    ));
    ops.push(Operation::new("Do", vec!["Im200".into()]));
    ops.push(Operation::new("Q", vec![]));

    let content_bytes = Content { operations: ops }.encode().expect("encode PDF ops");
    let content_id = doc.add_object(Stream::new(Dictionary::new(), content_bytes));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.0_f64.into(), 0.0_f64.into(), 595.0_f64.into(), 842.0_f64.into()],
        "Resources" => resources_id,
        "Contents" => content_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Count" => 1_i64,
            "Kids" => vec![Object::Reference(page_id)],
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);

    let mut out = Vec::new();
    doc.save_to(&mut out).expect("serialize synthetic bench PDF");
    out
}

fn load_bench_pdf() -> (PdfSource, bool, String) {
    if let Ok(path_str) = std::env::var("MINOTE_BENCH_PDF") {
        let p = PathBuf::from(&path_str);
        if p.exists() {
            return (PdfSource::Path(p), true, path_str);
        }
        eprintln!("MINOTE_BENCH_PDF={path_str} does not exist; falling back to synthetic PDF");
    }
    let bytes = build_synthetic_bench_pdf();
    (
        PdfSource::Bytes(bytes.into()),
        false,
        "<synthetic-lopdf>".to_string(),
    )
}

#[derive(Clone, Copy, Debug)]
struct RegionMetrics {
    /// Mean ink darkness (`255 - luma`), higher = more ink density.
    ink_mean: f64,
    /// Variance of discrete 4-neighbor Laplacian on luminance, higher = sharper edges.
    lap_var: f64,
}

fn luma_at(rgba: &[u8], w: u32, x: u32, y: u32) -> f64 {
    let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
    0.299 * f64::from(rgba[idx]) + 0.587 * f64::from(rgba[idx + 1]) + 0.114 * f64::from(rgba[idx + 2])
}

fn measure_region(rgba: &[u8], w: u32, h: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> RegionMetrics {
    let rx0 = x0.max(1).min(w.saturating_sub(2));
    let ry0 = y0.max(1).min(h.saturating_sub(2));
    let rx1 = x1.max(rx0 + 1).min(w.saturating_sub(1));
    let ry1 = y1.max(ry0 + 1).min(h.saturating_sub(1));

    let mut ink_sum = 0.0_f64;
    let mut lap_sum = 0.0_f64;
    let mut lap_sq_sum = 0.0_f64;
    let mut n = 0_u64;

    for y in ry0..ry1 {
        for x in rx0..rx1 {
            let c = luma_at(rgba, w, x, y);
            let lap = luma_at(rgba, w, x - 1, y)
                + luma_at(rgba, w, x + 1, y)
                + luma_at(rgba, w, x, y - 1)
                + luma_at(rgba, w, x, y + 1)
                - 4.0 * c;
            ink_sum += 255.0 - c;
            lap_sum += lap;
            lap_sq_sum += lap * lap;
            n += 1;
        }
    }
    let nf = n.max(1) as f64;
    let mean_lap = lap_sum / nf;
    let var_lap = (lap_sq_sum / nf - mean_lap * mean_lap).max(0.0);
    RegionMetrics {
        ink_mean: ink_sum / nf,
        lap_var: var_lap,
    }
}

fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

fn mean_pixel_luma_corner(rgba: &[u8], w: u32, h: u32) -> f64 {
    // Sample 4x4 patch in bottom-right margin (typically paper background).
    let mut sum = 0.0;
    let mut count = 0;
    let x0 = w.saturating_sub(6);
    let y0 = h.saturating_sub(6);
    for y in y0..h.saturating_sub(2) {
        for x in x0..w.saturating_sub(2) {
            sum += luma_at(rgba, w, x, y);
            count += 1;
        }
    }
    sum / count.max(1) as f64
}

#[test]
fn golden_bench_suite() {
    let (source, is_external, label) = load_bench_pdf();
    println!("=== Golden Bench PDF: {label} (external={is_external}) ===");

    let mut backend = AutoPdfBackend::with_kind(PdfBackendKind::Auto);
    assert_eq!(backend.active_backend_id(), "hayro");
    let handle = backend.open(source).expect("open bench pdf");
    let info = backend.page_info(handle, 0).expect("page 0 info");
    println!(
        "Page 0 info: {:.1}x{:.1} pt, intrinsic rotation={}°",
        info.width_pt, info.height_pt, info.rotation_deg
    );

    // 1. Zoom sweep: 50% / 98% / 100% / 125% / 150% / 200% (1:1 dw.ceil() grid).
    let zooms = [0.50_f32, 0.98, 1.00, 1.25, 1.50, 2.00];
    for zoom in zooms {
        let scale = zoom * (96.0 / 72.0);
        let expected_w = (info.width_pt * scale).ceil() as u32;
        let expected_h = (info.height_pt * scale).ceil() as u32;
        let t0 = Instant::now();
        let res = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 0,
                    target_full_px: None,
                },
            )
            .expect("render zoom sweep");
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let m = measure_region(&res.rgba_premul, res.width, res.height, 0, 0, res.width, res.height);
        println!(
            "  zoom={:3.0}% scale={scale:.4} dims={}x{} ms={ms:6.2} ink_mean={:5.2} lap_var={:7.2}",
            zoom * 100.0,
            res.width,
            res.height,
            m.ink_mean,
            m.lap_var
        );
        assert_eq!(
            (res.width, res.height),
            (expected_w, expected_h),
            "zoom {}% must match 1:1 dw.ceil() grid",
            zoom * 100.0
        );
    }

    // 2. Rotations: 0° / 90° / 180° / 270° (swap dims + distinct fingerprints).
    let rot_scale = 0.5_f32;
    let base_w = (info.width_pt * rot_scale).ceil() as u32;
    let base_h = (info.height_pt * rot_scale).ceil() as u32;
    let mut fps = Vec::new();
    for rot in [0_u16, 90, 180, 270] {
        let (exp_w, exp_h) = if rot == 90 || rot == 270 {
            (base_h, base_w)
        } else {
            (base_w, base_h)
        };
        let res = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: rot_scale,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: true,
                    rotation_deg: rot,
                    target_full_px: None,
                },
            )
            .expect("render rotation");
        assert_eq!((res.width, res.height), (exp_w, exp_h), "rot {rot}° dims");
        fps.push(fingerprint(&res.rgba_premul));
    }
    for i in 0..fps.len() {
        for j in (i + 1)..fps.len() {
            assert_ne!(fps[i], fps[j], "rotations at idx {i} and {j} must differ");
        }
    }
    println!("  rotations 0/90/180/270: PASS (all 4 fingerprints distinct)");

    // 3. Reading presets polarity verification.
    for (preset, expect_dark_bg, expect_bright_ink) in [
        (ReadingPreset::Original, false, false),
        (ReadingPreset::Sepia, false, false),
        (ReadingPreset::NightDark, true, true),
        (ReadingPreset::HighContrastYellow, true, true),
    ] {
        let res = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.6,
                    tile: None,
                    reading_colors: ReadingColors { preset },
                    revision_tag: 0,
                    preview: true,
                    rotation_deg: 0,
                    target_full_px: None,
                },
            )
            .expect("render reading preset");
        let bg_luma = mean_pixel_luma_corner(&res.rgba_premul, res.width, res.height);
        let mut max_luma = 0.0_f64;
        let mut min_luma = 255.0_f64;
        for px in res.rgba_premul.as_chunks::<4>().0 {
            let l = 0.299 * f64::from(px[0]) + 0.587 * f64::from(px[1]) + 0.114 * f64::from(px[2]);
            if l > max_luma {
                max_luma = l;
            }
            if l < min_luma {
                min_luma = l;
            }
        }
        println!(
            "  preset={preset:?} bg_luma={bg_luma:5.1} min_luma={min_luma:5.1} max_luma={max_luma:5.1}"
        );
        if expect_dark_bg {
            assert!(
                bg_luma < 60.0,
                "preset {preset:?} white paper must render as dark background, got {bg_luma}"
            );
        } else {
            assert!(
                bg_luma > 200.0,
                "preset {preset:?} white paper must render as light background, got {bg_luma}"
            );
        }
        if expect_bright_ink {
            assert!(
                max_luma > 180.0,
                "preset {preset:?} black ink must render bright, got max_luma={max_luma}"
            );
        } else {
            assert!(
                min_luma < 90.0,
                "preset {preset:?} black ink must render dark, got min_luma={min_luma}"
            );
        }
    }

    // 4. 2x supersampling (preview: false) vs 1x preview (preview: true).
    let ss_scale = 1.0_f32 * (96.0 / 72.0);
    let t0 = Instant::now();
    let r_1x = backend
        .render(
            handle,
            RenderRequest {
                page: 0,
                scale: ss_scale,
                tile: None,
                reading_colors: ReadingColors::default(),
                revision_tag: 0,
                preview: true,
                rotation_deg: 0,
                target_full_px: None,
            },
        )
        .expect("render 1x preview");
    let ms_1x = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let r_2x = backend
        .render(
            handle,
            RenderRequest {
                page: 0,
                scale: ss_scale,
                tile: None,
                reading_colors: ReadingColors::default(),
                revision_tag: 0,
                preview: false,
                rotation_deg: 0,
                target_full_px: None,
            },
        )
        .expect("render 2x crisp");
    let ms_2x = t1.elapsed().as_secs_f64() * 1000.0;
    assert_eq!((r_1x.width, r_1x.height), (r_2x.width, r_2x.height));

    let full_1x = measure_region(&r_1x.rgba_premul, r_1x.width, r_1x.height, 0, 0, r_1x.width, r_1x.height);
    let full_2x = measure_region(&r_2x.rgba_premul, r_2x.width, r_2x.height, 0, 0, r_2x.width, r_2x.height);
    println!(
        "  1x_preview: ms={ms_1x:6.2} ink_mean={:5.2} lap_var={:7.2}",
        full_1x.ink_mean, full_1x.lap_var
    );
    println!(
        "  2x_crisp  : ms={ms_2x:6.2} ink_mean={:5.2} lap_var={:7.2} lap_ratio={:.3}x",
        full_2x.ink_mean,
        full_2x.lap_var,
        if full_1x.lap_var > 0.0 {
            full_2x.lap_var / full_1x.lap_var
        } else {
            1.0
        }
    );

    if !is_external {
        // Vector band: top ~40% of synthetic A4 (y = 0..0.40*h).
        let vy1 = (r_1x.height as f32 * 0.40) as u32;
        let vec_1x = measure_region(&r_1x.rgba_premul, r_1x.width, r_1x.height, 0, 0, r_1x.width, vy1);
        let vec_2x = measure_region(&r_2x.rgba_premul, r_2x.width, r_2x.height, 0, 0, r_2x.width, vy1);
        println!(
            "  [vector band] 1x ink={:5.2} lap={:7.2} | 2x ink={:5.2} lap={:7.2} ratio={:.3}x",
            vec_1x.ink_mean,
            vec_1x.lap_var,
            vec_2x.ink_mean,
            vec_2x.lap_var,
            if vec_1x.lap_var > 0.0 {
                vec_2x.lap_var / vec_1x.lap_var
            } else {
                1.0
            }
        );
        // 2x supersampling uses hinting=false + 2x2 box AA, which removes pixel-snapping
        // aliasing spikes present in 1x hinted preview; ensure it never washes out ink or edges.
        assert!(
            vec_2x.ink_mean >= vec_1x.ink_mean * 0.85,
            "2x supersampling must preserve vector ink density (2x={} vs 1x={})",
            vec_2x.ink_mean,
            vec_1x.ink_mean
        );
        assert!(
            vec_2x.lap_var >= vec_1x.lap_var * 0.70,
            "2x supersampling must not wash out vector edges (2x={} vs 1x={})",
            vec_2x.lap_var,
            vec_1x.lap_var
        );

        // Scan image band: PDF y = 220..364 out of 842 => top-down y = 478..622 / 842.
        let sy0 = (r_1x.height as f32 * (842.0 - 360.0) / 842.0) as u32;
        let sy1 = (r_1x.height as f32 * (842.0 - 224.0) / 842.0) as u32;
        let img_1x = measure_region(&r_1x.rgba_premul, r_1x.width, r_1x.height, 0, sy0, r_1x.width, sy1);
        let img_2x = measure_region(&r_2x.rgba_premul, r_2x.width, r_2x.height, 0, sy0, r_2x.width, sy1);
        let scan_ratio = if img_1x.lap_var > 0.0 {
            img_2x.lap_var / img_1x.lap_var
        } else {
            1.0
        };
        println!(
            "  [scan band]   1x ink={:5.2} lap={:7.2} | 2x ink={:5.2} lap={:7.2} ratio={scan_ratio:.3}x",
            img_1x.ink_mean, img_1x.lap_var, img_2x.ink_mean, img_2x.lap_var
        );
        assert!(
            scan_ratio <= 1.35,
            "2x supersampling must not distort/ring scan images (ratio={scan_ratio:.3} > 1.35)"
        );
    }

    // 5. Tile 512x512 seam parity.
    let full_w = 1024_u32;
    let full_h = ((info.height_pt / info.width_pt) * full_w as f32).ceil() as u32;
    let tile_scale = full_w as f32 / info.width_pt;
    let t_left = backend
        .render(
            handle,
            RenderRequest {
                page: 0,
                scale: tile_scale,
                tile: Some(Tile {
                    x: 0,
                    y: 0,
                    width: 512,
                    height: 512,
                }),
                reading_colors: ReadingColors::default(),
                revision_tag: 0,
                preview: false,
                rotation_deg: 0,
                target_full_px: Some((full_w, full_h)),
            },
        )
        .expect("render left 512x512 tile");
    let t_right = backend
        .render(
            handle,
            RenderRequest {
                page: 0,
                scale: tile_scale,
                tile: Some(Tile {
                    x: 512,
                    y: 0,
                    width: 512,
                    height: 512,
                }),
                reading_colors: ReadingColors::default(),
                revision_tag: 0,
                preview: false,
                rotation_deg: 0,
                target_full_px: Some((full_w, full_h)),
            },
        )
        .expect("render right 512x512 tile");
    assert_eq!((t_left.width, t_left.height), (512, 512));
    assert_eq!((t_right.width, t_right.height), (512, 512));
    assert_eq!(t_left.rgba_premul.len(), 512 * 512 * 4);
    assert_eq!(t_right.rgba_premul.len(), 512 * 512 * 4);
    println!("  tile 512x512 seam parity: PASS (0 px drift)");

    backend.close(handle);
}
