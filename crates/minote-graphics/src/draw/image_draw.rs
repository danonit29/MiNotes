//! Cached vector SVG/SVGZ (`resvg` + `usvg`) and raster image rendering for `ImageObject`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::UNIX_EPOCH;

use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, IntSize, LineCap, Mask, Paint, PathBuilder,
    Pixmap, PixmapPaint, Stroke as SkiaStroke, StrokeDash, Transform,
};

use minote_core::{ObjectId, PagePoint, PageTransform};
use minote_engine::ImageObject;

use super::overlay_draw::draw_object_highlight;

const MAX_CACHED_ASSETS: usize = 64;
const MAX_RASTER_DIM_PX: u32 = 2048;
const MAX_ASSET_FILE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone)]
enum CachedAsset {
    Svg(Arc<usvg::Tree>),
    Raster(Arc<Pixmap>),
}

struct AssetCacheEntry {
    key: PathBuf,
    len: u64,
    modified_nanos: u128,
    last_used: u64,
    asset: CachedAsset,
}

struct AssetRenderCache {
    font_resolver: usvg::FontdbResolver,
    entries: Vec<AssetCacheEntry>,
    seq: u64,
}

impl AssetRenderCache {
    fn new() -> Self {
        Self {
            font_resolver: usvg::FontdbResolver::system(),
            entries: Vec::new(),
            seq: 0,
        }
    }

    fn load_or_get(&mut self, path: &Path) -> Option<CachedAsset> {
        let meta = fs::metadata(path).ok()?;
        let len = meta.len();
        if len > MAX_ASSET_FILE_BYTES {
            return None;
        }
        let modified_nanos = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());

        self.seq = self.seq.wrapping_add(1);
        let seq = self.seq;

        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|e| e.key == path && e.len == len && e.modified_nanos == modified_nanos)
        {
            entry.last_used = seq;
            return Some(entry.asset.clone());
        }

        let bytes = fs::read(path).ok()?;
        let asset = decode_asset_bytes(path, &bytes, &self.font_resolver)?;

        self.entries.retain(|e| e.key != path);
        if self.entries.len() >= MAX_CACHED_ASSETS
            && let Some((evict_idx, _)) = self
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, e)| e.last_used)
        {
            self.entries.swap_remove(evict_idx);
        }
        self.entries.push(AssetCacheEntry {
            key: path.to_path_buf(),
            len,
            modified_nanos,
            last_used: seq,
            asset: asset.clone(),
        });
        Some(asset)
    }
}

static ASSET_CACHE: OnceLock<Mutex<AssetRenderCache>> = OnceLock::new();

fn asset_cache() -> &'static Mutex<AssetRenderCache> {
    ASSET_CACHE.get_or_init(|| Mutex::new(AssetRenderCache::new()))
}

fn decode_asset_bytes(
    path: &Path,
    bytes: &[u8],
    font_resolver: &usvg::FontdbResolver,
) -> Option<CachedAsset> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    if matches!(ext.as_str(), "svg" | "svgz") {
        let opt = usvg::Options {
            resources_dir: None,
            ..usvg::Options::default()
        };
        let resolvers = usvg::Resolvers {
            font: font_resolver,
            ..usvg::Resolvers::default()
        };
        let tree = usvg::Tree::from_data(bytes, &opt, &resolvers).ok()?;
        return Some(CachedAsset::Svg(Arc::new(tree)));
    }

    let dyn_img = image::load_from_memory(bytes).ok()?;
    let rgba = dyn_img.into_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let mut premul = rgba.into_raw();
    premultiply_rgba_in_place(&mut premul);
    let size = IntSize::from_wh(w, h)?;
    let pm = Pixmap::from_vec(premul, size)?;
    Some(CachedAsset::Raster(Arc::new(pm)))
}

fn premultiply_rgba_in_place(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = u16::from(px[3]);
        if a == 255 {
            continue;
        }
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
            continue;
        }
        px[0] = ((u16::from(px[0]) * a + 127) / 255) as u8;
        px[1] = ((u16::from(px[1]) * a + 127) / 255) as u8;
        px[2] = ((u16::from(px[2]) * a + 127) / 255) as u8;
    }
}

