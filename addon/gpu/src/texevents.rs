//! The textures the pictures go to: a car's, which is the game's, and ours in
//! its place ([`crate::dashscreen::glow`]).

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};

use windows::Win32::Graphics::Direct3D12::*;

use crate::host::PooledUpload;

const NONE: usize = usize::MAX;

pub(crate) struct Hosted {
    desc: D3D12_RESOURCE_DESC,
    /// None: the game's, by its number in [`crate::d3d`]: it is not kept alive.
    made: Option<ID3D12Resource>,
    pub(crate) id: u64,
    screen: AtomicUsize,
    /// The state it is in; only the thread that draws changes it.
    pub(crate) state: AtomicI32,
    /// Its largest level has been written: it can be shown.
    pub(crate) filled: AtomicBool,
}

thread_local! {
    /// The screen a texture of ours is being made for.
    static MAKING: Cell<usize> = const { Cell::new(NONE) };
}

/// Has the textures `f` makes be `screen`'s.
pub(crate) fn making<R>(screen: usize, f: impl FnOnce() -> R) -> R {
    MAKING.set(screen);
    let made = f();
    MAKING.set(NONE);
    made
}

impl Hosted {
    pub(crate) fn own(desc: D3D12_RESOURCE_DESC, made: ID3D12Resource) -> Arc<Self> {
        Self::new(desc, Some(made), 0, D3D12_RESOURCE_STATE_COPY_DEST)
    }

    pub(crate) fn titles(desc: D3D12_RESOURCE_DESC, id: u64, rest: D3D12_RESOURCE_STATES) -> Arc<Self> {
        Self::new(desc, None, id, rest)
    }

    fn new(desc: D3D12_RESOURCE_DESC, made: Option<ID3D12Resource>, id: u64, state: D3D12_RESOURCE_STATES) -> Arc<Self> {
        let screen = AtomicUsize::new(MAKING.get());
        Arc::new(Self { desc, made, id, screen, state: AtomicI32::new(state.0), filled: AtomicBool::new(false) })
    }

    pub(crate) fn desc(&self) -> &D3D12_RESOURCE_DESC {
        &self.desc
    }

    pub(crate) fn made(&self) -> Option<&ID3D12Resource> {
        self.made.as_ref()
    }

    pub(crate) fn set_screen(&self, screen: usize) {
        self.screen.store(screen, Ordering::Release);
    }

    pub(crate) fn screen(&self) -> Option<usize> {
        Some(self.screen.load(Ordering::Acquire)).filter(|&s| s != NONE)
    }

    /// (Only known once it has its bytes.)
    pub(crate) fn shown(&self) -> bool {
        true
    }

    pub(crate) fn untile_ready(&self, _: u64) -> bool {
        true
    }
}

/// Upload memory for `len` bytes: what holds it, where they begin in it, and
/// where to write them.
pub(crate) fn upload_memory(len: u64) -> Option<(Arc<PooledUpload>, u64, *mut u8)> {
    let made = PooledUpload::new(len)?;
    let data = made.data();
    Some((Arc::new(made), 0, data))
}
