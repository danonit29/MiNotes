//! Pluggable compositor backend abstraction for transitioning from
//! `tiny-skia` (CPU) to a future feature-gated `wgpu` / `vello` GPU backend.

use crate::cache::StaticPageCache;

use super::{CanvasRenderInput, render_canvas_cached_with_overscan_into};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CompositorKind {
    #[default]
    CpuTinySkia,
    /// Reserved for Phase 2 feature-gated WGSL/wgpu compositor (`shaders/*.wgsl`).
    Wgpu,
}

impl CompositorKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CpuTinySkia => "cpu_tiny_skia",
            Self::Wgpu => "wgpu",
        }
    }
}

/// Common interface implemented by CPU (`tiny-skia`) and future GPU (`wgpu`) compositors.
pub trait CompositorBackend {
    fn kind(&self) -> CompositorKind;

    fn render_frame(
        &self,
        input: &mut CanvasRenderInput<'_>,
        page_cache: &mut StaticPageCache,
        out_rgba: &mut Vec<u8>,
        unpremultiply_out: bool,
        overscan_logical: (f32, f32),
    ) -> (u32, u32, f32, f32);
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CpuTinySkiaBackend;

impl CompositorBackend for CpuTinySkiaBackend {
    fn kind(&self) -> CompositorKind {
        CompositorKind::CpuTinySkia
    }

    fn render_frame(
        &self,
        input: &mut CanvasRenderInput<'_>,
        page_cache: &mut StaticPageCache,
        out_rgba: &mut Vec<u8>,
        unpremultiply_out: bool,
        overscan_logical: (f32, f32),
    ) -> (u32, u32, f32, f32) {
        render_canvas_cached_with_overscan_into(
            input,
            page_cache,
            out_rgba,
            unpremultiply_out,
            overscan_logical,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compositor_backend_defaults_to_cpu_tiny_skia() {
        assert_eq!(CompositorKind::default(), CompositorKind::CpuTinySkia);
        assert_eq!(CpuTinySkiaBackend.kind().as_str(), "cpu_tiny_skia");
        assert_eq!(CompositorKind::Wgpu.as_str(), "wgpu");
    }
}