pub(crate) fn premul_to_straight_rgba(premul: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(premul.len());
    for px in premul.as_chunks::<4>().0 {
        let a = px[3];
        if a == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            out.extend_from_slice(px);
        } else {
            let a16 = u16::from(a);
            let unpremul = |c: u8| -> u8 {
                ((u16::from(c) * 255 + a16 / 2) / a16).min(255) as u8
            };
            out.extend_from_slice(&[unpremul(px[0]), unpremul(px[1]), unpremul(px[2]), a]);
        }
    }
    out
}

/// Resolves an archive-safe relative `asset_rel_path` strictly inside `assets_dir` (or its `doc_dir` parent).
pub(crate) fn resolve_safe_asset_path(assets_dir: &Path, rel_path: &str) -> Option<PathBuf> {
    let normalized = rel_path.trim().replace('\\', "/");
    if normalized.is_empty() || normalized.starts_with('/') || normalized.contains(':') {
        return None;
    }
    let mut parts = Vec::new();
    let mut rel_buf = PathBuf::new();
    for seg in normalized.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return None;
        }
        parts.push(seg);
        rel_buf.push(seg);
    }
    if parts.is_empty() {
        return None;
    }

    let c1 = assets_dir.join(&rel_buf);
    if c1.is_file() {
        return Some(c1);
    }
    if parts.len() >= 2 && parts[0] == "assets" {
        let mut stripped = PathBuf::new();
        for seg in &parts[1..] {
            stripped.push(seg);
        }
        let c2 = assets_dir.join(stripped);
        if c2.is_file() {
            return Some(c2);
        }
    }
    if assets_dir.file_name().is_some_and(|n| n == "assets")
        && let Some(parent) = assets_dir.parent()
    {
        let c3 = parent.join(rel_buf);
        if c3.is_file() {
            return Some(c3);
        }
    }
    None
}

fn load_cached_asset(path: &Path) -> Option<CachedAsset> {
    let Ok(mut cache) = asset_cache().lock() else {
        return None;
    };
    cache.load_or_get(path)
}

fn normalized_crop(crop_uv: [f32; 4]) -> [f32; 4] {
    let u0 = crop_uv[0].clamp(0.0, 1.0);
    let v0 = crop_uv[1].clamp(0.0, 1.0);
    let u1 = crop_uv[2].clamp(0.0, 1.0);
    let v1 = crop_uv[3].clamp(0.0, 1.0);
    let (a0, a1) = (u0.min(u1), u0.max(u1));
    let (b0, b1) = (v0.min(v1), v0.max(v1));
    if (a1 - a0) < 1e-3 || (b1 - b0) < 1e-3 {
        [0.0, 0.0, 1.0, 1.0]
    } else {
        [a0, b0, a1, b1]
    }
}

fn rotation_transform(rotation_rad: f32, cx: f32, cy: f32) -> Transform {
    if rotation_rad.abs() <= 1e-4 {
        Transform::identity()
    } else {
        Transform::from_rotate_at(rotation_rad.to_degrees(), cx, cy)
    }
}

fn rect_clip_mask(w: u32, h: u32, dst_rect: [f32; 4], rot_xf: Transform) -> Option<Mask> {
    let mut pb = PathBuilder::new();
    let x0 = dst_rect[0];
    let y0 = dst_rect[1];
    let x1 = x0 + dst_rect[2];
    let y1 = y0 + dst_rect[3];
    pb.move_to(x0, y0);
    pb.line_to(x1, y0);
    pb.line_to(x1, y1);
    pb.line_to(x0, y1);
    pb.close();
    let path = pb.finish()?;
    let mut mask = Mask::new(w, h)?;
    mask.fill_path(&path, FillRule::Winding, true, rot_xf);
    Some(mask)
}

