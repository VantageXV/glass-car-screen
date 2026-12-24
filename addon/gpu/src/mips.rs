//! LarpMoreBetter's names for the game's textures ("handles"), and the copies
//! the pictures' modules ask for.

use std::sync::Arc;

use windows::Win32::Graphics::Direct3D12::D3D12_PLACED_SUBRESOURCE_FOOTPRINT;

use crate::host::PooledUpload;
use crate::texevents::Hosted;

pub(crate) enum Op {
    /// Per copy the level, the bytes in `buffer`, and the place in texels.
    Patch { into: Arc<Hosted>, buffer: Arc<PooledUpload>, copies: Vec<(u32, D3D12_PLACED_SUBRESOURCE_FOOTPRINT, [u32; 2])> },
}

/// A level as the card had it: rows of blocks, one behind the other.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub row_bytes: u32,
    pub bytes: Vec<u8>,
}

const HANDLE: u64 = 1 << 62;

/// Whether what the game keeps as a texture's memory is such a name.
pub const fn is_handle(value: u64) -> bool {
    value & HANDLE != 0
}

/// The largest level there is of the texture `handle` names. Waits: not for a
/// thread of the game's.
pub fn shown_image(handle: u64) -> Option<Image> {
    crate::d3d::slots::image(handle)
}

/// The game's heap of descriptors is told of at `at`: the first one's address,
/// the last one's end, and from one to the next.
pub fn views_are_told_at(at: usize) {
    crate::d3d::slots::game_keeps_it_at(at);
}
