//! Where the game keeps its descriptors, among which the pictures of its radio
//! stations are found ([`larp_gpu::mips::views_are_told_at`]).

use anyhow::{Result, bail};

/// The game's one heap of views, and in it where its descriptors are.
const HEAP: usize = 0x075e_7378;
const PLACE: usize = 0x20;
/// Where it is made, and where that place, its end and its step are kept.
const SITES: [(usize, &[u8]); 3] = [
    (0x05ca_bb28, &[0x48, 0x8d, 0x0d, 0x49, 0xb8, 0x93, 0x01, 0xc7, 0x44, 0x24, 0x20, 1, 0, 0, 0]),
    (0x01cf_3351, &[0x48, 0x89, 0x4e, 0x18, 0x48, 0x8b, 0x01, 0xff, 0x50, 0x48, 0x49, 0x89, 0xc6, 0x48, 0x89, 0x46, 0x20]),
    (0x01cf_336d, &[0x4c, 0x01, 0xf7, 0x48, 0x89, 0x7e, 0x28, 0x4c, 0x89, 0x66, 0x30]),
];

/// # Safety
/// `base` is build 1.0.2.1's image.
pub unsafe fn install(base: usize) -> Result<()> {
    for (rva, code) in SITES {
        // SAFETY: the image's code.
        let there = unsafe { std::slice::from_raw_parts((base + rva) as *const u8, code.len()) };
        if there != code {
            bail!("other code than expected at title+{rva:#x}: {there:02x?}");
        }
    }
    larp_gpu::mips::views_are_told_at(base + HEAP + PLACE);
    Ok(())
}