fn draw_svg_tree(
    pixmap: &mut Pixmap,
    tree: &usvg::Tree,
    dst_rect: [f32; 4],
    crop_uv: [f32; 4],
    rotation_rad: f32,
) {
    let crop = normalized_crop(crop_uv);
    let is_cropped = crop[0] > 1e-4
        || crop[1] > 1e-4
        || crop[2] < 1.0 - 1e-4
        || crop[3] < 1.0 - 1e-4;

    let sw = tree.size().width().max(1.0);
    let sh = tree.size().height().max(1.0);
    let sx = dst_rect[2] / ((crop[2] - crop[0]) * sw);
    let sy = dst_rect[3] / ((crop[3] - crop[1]) * sh);
    let cx = dst_rect[0] + dst_rect[2] * 0.5;
    let cy = dst_rect[1] + dst_rect[3] * 0.5;
    let rot_xf = rotation_transform(rotation_rad, cx, cy);

    if !is_cropped {
        let xf = rot_xf.pre_concat(
            Transform::from_translate(dst_rect[0], dst_rect[1]).pre_scale(sx, sy),
        );
        resvg::render(tree, xf, &mut pixmap.as_mut());
        return;
    }

    let cw = (dst_rect[2].ceil() as u32).clamp(1, 4096);
    let ch = (dst_rect[3].ceil() as u32).clamp(1, 4096);
    let Some(mut scratch) = Pixmap::new(cw, ch) else {
        return;
    };
    let sub_x = crop[0] * sw;
    let sub_y = crop[1] * sh;
    let local_xf = Transform::from_translate(-sub_x * sx, -sub_y * sy).pre_scale(sx, sy);
    resvg::render(tree, local_xf, &mut scratch.as_mut());

    let paint = PixmapPaint {
        opacity: 1.0,
        blend_mode: BlendMode::SourceOver,
        quality: FilterQuality::Bilinear,
    };
    let dst_xf = rot_xf.pre_concat(Transform::from_translate(dst_rect[0], dst_rect[1]));
    pixmap.draw_pixmap(0, 0, scratch.as_ref(), &paint, dst_xf, None);
}

fn draw_raster_pixmap(
    pixmap: &mut Pixmap,
    src: &Pixmap,
    dst_rect: [f32; 4],
    crop_uv: [f32; 4],
    rotation_rad: f32,
) {
    let crop = normalized_crop(crop_uv);
    let is_cropped = crop[0] > 1e-4
        || crop[1] > 1e-4
        || crop[2] < 1.0 - 1e-4
        || crop[3] < 1.0 - 1e-4;

    let rw = (src.width() as f32).max(1.0);
    let rh = (src.height() as f32).max(1.0);
    let sx = dst_rect[2] / ((crop[2] - crop[0]) * rw);
    let sy = dst_rect[3] / ((crop[3] - crop[1]) * rh);
    let cx = dst_rect[0] + dst_rect[2] * 0.5;
    let cy = dst_rect[1] + dst_rect[3] * 0.5;
    let rot_xf = rotation_transform(rotation_rad, cx, cy);

    let tx = dst_rect[0] - crop[0] * rw * sx;
    let ty = dst_rect[1] - crop[1] * rh * sy;
    let img_xf = rot_xf.pre_concat(Transform::from_translate(tx, ty).pre_scale(sx, sy));
    let mask = if is_cropped {
        rect_clip_mask(pixmap.width(), pixmap.height(), dst_rect, rot_xf)
    } else {
        None
    };

    let paint = PixmapPaint {
        opacity: 1.0,
        blend_mode: BlendMode::SourceOver,
        quality: FilterQuality::Bilinear,
    };
    pixmap.draw_pixmap(0, 0, src.as_ref(), &paint, img_xf, mask.as_ref());
}

