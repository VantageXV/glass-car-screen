//! Keeps the game's depth of field off a car's screen while the camera is at
//! it. LarpMoreBetter's switch for that effect is out of reach, but the game
//! has one of its own: the effect's kind ([`KIND`]), which is 0 where there is
//! none, and is looked at wherever a frame would have it. So it is 0 for the
//! frames made at the screen, and what it was for the others.
//!
//! It is set where a frame's last passes begin, just before the first look at
//! it ([`FRAME`]), so that a frame has all of the effect or nothing. When the
//! picture's size changes ([`RESIZE`]) the effect's textures are made again
//! only if there is a kind, so there is one then.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use anyhow::{Result, bail};
use larp_loader::callhook::{self, Regs};

/// The effect: where the game has its address, and in it its kind.
const EFFECT: usize = 0x09e2_4e70;
const KIND: usize = 0x1b8;
/// More kinds than these the game does not know.
const KINDS: u32 = 8;
/// A call that only the function of a frame's last passes makes, before it
/// looks at the kind; and what it calls.
const FRAME: (usize, usize) = (0x017b_ddf1, 0x01fb_3dd0);
/// The call that makes the effect's textures again.
const RESIZE: (usize, usize) = (0x025f_36c3, 0x028e_8050);
/// Code that says all this: a look at the kind in [`FRAME`]'s function, the
/// question whether it is 0, and the look at it in [`RESIZE`]'s.
const SITES: [(usize, &[u8]); 3] = [
    (0x017b_e48a, &[0x48, 0x8b, 0x35, 0xdf, 0x69, 0x66, 0x08, 0x8b, 0x8e, 0xb8, 0x01, 0, 0, 0xe8]),
    (0x0000_6170, &[0x85, 0xc9, 0x0f, 0x95, 0xc0, 0xc3]),
    (0x028e_8050, &[0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0xcf, 0x8b, 0x89, 0xb8, 0x01, 0, 0]),
];

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The kind we took away; 0: none.
static TAKEN: AtomicU32 = AtomicU32::new(0);

/// Lets the game have the effect, or not.
fn set(has: bool) {
    // SAFETY: SITES say that this is where the game has it; it is made once.
    let effect = unsafe { (*((BASE.load(Ordering::Acquire) + EFFECT) as *const AtomicUsize)).load(Ordering::Acquire) };
    if effect == 0 {
        return;
    }
    // SAFETY: as the game reads it, on the thread that does.
    let kind = unsafe { &*((effect + KIND) as *const AtomicU32) };
    let now = kind.load(Ordering::Relaxed);
    if has {
        let was = TAKEN.swap(0, Ordering::Relaxed);
        if was != 0 && now == 0 {
            kind.store(was, Ordering::Relaxed);
            tracing::info!("depth of field: the game's again");
        }
    } else if (1..KINDS).contains(&now) {
        TAKEN.store(now, Ordering::Relaxed);
        kind.store(0, Ordering::Relaxed);
        tracing::info!(kind = now, "depth of field: off for the game's frames at the screen");
    }
}

unsafe extern "C" fn before_frame(_: *mut Regs) {
    set(!larp_gpu::dof::held());
}

unsafe extern "C" fn before_resize(_: *mut Regs) {
    set(true);
}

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
    BASE.store(base, Ordering::Release);
    // SAFETY: the caller's image; the calls go where they did, after ours. (The
    // first alone does no harm.)
    unsafe {
        callhook::redirect_call(base + RESIZE.0, base + RESIZE.1, before_resize)?;
        callhook::redirect_call(base + FRAME.0, base + FRAME.1, before_frame)
    }
}
