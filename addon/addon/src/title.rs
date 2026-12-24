//! Finds the game's image in this process: the build that runs it maps it by
//! itself, so Windows has no name for it, or not the game's.

use std::time::{Duration, Instant};

use larp_hle::title_at;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
};

/// The start of build 1.0.2.1's hash, as the car screen's modules ask for it:
/// the image is known by its code here.
pub const BUILD: &str = "b99f876b74d4a77f";

pub fn find() -> Option<usize> {
    let (mut at, mut last) = (0x1_0000usize, 0);
    let mut about = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: a query of this process's memory, and a place for the answer.
    while unsafe { VirtualQuery(at as *const _, &mut about, size_of_val(&about)) } != 0 {
        let (from, owner) = (about.BaseAddress as usize, about.AllocationBase as usize);
        let there = about.State == MEM_COMMIT && about.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0;
        // (Its sections may be a block of memory each: the headers come first.)
        for base in [owner, from].into_iter().filter(|_| there) {
            if base != last && base & 0xffff == 0 {
                last = base;
                if title_at(base) {
                    return Some(base);
                }
            }
        }
        at = from.checked_add(about.RegionSize).filter(|&next| next > at)?;
    }
    None
}

/// How long the game may take to be there: some builds prepare it first, or ask
/// for something.
const PATIENCE: Duration = Duration::from_secs(30 * 60);
/// Its code has to be as it is for so long: the build that maps it has calls of
/// its own to put there.
const SETTLED: Duration = Duration::from_millis(200);

/// Whether the code at `at` can run, which is what a build allows last.
fn runs(at: usize) -> bool {
    let mut about = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: as in `find`.
    let known = unsafe { VirtualQuery(at as *const _, &mut about, size_of_val(&about)) } != 0;
    known && about.Protect & (PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY) != 0
}

/// Waits for the image and until its code can be changed; none if it never comes.
pub fn ready() -> Option<usize> {
    let began = Instant::now();
    let base = loop {
        if let Some(base) = find() {
            break base;
        }
        if began.elapsed() > PATIENCE {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let (mut last, mut since) = (None, Instant::now());
    while began.elapsed() < PATIENCE {
        let now = runs(base + crate::camera::PUBLISH_CALL).then(|| crate::camera::code(base)).flatten();
        if now != last {
            (last, since) = (now, Instant::now());
        } else if now.is_some() && since.elapsed() >= SETTLED {
            return Some(base);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}