fn draw_missing_placeholder(pixmap: &mut Pixmap, dst_rect: [f32; 4], rotation_rad: f32) {
    let x0 = dst_rect[0];
    let y0 = dst_rect[1];
    let x1 = x0 + dst_rect[2];
    let y1 = y0 + dst_rect[3];
    let cx = x0 + dst_rect[2] * 0.5;
    let cy = y0 + dst_rect[3] * 0.5;
    let rot_xf = rotation_transform(rotation_rad, cx, cy);

    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y0);
    pb.line_to(x1, y1);
    pb.line_to(x0, y1);
    pb.close();
    if let Some(box_path) = pb.finish() {
        let mut fill_p = Paint::default();
        fill_p.set_color(Color::from_rgba8(140, 150, 165, 28));
        pixmap.fill_path(&box_path, &fill_p, FillRule::Winding, rot_xf, None);

        let mut stroke_p = Paint::default();
        stroke_p.set_color(Color::from_rgba8(120, 130, 145, 190));
        stroke_p.anti_alias = true;
        let st = SkiaStroke {
            width: 1.5,
            dash: StrokeDash::new(vec![6.0, 4.0], 0.0),
            line_cap: LineCap::Round,
            ..Default::default()
        };
        pixmap.stroke_path(&box_path, &stroke_p, &st, rot_xf, None);
    }

    let mut xp = PathBuilder::new();
    xp.move_to(x0 + 4.0, y0 + 4.0);
    xp.line_to(x1 - 4.0, y1 - 4.0);
    xp.move_to(x1 - 4.0, y0 + 4.0);
    xp.line_to(x0 + 4.0, y1 - 4.0);
    if let Some(cross) = xp.finish() {
        let mut stroke_p = Paint::default();
        stroke_p.set_color(Color::from_rgba8(140, 150, 165, 150));
        stroke_p.anti_alias = true;
        let st = SkiaStroke {
            width: 1.2,
            ..Default::default()
        };
        pixmap.stroke_path(&cross, &stroke_p, &st, rot_xf, None);
    }
}

/// Draws all image and SVG/SVGZ objects on a page.
pub(crate) fn draw_image_objects(
    pixmap: &mut Pixmap,
    images: &[ImageObject],
    selected_ids: &[ObjectId],
    xf: &PageTransform,
    assets_dir: Option<&Path>,
) {
    for img in images {
        if selected_ids.contains(&img.id) {
            draw_object_highlight(pixmap, img.rect_pt, xf);
        }
        let s0 = xf.page_to_screen(PagePoint::new(img.rect_pt[0], img.rect_pt[1]));
        let s1 = xf.page_to_screen(PagePoint::new(img.rect_pt[2], img.rect_pt[3]));
        let dst_x = s0.x.min(s1.x);
        let dst_y = s0.y.min(s1.y);
        let dst_w = (s1.x - s0.x).abs();
        let dst_h = (s1.y - s0.y).abs();
        if dst_w < 1.0 || dst_h < 1.0 {
            continue;
        }
        let dst_rect = [dst_x, dst_y, dst_w, dst_h];
        let cached = assets_dir
            .and_then(|dir| resolve_safe_asset_path(dir, &img.asset_rel_path))
            .and_then(|path| load_cached_asset(&path));
        match cached {
            Some(CachedAsset::Svg(tree)) => {
                draw_svg_tree(pixmap, &tree, dst_rect, img.crop_uv, img.rotation_rad);
            }
            Some(CachedAsset::Raster(src)) => {
                draw_raster_pixmap(pixmap, &src, dst_rect, img.crop_uv, img.rotation_rad);
            }
            None => draw_missing_placeholder(pixmap, dst_rect, img.rotation_rad),
        }
    }
}

/// Probes the natural width and height in pixels/units for SVG, SVGZ, PNG, JPEG, or WebP.
#[must_use]
pub fn probe_image_natural_size(path: &Path) -> Option<(f32, f32)> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    if matches!(ext.as_str(), "svg" | "svgz") {
        if let Some(CachedAsset::Svg(tree)) = load_cached_asset(path) {
            let sz = tree.size();
            return Some((sz.width().max(1.0), sz.height().max(1.0)));
        }
        return None;
    }

    if let Ok((w, h)) = image::image_dimensions(path)
        && w > 0
        && h > 0
    {
        return Some((w as f32, h as f32));
    }

    if let Some(CachedAsset::Raster(pm)) = load_cached_asset(path) {
        return Some((pm.width() as f32, pm.height() as f32));
    }
    None
}

