//! Functions of Windows that the program itself (`larp.exe`) calls, answered
//! by ours first: its table of imported functions is changed, in memory only.
//! What was there before (Windows' own, or another add-on's) is called by
//! ours, so several add-ons work in a row.

use std::cell::Cell;
use std::ffi::{CStr, c_void};
use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryA};
use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};

thread_local! {
    /// Which of ours this thread is in, one bit each.
    static IN: Cell<u32> = const { Cell::new(0) };
}

/// A function of ours in the place of an imported one.
pub struct Hook {
    bit: u32,
    library: &'static CStr,
    name: &'static CStr,
    /// What the program would call without us.
    next: AtomicUsize,
    /// Windows' own.
    real: AtomicUsize,
}

/// One of ours at work on this thread.
pub struct Inside(u32);

impl Drop for Inside {
    fn drop(&mut self) {
        IN.with(|i| i.set(i.get() & !self.0));
    }
}

impl Hook {
    pub const fn new(bit: u32, library: &'static CStr, name: &'static CStr) -> Self {
        Self { bit: 1 << bit, library, name, next: AtomicUsize::new(0), real: AtomicUsize::new(0) }
    }

    /// Puts `ours` in place: whether the program imports the function.
    ///
    /// # Safety
    /// `ours` has the function's signature.
    pub unsafe fn install(&self, ours: *const ()) -> bool {
        let program = program();
        let name = self.name.to_bytes();
        // SAFETY: the program's own image, whose tables Windows has used.
        let slots = unsafe { slots(program.0, self.library.to_bytes(), name) };
        for &slot in &slots {
            // SAFETY: a place in the table, 8 bytes, aligned.
            let place = unsafe { &*(slot as *const AtomicUsize) };
            let old = place.load(Ordering::Acquire);
            // (A function that is only looked for at its first call has a
            // place inside the program until then, which would undo this.)
            if !(program.0..program.0 + program.1).contains(&old) && old != ours as usize {
                self.next.store(old, Ordering::Release);
            }
            let mut was = 0;
            // SAFETY: that place.
            unsafe {
                if VirtualProtect(slot as *const c_void, 8, PAGE_READWRITE, &mut was) == 0 {
                    return false;
                }
                place.store(ours as usize, Ordering::Release);
                VirtualProtect(slot as *const c_void, 8, was, &mut was);
            }
        }
        !slots.is_empty()
    }

    /// What `ours` calls: the one before, and Windows' own if that came back
    /// here. 0 if there is none. The function counts as at work until the
    /// guard is dropped.
    pub fn next(&self) -> (usize, Inside) {
        let within = IN.with(|i| i.replace(i.get() | self.bit)) & self.bit != 0;
        let next = self.next.load(Ordering::Acquire);
        // (The outer call clears the bit.)
        let guard = Inside(if within { 0 } else { self.bit });
        (if within || next == 0 { self.real() } else { next }, guard)
    }

    fn real(&self) -> usize {
        let known = self.real.load(Ordering::Acquire);
        if known != 0 {
            return known;
        }
        // SAFETY: names that end; the program has the library or would load it.
        let found = unsafe {
            let library = LoadLibraryA(self.library.as_ptr().cast());
            if library.is_null() { None } else { GetProcAddress(library, self.name.as_ptr().cast()) }
        };
        let found = found.map_or(0, |f| f as usize);
        self.real.store(found, Ordering::Release);
        found
    }
}

/// The program's image: where, and how long.
fn program() -> (usize, usize) {
    // SAFETY: the program itself, whose headers are there to read.
    unsafe {
        let base = GetModuleHandleW(std::ptr::null()) as usize;
        let head = base + (((base + 0x3c) as *const u32).read_unaligned()) as usize;
        (base, ((head + 24 + 56) as *const u32).read_unaligned() as usize)
    }
}

/// The places in the image's tables, of functions looked for at the start and
/// at their first call, that hold `library`'s function `name`. Windows' own
/// libraries go by several names, so those of `kernel32` count under any.
///
/// # Safety
/// `base` is a 64-bit program's image as Windows loaded it.
unsafe fn slots(base: usize, library: &[u8], name: &[u8]) -> Vec<usize> {
    let mut found = Vec::new();
    // SAFETY: the caller's image: all offsets are its own, and names end.
    unsafe {
        let half = |rva: usize| ((base + rva) as *const u32).read_unaligned() as usize;
        let text = |rva: usize| CStr::from_ptr((base + rva) as *const _).to_bytes();
        let directories = half(0x3c) + 24 + 112;
        // (which directory, the length of an entry, and where in it are the
        // library's name, the names and the functions)
        for (directory, long, its_name, names, functions) in [(1, 20, 12, 0, 16), (13, 32, 4, 16, 12)] {
            let mut entry = half(directories + 8 * directory);
            while entry != 0 && half(entry + its_name) != 0 {
                let from = text(half(entry + its_name));
                let ours = from.eq_ignore_ascii_case(library)
                    || library.eq_ignore_ascii_case(b"kernel32.dll") && from.to_ascii_lowercase().starts_with(b"api-ms-win-core-");
                let functions = half(entry + functions);
                let names = Some(half(entry + names)).filter(|&n| n != 0);
                for i in (0..).take_while(|_| ours && names.is_some()) {
                    let which = ((base + names.unwrap_or(0) + i * 8) as *const u64).read_unaligned();
                    if which == 0 {
                        break;
                    }
                    if which >> 63 == 0 && text(which as usize + 2) == name {
                        found.push(base + functions + i * 8);
                    }
                }
                entry += long;
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With the path of a `larp.exe` in LARP_EXE: all that is looked for is in its tables.
    #[test]
    fn larp_exe_imports_what_is_hooked() {
        use windows_sys::Win32::System::LibraryLoader::{DONT_RESOLVE_DLL_REFERENCES, LoadLibraryExA};
        let Ok(path) = std::env::var("LARP_EXE") else { return };
        let path = std::ffi::CString::new(path).unwrap();
        // SAFETY: a path that ends; its image is only read.
        let base = unsafe { LoadLibraryExA(path.as_ptr().cast(), std::ptr::null_mut(), DONT_RESOLVE_DLL_REFERENCES) } as usize;
        assert!(base != 0, "{}", std::io::Error::last_os_error());
        for (library, name) in [
            ("user32.dll", "GetAsyncKeyState"),
            ("user32.dll", "GetRawInputData"),
            ("kernel32.dll", "GetProcAddress"),
            ("kernel32.dll", "ReadFile"),
            ("kernel32.dll", "GetOverlappedResultEx"),
            ("kernel32.dll", "CloseHandle"),
            ("hid.dll", "HidD_GetAttributes"),
            ("xinput1_4.dll", "XInputGetState"),
        ] {
            // SAFETY: just loaded.
            let found = unsafe { slots(base, library.as_bytes(), name.as_bytes()) };
            println!("{name}: {:x?}", found.iter().map(|s| s - base).collect::<Vec<_>>());
            assert!(!found.is_empty(), "{name}");
        }
    }
}
