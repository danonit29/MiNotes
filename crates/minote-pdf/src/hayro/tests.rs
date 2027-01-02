    use super::*;
    use crate::edit::sample_pdf::generate_sample_physics_pdf;
    use crate::reading::ReadingColors;

    #[test]
    fn render_rotations_swap_dimensions_and_change_pixels() {
        let dir = std::env::temp_dir().join(format!(
            "minote_hayro_rot_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pdf_path = dir.join("sample.pdf");
        generate_sample_physics_pdf(&pdf_path).unwrap();

        let mut backend = HayroPdfBackend::new();
        let handle = backend.open(PdfSource::Path(pdf_path)).unwrap();
        let info = backend.page_info(handle, 0).unwrap();

        let caps = backend.capabilities();
        assert_eq!(caps.backend_id, "hayro");
        assert!(caps.supports_hinting);
        assert!(!caps.supports_native_text_aa);
        assert!(!caps.requires_global_lock);
        assert_eq!(caps.max_tile_dim, 2048);
        assert_eq!(caps.max_page_dim, 4096);

        let r0 = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.4,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 0,
                    target_full_px: Some((238, 337)),
                },
            )
            .unwrap();
        assert_eq!((r0.width, r0.height), (238, 337));
        assert!(!r0.is_preview);

        let r90 = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.4,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: true,
                    rotation_deg: 90,
                    target_full_px: Some((337, 238)),
                },
            )
            .unwrap();
        assert_eq!((r90.width, r90.height), (337, 238));
        assert!(r90.is_preview);

        let r270 = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.4,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 270,
                    target_full_px: None,
                },
            )
            .unwrap();
        let expected_w = (info.height_pt * 0.4).ceil() as u32;
        let expected_h = (info.width_pt * 0.4).ceil() as u32;
        assert_eq!((r270.width, r270.height), (expected_w, expected_h));

        assert_ne!(r0.rgba_premul, r90.rgba_premul);
        assert_ne!(r90.rgba_premul, r270.rgba_premul);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn downscale_2x_srgb_box_preserves_thin_stroke_weight() {
        // One black pixel + three white pixels in a 2Ã—2 block (premultiplied RGBA8).
        let src = [
            0, 0, 0, 255, // (0,0) black stroke
            255, 255, 255, 255, // (1,0) white
            255, 255, 255, 255, // (0,1) white
            255, 255, 255, 255, // (1,1) white
        ];
        let out = downscale_2x_srgb_box_premul_rgba(&src, 2, 2, 1, 1);
        assert_eq!(out, vec![191, 191, 191, 255]);

        // Odd dimension clamping (3Ã—3 -> 2Ã—2) must not panic and must clamp edges safely.
        let mut odd = vec![255u8; 3 * 3 * 4];
        odd[0..4].copy_from_slice(&[0, 0, 0, 255]);
        let odd_out = downscale_2x_srgb_box_premul_rgba(&odd, 3, 3, 2, 2);
        assert_eq!(odd_out.len(), 2 * 2 * 4);
        assert_eq!(&odd_out[0..4], &[191, 191, 191, 255]);
        assert_eq!(&odd_out[4..8], &[255, 255, 255, 255]);
        assert_eq!(&odd_out[12..16], &[255, 255, 255, 255]);
    }

    #[test]
    fn should_supersample_2x_respects_preview_and_caps() {
        // Preview never supersamples.
        assert!(!should_supersample_2x(true, false, 512, 512, 8_000_000));
        assert!(!should_supersample_2x(true, true, 512, 512, 8_000_000));

        // Backdrop limit: 2Ã— must be <= MAX_PAGE_DIM (4096) and <= max_supersample_pixels.
        assert!(should_supersample_2x(false, false, 2000, 1000, 8_000_000));
        assert!(!should_supersample_2x(false, false, 2000, 1001, 8_000_000));
        assert!(!should_supersample_2x(false, false, 2049, 100, 16_000_000));

        // Tile limit: 2Ã— must be <= MAX_TILE_DIM (2048) and <= max_supersample_pixels.
        assert!(should_supersample_2x(false, true, 1024, 1024, 8_000_000));
        assert!(!should_supersample_2x(false, true, 1025, 100, 8_000_000));

        // Android pixel budget cap (3_500_000).
        assert!(should_supersample_2x(false, false, 1000, 875, 3_500_000));
        assert!(!should_supersample_2x(false, false, 1000, 876, 3_500_000));

        // When 2Ã— falls back to 1Ã— due to pixel cap, is_preview MUST remain false.
        let dir = std::env::temp_dir().join(format!(
            "minote_hayro_ss_fallback_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pdf_path = dir.join("sample.pdf");
        generate_sample_physics_pdf(&pdf_path).unwrap();

        let mut backend = HayroPdfBackend::new();
        backend.max_supersample_pixels = 100;
        let handle = backend.open(PdfSource::Path(pdf_path)).unwrap();
        let res = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.4,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 0,
                    target_full_px: Some((238, 337)),
                },
            )
            .unwrap();
        assert_eq!((res.width, res.height), (238, 337));
        assert!(!res.is_preview);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hayro_supersample_2x_output_matches_target_1x_dimensions() {
        let dir = std::env::temp_dir().join(format!(
            "minote_hayro_ss_dims_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pdf_path = dir.join("sample.pdf");
        generate_sample_physics_pdf(&pdf_path).unwrap();

        let mut backend = HayroPdfBackend::new();
        let handle = backend.open(PdfSource::Path(pdf_path)).unwrap();

        // Backdrop 2Ã— crisp vs 1Ã— preview.
        let backdrop_ss = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.6,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 0,
                    target_full_px: Some((357, 505)),
                },
            )
            .unwrap();
        let backdrop_1x = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.6,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: true,
                    rotation_deg: 0,
                    target_full_px: Some((357, 505)),
                },
            )
            .unwrap();
        assert_eq!((backdrop_ss.width, backdrop_ss.height), (357, 505));
        assert_eq!(backdrop_ss.rgba_premul.len(), 357 * 505 * 4);
        assert!(!backdrop_ss.is_preview);
        assert!(backdrop_1x.is_preview);
        assert_ne!(backdrop_ss.rgba_premul, backdrop_1x.rgba_premul);

        // Tile 512Ã—512 crisp (2Ã—) vs preview (1Ã—).
        let tile = crate::backend::Tile {
            x: 0,
            y: 0,
            width: 512,
            height: 512,
        };
        let tile_ss = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 1.5,
                    tile: Some(tile),
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 0,
                    target_full_px: Some((893, 1263)),
                },
            )
            .unwrap();
        let tile_1x = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 1.5,
                    tile: Some(tile),
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: true,
                    rotation_deg: 0,
                    target_full_px: Some((893, 1263)),
                },
            )
            .unwrap();
        assert_eq!((tile_ss.width, tile_ss.height), (512, 512));
        assert_eq!(tile_ss.rgba_premul.len(), 512 * 512 * 4);
        assert!(!tile_ss.is_preview);
        assert_ne!(tile_ss.rgba_premul, tile_1x.rgba_premul);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hayro_supersample_2x_applies_reading_colors_after_downscale() {
        let dir = std::env::temp_dir().join(format!(
            "minote_hayro_ss_colors_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pdf_path = dir.join("sample.pdf");
        generate_sample_physics_pdf(&pdf_path).unwrap();

        let mut backend = HayroPdfBackend::new();
        let handle = backend.open(PdfSource::Path(pdf_path)).unwrap();

        let original = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.4,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 0,
                    target_full_px: Some((238, 337)),
                },
            )
            .unwrap();
        let mut expected_night = original.rgba_premul.clone();
        crate::reading::apply_reading_colors_to_premul_rgba(
            ReadingColors {
                preset: crate::reading::ReadingPreset::NightDark,
            },
            &mut expected_night,
        );

        let night = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.4,
                    tile: None,
                    reading_colors: ReadingColors {
                        preset: crate::reading::ReadingPreset::NightDark,
                    },
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 0,
                    target_full_px: Some((238, 337)),
                },
            )
            .unwrap();
        assert_eq!((night.width, night.height), (238, 337));
        assert_eq!(night.rgba_premul, expected_night);
        assert_ne!(night.rgba_premul, original.rgba_premul);
        let bg_idx = night.rgba_premul.len() - 4;
        assert_eq!(&night.rgba_premul[bg_idx..], &[28, 30, 34, 255]);
        assert!(
            night
                .rgba_premul
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px[0] > 180 && px[1] > 180 && px[2] > 180)
        );

        let mut expected_sepia = original.rgba_premul.clone();
        crate::reading::apply_reading_colors_to_premul_rgba(
            ReadingColors {
                preset: crate::reading::ReadingPreset::Sepia,
            },
            &mut expected_sepia,
        );
        let sepia = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.4,
                    tile: None,
                    reading_colors: ReadingColors {
                        preset: crate::reading::ReadingPreset::Sepia,
                    },
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 0,
                    target_full_px: Some((238, 337)),
                },
            )
            .unwrap();
        assert_eq!((sepia.width, sepia.height), (238, 337));
        assert_eq!(&sepia.rgba_premul[bg_idx..], &[248, 239, 218, 255]);
        assert_eq!(sepia.rgba_premul, expected_sepia);
        assert_ne!(sepia.rgba_premul, original.rgba_premul);
        assert!(
            sepia
                .rgba_premul
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px[0] < 90 && px[1] < 80 && px[2] < 70)
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn auto_pdf_backend_fallback_and_kind_parsing() {
        assert_eq!(PdfBackendKind::from_setting_str("Auto"), PdfBackendKind::Auto);
        assert_eq!(PdfBackendKind::from_setting_str("hayro"), PdfBackendKind::Hayro);
        assert_eq!(PdfBackendKind::from_setting_str("PDFIUM"), PdfBackendKind::Pdfium);
        assert_eq!(
            PdfBackendKind::from_setting_str("native_os"),
            PdfBackendKind::NativeOs
        );
        assert_eq!(
            PdfBackendKind::from_setting_str("unknown"),
            PdfBackendKind::Auto
        );
        assert_eq!(PdfBackendKind::Auto.as_setting_str(), "auto");
        assert_eq!(PdfBackendKind::Hayro.as_setting_str(), "hayro");
        assert_eq!(PdfBackendKind::Pdfium.as_setting_str(), "pdfium");
        assert_eq!(PdfBackendKind::NativeOs.as_setting_str(), "native_os");

        assert_eq!(AutoPdfBackend::available_backends(), vec!["auto", "hayro"]);
        for kind in [
            PdfBackendKind::Auto,
            PdfBackendKind::Hayro,
            PdfBackendKind::Pdfium,
            PdfBackendKind::NativeOs,
        ] {
            let b = AutoPdfBackend::with_kind(kind);
            assert_eq!(b.requested_kind(), kind);
            assert_eq!(b.active_backend_id(), "hayro");
        }
    }
