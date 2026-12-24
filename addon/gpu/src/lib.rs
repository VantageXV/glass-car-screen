//! Stands in for LarpMoreBetter's `larp-gpu`, from outside of it: the car
//! screen's modules call the same functions here, and [`d3d`] puts the picture
//! on the game's texture through D3D12 itself. What an add-on cannot do or
//! know yet answers "none".

#![cfg(windows)]

pub mod d3d;
#[allow(dead_code)]
pub mod dashscreen;
mod host;
pub mod mips;
pub mod overlay;
mod texevents;

/// A model's buffers on the card.
pub(crate) mod pieces {
    pub(crate) use crate::d3d::pieces::again;
}

/// The shape of the game's window: what the add-on last saw of it.
static SHAPE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn set_output_shape(shape: f32) {
    SHAPE.store(shape.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// The shape of the game's picture, once its window is known.
pub fn output_shape() -> Option<f32> {
    let shape = f32::from_bits(SHAPE.load(std::sync::atomic::Ordering::Relaxed));
    (shape > 0.0).then_some(shape)
}

/// The blur of what is far away or very near: left out while the camera is at
/// a screen. The add-on asks [`held`] where the game sets the blur up.
pub mod dof {
    use std::sync::atomic::{AtomicBool, Ordering};

    static HELD: AtomicBool = AtomicBool::new(false);

    pub fn hold(off: bool) {
        if HELD.swap(off, Ordering::AcqRel) != off {
            tracing::info!(off, "depth of field: left out for the car screen");
        }
    }

    pub fn held() -> bool {
        HELD.load(Ordering::Acquire)
    }
}

pub mod hdr {
    /// Whether the game's own picture is HDR, by the setting it started with.
    pub fn hdr_presented() -> Option<bool> {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        Some(*ON.get_or_init(|| std::env::var("LARP_HDR").is_ok_and(|v| v.trim() == "1")))
    }
}

/// LarpMoreBetter fills textures on the card, before anything here sees them.
pub(crate) mod untile_sw4kb {
    pub(crate) fn background_enabled() -> bool {
        false
    }

    pub(crate) fn poll_completed() -> u64 {
        u64::MAX
    }
}
