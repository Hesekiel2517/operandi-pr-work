//! Which device Cycles renders on: the user's Preferences > Rendering >
//! Render Device choice. It belongs to the machine, not the scene, so it is
//! one process-wide setting that every render (final, Preview, material
//! thumbnails) reads when it hands its settings to the library. A render
//! whose own settings say `gpu: false` (tests, CPU-only jobs) stays on the
//! CPU whatever the choice.
use std::sync::atomic::{AtomicU8, Ordering};

/// The user's render device choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceChoice {
    /// The best graphics card, skipping cards built into the processor
    /// (often slower than the processor itself); the CPU when none is left.
    #[default]
    Auto,
    /// Always the processor.
    Cpu,
    /// The best graphics card, built-in ones included; the CPU when there
    /// is no graphics card at all.
    Gpu,
}

/// `OcSettings.use_gpu` values (OC_DEVICE_* in operandi_cycles.h).
const OC_DEVICE_CPU: u32 = 0;
const OC_DEVICE_AUTO: u32 = 1;
const OC_DEVICE_GPU: u32 = 2;

static CHOICE: AtomicU8 = AtomicU8::new(0);

impl DeviceChoice {
    const ALL: [DeviceChoice; 3] = [DeviceChoice::Auto, DeviceChoice::Cpu, DeviceChoice::Gpu];

    fn index(self) -> u8 {
        DeviceChoice::ALL
            .iter()
            .position(|&c| c == self)
            .unwrap_or(0) as u8
    }

    /// The library's device code for a render whose settings allow a
    /// graphics card when `gpu_allowed`.
    pub fn ffi_code(self, gpu_allowed: bool) -> u32 {
        match (gpu_allowed, self) {
            (false, _) | (true, DeviceChoice::Cpu) => OC_DEVICE_CPU,
            (true, DeviceChoice::Auto) => OC_DEVICE_AUTO,
            (true, DeviceChoice::Gpu) => OC_DEVICE_GPU,
        }
    }
}

/// Set the choice every later render uses (the app sets it from its
/// preferences).
pub fn set_device_choice(choice: DeviceChoice) {
    CHOICE.store(choice.index(), Ordering::Relaxed);
}

/// The choice renders use now.
pub fn device_choice() -> DeviceChoice {
    let i = CHOICE.load(Ordering::Relaxed) as usize;
    DeviceChoice::ALL.get(i).copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_match_the_library() {
        assert_eq!(DeviceChoice::Auto.ffi_code(true), OC_DEVICE_AUTO);
        assert_eq!(DeviceChoice::Gpu.ffi_code(true), OC_DEVICE_GPU);
        assert_eq!(DeviceChoice::Cpu.ffi_code(true), OC_DEVICE_CPU);
        for c in DeviceChoice::ALL {
            assert_eq!(
                c.ffi_code(false),
                OC_DEVICE_CPU,
                "gpu: false always means the CPU"
            );
        }
    }

    #[test]
    fn index_round_trips() {
        for c in DeviceChoice::ALL {
            assert_eq!(DeviceChoice::ALL[c.index() as usize], c);
        }
    }
}
