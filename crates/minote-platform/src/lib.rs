#[cfg(not(target_os = "windows"))]
pub mod fallback;
#[cfg(target_os = "windows")]
pub mod windows;

use std::sync::OnceLock;

pub use minote_core::{PenEvent, PenInputProvider, PlatformCapabilities};

static CACHED_CAPABILITIES: OnceLock<PlatformCapabilities> = OnceLock::new();

#[must_use]
pub fn detect_platform_capabilities() -> PlatformCapabilities {
    *CACHED_CAPABILITIES.get_or_init(|| {
        #[cfg(target_os = "windows")]
        {
            windows::probe_capabilities()
        }
        #[cfg(not(target_os = "windows"))]
        {
            PlatformCapabilities {
                windows_ink_available: false,
                wintab_driver_detected: false,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::detect_platform_capabilities;

    #[test]
    fn detect_platform_capabilities_is_cached_and_stable() {
        let first = detect_platform_capabilities();
        let second = detect_platform_capabilities();
        assert_eq!(first, second);
    }
}
