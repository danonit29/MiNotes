pub mod cache;
pub mod compositor;
pub mod draw;
pub mod paper;
pub mod text_draw;
pub mod tile_cache;

pub use cache::StaticPageCache;
pub use tile_cache::{CachedTileKey, LruTileCache, TileEntry};
pub use compositor::{
    CanvasFrame, CanvasRenderInput, OverlayCursor, PageExportOptions, compute_tight_thumbnail_size,
    render_canvas, render_canvas_cached_into, render_canvas_cached_with_overscan_into,
    render_cover_thumbnail, render_cover_thumbnail_with_assets, render_page_for_export,
    render_thumbnail, render_thumbnail_with_assets, render_tight_thumbnail_with_assets,
    render_viewport_cover_thumbnail, render_viewport_cover_thumbnail_with_assets,
    try_render_cover_thumbnail_with_assets, unpremultiply_rgba_in_place,
};
pub use draw::{probe_image_natural_size, rasterize_image_object_straight_rgba};
pub use text_draw::rasterize_text_object_straight_rgba;
