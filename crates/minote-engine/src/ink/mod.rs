//! Core ink stroke data types, signal smoothing/resampling, and stateful stroke builder.

mod builder;
mod smoothing;
mod types;

pub use builder::StrokeBuilder;
pub use smoothing::{OneEuroFilter, catmull_rom_resample};
pub use types::{LaserTrailPoint, LiveStrokeState, Stroke, StrokePoint};
