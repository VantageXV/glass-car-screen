//! Keeps this program and its browser behind the game wherever they want the processor at the same moment.

/// Everything started from here on is held to it too, also where the browser would raise its own parts.
#[cfg(windows)]
pub fn after_the_game() -> std::io::Result<()> {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> *mut c_void;
        fn SetInformationJobObject(job: *mut c_void, kind: i32, info: *const c_void, len: u32) -> i32;
        fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
    }

    /// JOBOBJECT_BASIC_LIMIT_INFORMATION
    #[repr(C)]
    #[derive(Default)]
    struct Limits {
        process_time: i64,
        job_time: i64,
        flags: u32,
        least_memory: usize,
        most_memory: usize,
        processes: u32,
        affinity: usize,
        priority: u32,
        scheduling: u32,
    }
    const PRIORITY_CLASS: u32 = 0x20;
    const BELOW_NORMAL: u32 = 0x4000;

    let limits = Limits { flags: PRIORITY_CLASS, priority: BELOW_NORMAL, ..Default::default() };
    // SAFETY: the structure is laid out as Windows describes it, and lives through the call. The job is left open.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null()
            || SetInformationJobObject(job, 2, (&raw const limits).cast(), size_of::<Limits>() as u32) == 0
            || AssignProcessToJobObject(job, GetCurrentProcess()) == 0
        {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn after_the_game() -> std::io::Result<()> {
    Ok(())
}