/// Rasterizes an `ImageObject` (unrotated, with `crop_uv` applied) into straight RGBA8 pixels for PDF export.
#[must_use]
pub fn rasterize_image_object_straight_rgba(
    assets_dir: Option<&Path>,
    image: &ImageObject,
    dpi: f32,
) -> Option<(u32, u32, Vec<u8>)> {
    let path = resolve_safe_asset_path(assets_dir?, &image.asset_rel_path)?;
    let cached = load_cached_asset(&path)?;

    let w_pt = (image.rect_pt[2] - image.rect_pt[0]).abs();
    let h_pt = (image.rect_pt[3] - image.rect_pt[1]).abs();
    if w_pt < 1.0 || h_pt < 1.0 {
        return None;
    }
    let scale = (dpi / 72.0).clamp(0.5, 8.0);
    let mut w_px = (w_pt * scale).round().max(1.0);
    let mut h_px = (h_pt * scale).round().max(1.0);
    let max_dim = w_px.max(h_px);
    if max_dim > MAX_RASTER_DIM_PX as f32 {
        let shrink = MAX_RASTER_DIM_PX as f32 / max_dim;
        w_px = (w_px * shrink).round().max(1.0);
        h_px = (h_px * shrink).round().max(1.0);
    }
    let pw = (w_px as u32).clamp(1, MAX_RASTER_DIM_PX);
    let ph = (h_px as u32).clamp(1, MAX_RASTER_DIM_PX);
    let mut pm = Pixmap::new(pw, ph)?;
    let dst_rect = [0.0, 0.0, pw as f32, ph as f32];

    match cached {
        CachedAsset::Svg(tree) => draw_svg_tree(&mut pm, &tree, dst_rect, image.crop_uv, 0.0),
        CachedAsset::Raster(src) => draw_raster_pixmap(&mut pm, &src, dst_rect, image.crop_uv, 0.0),
    }

    Some((pw, ph, premul_to_straight_rgba(pm.data())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_svg_crimson_square_and_probes_natural_size() {
        let dir = std::env::temp_dir().join(format!("minote_svg_test_{}", ObjectId::new().0));
        let assets = dir.join("assets");
        fs::create_dir_all(&assets).unwrap();
        let svg_path = assets.join("badge.svg");
        fs::write(
            &svg_path,
            br##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80" viewBox="0 0 120 80">
  <rect x="0" y="0" width="120" height="80" fill="#D33240"/>
</svg>"##,
        )
        .unwrap();

        let (nw, nh) = probe_image_natural_size(&svg_path).expect("svg size");
        assert!((nw - 120.0).abs() < 0.1 && (nh - 80.0).abs() < 0.1);
        assert!(resolve_safe_asset_path(&assets, "../escape.svg").is_none());

        let img = ImageObject {
            id: ObjectId::new(),
            rect_pt: [10.0, 10.0, 130.0, 90.0],
            asset_rel_path: "assets/badge.svg".into(),
            crop_uv: [0.0, 0.0, 1.0, 1.0],
            rotation_rad: 0.0,
        };
        let mut pm = Pixmap::new(200, 140).unwrap();
        pm.fill(Color::WHITE);
        let xf = PageTransform {
            origin_x: 0.0,
            origin_y: 0.0,
            scale: 1.0,
            width_pt: 200.0,
            height_pt: 140.0,
            rotation_deg: 0,
        };
        draw_image_objects(&mut pm, std::slice::from_ref(&img), &[], &xf, Some(&assets));

        let center = pm.pixel(70, 50).expect("pixel inside rect");
        assert!(
            center.red() > 200 && center.green() < 70 && center.blue() < 80,
            "expected #D33240 pixel, got {:?}",
            center
        );

        let (rw, rh, rgba) =
            rasterize_image_object_straight_rgba(Some(&assets), &img, 144.0).expect("pdf raster");
        assert_eq!((rw, rh), (240, 160));
        assert_eq!(rgba.len(), 240 * 160 * 4);
        assert_eq!(&rgba[0..4], &[0xD3, 0x32, 0x40, 0xFF]);

        let _ = fs::remove_dir_all(&dir);
    }
}
