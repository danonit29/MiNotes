//! Core ink stroke data types, signal smoothing/resampling, and stateful stroke builder.

mod builder;
mod sliding_window;
mod smoothing;
mod types;

pub use builder::StrokeBuilder;
pub use sliding_window::{
    MAX_UPSAMPLE_DIVISIONS, ModeledStrokePoint, RawStrokeSample, SlidingWindowConfig,
    SlidingWindowModeler, prediction_fade_opacity,
};
pub use smoothing::{OneEuroFilter, catmull_rom_resample};
pub use types::{LaserTrailPoint, LiveStrokeState, Stroke, StrokePoint};
