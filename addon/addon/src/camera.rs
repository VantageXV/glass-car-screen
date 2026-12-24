//! The place in the game's frame the car screen's modules work at: its camera
//! handoff. LarpMoreBetter has usually redirected that call to a routine of
//! its own (`first_person_fov`), and other builds may have; ours goes before
//! that and then on to it.
//!
//! While the screen is used the camera goes to it here (`larp_hle::carcam`),
//! in the game's own first-person view only. LarpMoreBetter's routine then
//! leaves the lens alone, for it is not the game's any more. How that view is
//! told ([`gameplay_lens`]) is `first_person_fov`'s (GPL-3.0-or-later).

use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Result, bail};
use larp_gpu::dashscreen::cost;
use larp_loader::callhook::{self, Regs};

pub const PUBLISH_CALL: usize = 0x00c6_cb20;

/// `lea rcx,[rsp+1d0h]` before the call.
const BEFORE: [u8; 8] = [0x48, 0x8d, 0x8c, 0x24, 0xd0, 1, 0, 0];
const STACK_FRAME: usize = 0x1d0;

const FOV: usize = 0x50;
const VIEW_STATE: usize = 0x0507_3c20;
const VIEW_VTABLE: usize = 0x065b_7d70;
const VIEW_MODE: usize = 0x98;
const GAMEPLAY_VTABLE: usize = 0x065b_6020;
const GAMEPLAY: usize = 0x099f_ece8;
const DIRECTOR: usize = 0x098c_14e8;
const DIRECTORS: usize = 0x098c_14f4;
const CAMERA: usize = 0x098c_1580;
const CAMERA_CLASS: usize = 0x098c_1590;
const CAMERAS: usize = 0x098c_15b4;

static BASE: AtomicUsize = AtomicUsize::new(0);

/// The lens of the game's own first-person view; none when another camera, or
/// more than one, makes the picture.
///
/// # Safety
/// Called at the handoff by the thread that makes it: the game holds what it
/// has chosen alive there, and has just written down which it is.
unsafe fn gameplay_lens(base: usize) -> Option<f32> {
    // SAFETY: the image's data, and the caller's promise for the rest; the
    // accessor takes nothing and returns the live view or null.
    unsafe {
        let word = |at: usize| (at as *const usize).read();
        let half = |at: usize| (at as *const u32).read();
        let director = word(base + DIRECTOR);
        let camera = word(base + CAMERA);
        let only = half(base + DIRECTORS) == 1
            && director != 0
            && director == word(base + GAMEPLAY)
            && half(base + CAMERAS) == 1
            && camera != 0
            && matches!(half(base + CAMERA_CLASS), 0x1f13_c983 | 0xa2e9_2989);
        if !only
            || word(director) != base + GAMEPLAY_VTABLE
            || half(director + 0x258) != 1
            || ((director + 0x25e) as *const u8).read() != 0
            || word(director + 0x238) != camera
            || word(director + 0x910) != camera
        {
            return None;
        }
        let view = std::mem::transmute::<usize, extern "C" fn() -> usize>(base + VIEW_STATE)();
        if view == 0 || word(view) != base + VIEW_VTABLE || half(view + VIEW_MODE) != 2 {
            return None;
        }
        Some(((director + 0x180 + FOV) as *const f32).read())
    }
}

unsafe extern "C" fn before_publish(regs: *mut Regs) {
    // (A fault here must not unwind into the game.)
    let _ = std::panic::catch_unwind(|| {
        cost::timed(cost::Step::Game, || {
            larp_hle::carradio::frame();
            larp_hle::cartv::frame();
            larp_hle::cardata::frame();
            larp_hle::carfn::frame();
            larp_hle::carmap::frame();
        });
        if !larp_hle::carcam::wanted() {
            return;
        }
        let base = BASE.load(Ordering::Acquire);
        // SAFETY: the registers the thunk saved, the return address last.
        let regs = unsafe { &*regs };
        let stack = std::ptr::addr_of!(regs.ret) as usize + size_of::<u64>();
        if base == 0 || regs.ret as usize != base + PUBLISH_CALL + 5 || regs.rcx as usize != stack + STACK_FRAME {
            return;
        }
        // SAFETY: at the handoff, called by the game.
        if unsafe { gameplay_lens(base) }.is_some() {
            // SAFETY: the caller's own frame on its stack, which is copied next.
            cost::timed(cost::Step::Camera, || unsafe { larp_hle::carcam::frame(regs.rcx as *mut f32) });
        } else {
            larp_hle::carcam::not_ours("this is not the game's own first-person view");
        }
    });
}

/// The code at the handoff; none if it can't be read.
pub fn code(base: usize) -> Option<[u8; 13]> {
    let mut there = [0; 13];
    larp_hle::read_into(base + PUBLISH_CALL - BEFORE.len(), &mut there).then_some(there)
}

/// # Safety
/// `base` is build 1.0.2.1's image.
pub unsafe fn install(base: usize) -> Result<()> {
    let site = base + PUBLISH_CALL;
    // SAFETY: the image's code.
    let code: [u8; 13] = unsafe { ((site - BEFORE.len()) as *const [u8; 13]).read() };
    if code[..8] != BEFORE || code[8] != 0xe8 {
        bail!("other code than expected where it hands on its camera: {code:02x?}");
    }
    let to = i32::from_le_bytes([code[9], code[10], code[11], code[12]]);
    let target = (site + 5).wrapping_add_signed(to as isize);
    BASE.store(base, Ordering::Release);
    // SAFETY: the caller's image; the call goes where it did, after ours.
    unsafe { callhook::redirect_call(site, target, before_publish) }
}
