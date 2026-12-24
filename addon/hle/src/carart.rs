//! The pictures of the game's own radio stations, for the car screen program's
//! "now playing": each station's logo, read from the running game's loaded
//! texture. Kept in memory only, never in a file. Needs no mod; build 1.0.2.1
//! only.
//!
//! - The title's radio display has a texture's key for each station ([`LOGOS`],
//!   by the station's id). [`PICTURE_OF`] is its lookup of a key: 0, or an
//!   entry whose u16 at 6 is a record's number ([`RECORDS`], 16 bytes each: the
//!   texture at 0, its loaded levels at 12). A texture has its memory at 0x18,
//!   a handle of `larp_gpu::mips` here, and its format at 0x3f.
//! - Looked up on the title's thread ([`look`]), and read back from the card,
//!   decoded and sent on a thread of ours, which may wait ([`run`]).
//! - The program gets a picture once per connection, `CARART1 <id> <w> <h>`, a
//!   line end and RGBA, before a state names it ([`named`]).

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::car::read_into;
use crate::vehicle::ptr_ok;

const PICTURE_OF: usize = 0x04f6_6960;
const RECORDS: usize = 0x09c3_e108;

/// The code the places above were read from: the lookup, and a use of it that
/// goes on to the record.
const SITES: [(usize, &[u8]); 2] = [
    (PICTURE_OF, &[0x56, 0x48, 0x83, 0xec, 0x20, 0x65, 0x48, 0x8b, 0x04, 0x25, 0x58, 0, 0, 0, 0x48, 0x89]),
    (0x015b_e981, &[0x0f, 0xb7, 0x50, 0x06, 0x48, 0x8b, 0x0d, 0x7c, 0xf7, 0x67, 0x08, 0xc1, 0xe2, 0x04]),
];

/// Whether `there` is `code`, whose `mov rax, gs:[0x58]` the loader may have
/// made `call thunk; nop` (`larp_loader::tls`).
fn same(there: &[u8], code: &[u8]) -> bool {
    const LOAD: [u8; 9] = [0x65, 0x48, 0x8b, 0x04, 0x25, 0x58, 0, 0, 0];
    if there == code {
        return true;
    }
    let Some(at) = code.windows(LOAD.len()).position(|w| w == LOAD) else { return false };
    let end = at + LOAD.len();
    there.len() == code.len()
        && there[..at] == code[..at]
        && there[at] == 0xe8
        && there[at + 5..end] == [0x0f, 0x1f, 0x40, 0]
        && there[end..] == code[end..]
}

/// A station's id and its logo's key.
const LOGOS: [(u32, u64); 24] = [
    (0xf399_2334, 0xa9f0_c7e3_951a_62e2),
    (0xf208_2835, 0xe916_5d5e_f981_d091),
    (0x5869_fb39, 0xa583_2a72_153d_b6a1),
    (0xe3d4_f136, 0x1e30_9f2c_63ee_b493),
    (0xa9a6_5866, 0x1047_6346_47d2_64e3),
    (0xcbc0_2b72, 0x2e4e_face_3675_392e),
    (0x6c58_5bec, 0xc17c_29bf_cf53_a50c),
    (0x8929_0e4e, 0x3deb_a55f_48df_f63c),
    (0xbd3e_e99f, 0x2c53_5709_27dd_effb),
    (0xbd4f_1e73, 0xfd6b_f09d_b2ef_f2d0),
    (0xef31_c3e4, 0xde37_3e51_e225_568f),
    (0x1e46_dd6f, 0x126e_65a7_c502_2869),
    (0x0d1d_1def, 0xba05_ab4c_4eeb_3867),
    (0xfd09_4486, 0x4565_e746_0cd7_1e92),
    (0x2d31_ab60, 0xc5f0_175e_7adb_39d0),
    (0xcbec_b4f9, 0x105a_cb2a_26a0_e144),
    (0x52d5_c2c4, 0x998c_e7ca_f79b_6b77),
    (0x914c_61b6, 0x718d_c4e9_1203_7335),
    (0xcbca_9aa8, 0x16e5_aaf4_681f_32fd),
    (0xa7e5_57a1, 0xd7e0_5eff_c431_294a),
    (0xf7aa_5da0, 0xc176_ec7c_3d47_60fc),
    (0xc93a_6878, 0x0bec_ec32_ec86_8791),
    (0x8aa1_5692, 0x1f5a_153c_3603_3d58),
    (0xacbc_6409, 0x4359_c7f4_810a_61c7),
];

/// The least and most texels a side of a picture sent.
const SIDES: std::ops::RangeInclusive<u32> = 16..=1024;
/// From one look for a station's logo to the next, and how often it is read.
const AGAIN: Duration = Duration::from_secs(1);
const TRIES: u32 = 5;
/// The longest wait for the program.
const SLOW: Duration = Duration::from_secs(2);

struct Picture {
    wide: u32,
    high: u32,
    rgba: Vec<u8>,
}

/// A logo's texture in the title: the station's id, the texture's handle and
/// its format.
#[derive(Clone, Copy, Debug)]
struct Found {
    id: u32,
    handle: u64,
    format: u8,
}

struct State {
    /// The last look: for which station and when.
    looked: Option<(u32, Instant)>,
    /// To read, and to send.
    found: Option<Found>,
    wanted: Option<u32>,
    pictures: BTreeMap<u32, Arc<Picture>>,
    /// Reads that failed, by station.
    failed: BTreeMap<u32, u32>,
    /// The program's connection, 0 without one, and what it was sent: true,
    /// it took it.
    connection: u32,
    sent: BTreeMap<u32, bool>,
}

static STATE: Mutex<State> = Mutex::new(State {
    looked: None,
    found: None,
    wanted: None,
    pictures: BTreeMap::new(),
    failed: BTreeMap::new(),
    connection: 0,
    sent: BTreeMap::new(),
});
static WORK: Condvar = Condvar::new();
/// The image, 0 while there are no logos.
static BASE: AtomicUsize = AtomicUsize::new(0);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// `base`: where build 1.0.2.1 is mapped.
pub(crate) fn install(base: usize) {
    let other = SITES.iter().find(|(rva, code)| {
        let mut there = [0u8; 16];
        !(read_into(base + rva, &mut there[..code.len()]) && (same(&there[..code.len()], code) || crate::hands::same(base + rva, &there[..code.len()], code)))
    });
    if let Some((rva, _)) = other {
        tracing::warn!("car screen: unexpected code at title+{rva:#x}: no pictures of the radio's stations");
        return;
    }
    match std::thread::Builder::new().name("car screen station logos".into()).spawn(run) {
        Ok(_) => BASE.store(base, Ordering::Release),
        Err(e) => tracing::warn!(error = %e, "car screen: no thread for the stations' pictures"),
    }
}

/// The program is there (anew: it knows no picture), or gone.
pub(crate) fn connected(yes: bool) {
    static NUMBER: AtomicUsize = AtomicUsize::new(0);
    let mut s = state();
    s.connection = if yes { NUMBER.fetch_add(1, Ordering::Relaxed) as u32 + 1 } else { 0 };
    s.sent.clear();
    s.wanted = None;
}

/// The name of the picture of station `id`, once the program has it; else it
/// is sent if it is here.
pub(crate) fn named(id: u32) -> Option<String> {
    let mut s = state();
    match s.sent.get(&id) {
        Some(true) => return Some(name(id)),
        Some(false) => {}
        None if s.connection != 0 && s.pictures.contains_key(&id) => {
            s.wanted = Some(id);
            WORK.notify_all();
        }
        None => {}
    }
    None
}

fn name(id: u32) -> String {
    format!("{id:08x}")
}

/// Finds the logo of station `id`, which plays, unless it is here. On a
/// thread of the title's, during its frame, with none of its locks held.
pub(crate) fn look(id: u32) {
    if let Some(&(_, key)) = LOGOS.iter().find(|l| l.0 == id) {
        look_for(id, &[key]);
    }
}

/// Finds the picture that goes by `id`, unless it is here: the first of
/// `keys` that is loaded (`crate::ondemand`). Which of them the title knows, loaded or not; none
/// if it was not looked for. Else as [`look`].
pub(crate) fn look_for(id: u32, keys: &[u64]) -> Option<Option<usize>> {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return None;
    }
    {
        let mut s = state();
        let soon = s.looked.is_some_and(|(what, at)| what == id && at.elapsed() < AGAIN);
        if soon || s.pictures.contains_key(&id) || s.failed.get(&id).is_some_and(|&n| n >= TRIES) {
            return None;
        }
        s.looked = Some((id, Instant::now()));
    }
    // SAFETY: SITES says this is the image the lookup is of. It takes the
    // textures' own lock and only reads.
    let entry = |key: u64| unsafe { std::mem::transmute::<usize, extern "system" fn(u64) -> usize>(base + PICTURE_OF)(key) };
    let entries: Vec<usize> = keys.iter().map(|&k| entry(k)).collect();
    match entries.iter().find_map(|&e| texture(base, e)) {
        Some((handle, format)) => {
            state().found = Some(Found { id, handle, format });
            WORK.notify_all();
        }
        None => tracing::debug!(station = name(id), "car screen: the station's picture is not loaded now"),
    }
    Some(entries.iter().position(|&e| ptr_ok(e as u64)))
}

/// The handle and format of the texture an entry is of, if it is loaded.
fn texture(base: usize, entry: usize) -> Option<(u64, u8)> {
    fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
        let mut b = [0; N];
        read_into(at, &mut b).then_some(b)
    }
    let pointer = |at: usize| read(at).map(u64::from_le_bytes).filter(|&p| ptr_ok(p)).map(|p| p as usize);
    if !ptr_ok(entry as u64) {
        return None;
    }
    let number = usize::from(u16::from_le_bytes(read(entry + 6)?));
    let record = pointer(base + RECORDS)? + number * 16;
    if read::<1>(record + 12)? == [0] {
        return None;
    }
    let texture = pointer(record)?;
    let handle = u64::from_le_bytes(read(texture + 0x18)?);
    larp_gpu::mips::is_handle(handle).then_some((handle, read::<1>(texture + 0x3f)?[0]))
}

/// The thread that reads the pictures and sends them.
fn run() {
    loop {
        let mut s = state();
        while s.found.is_none() && s.wanted.is_none() {
            s = WORK.wait(s).unwrap_or_else(|e| e.into_inner());
        }
        let found = s.found.take().filter(|f| !s.pictures.contains_key(&f.id));
        let send = s.wanted.take().and_then(|id| Some((id, s.pictures.get(&id)?.clone(), s.connection)));
        drop(s);
        if let Some(f) = found {
            let picture = larp_gpu::mips::shown_image(f.handle).and_then(|i| decoded(f.format, i.width, i.height, i.row_bytes, &i.bytes));
            let mut s = state();
            match picture {
                Some(p) => {
                    tracing::info!(station = name(f.id), wide = p.wide, high = p.high, format = f.format, "car screen: the station's picture is here");
                    s.pictures.insert(f.id, Arc::new(p));
                }
                None => {
                    tracing::warn!(station = name(f.id), format = f.format, "car screen: the station's picture could not be read");
                    *s.failed.entry(f.id).or_default() += 1;
                }
            }
        }
        if let Some((id, picture, connection)) = send {
            let to = SocketAddr::from((Ipv4Addr::LOCALHOST, crate::carscreen::PICTURES));
            let end = TcpStream::connect_timeout(&to, SLOW).and_then(|to| give(to, id, &picture));
            match &end {
                Ok(()) => tracing::info!(station = name(id), "car screen: the program has the station's picture"),
                Err(e) => tracing::warn!(station = name(id), error = %e, "car screen: the program did not take the station's picture"),
            }
            let mut s = state();
            // (Not to a program that has come since.)
            if s.connection == connection {
                s.sent.insert(id, end.is_ok());
            }
        }
    }
}

/// Sends a picture and waits until the program has read it and hangs up.
fn give(mut to: TcpStream, id: u32, p: &Picture) -> io::Result<()> {
    to.set_write_timeout(Some(SLOW))?;
    to.set_read_timeout(Some(SLOW))?;
    to.write_all(format!("CARART1 {} {} {}\n", name(id), p.wide, p.high).as_bytes())?;
    to.write_all(&p.rgba)?;
    to.shutdown(std::net::Shutdown::Write)?;
    while to.read(&mut [0; 64])? != 0 {}
    Ok(())
}

/// A plain image of BC1 or BC7 blocks (title formats 0x47 and 0x62, and as
/// sRGB 0x48 and 0x63) as RGBA.
fn decoded(format: u8, wide: u32, high: u32, row_bytes: u32, blocks: &[u8]) -> Option<Picture> {
    let (long, decode): (usize, fn(&[u8], &mut [u8], usize)) = match format {
        0x47 | 0x48 => (8, bcdec_rs::bc1),
        0x62 | 0x63 => (16, bcdec_rs::bc7),
        _ => return None,
    };
    if !SIDES.contains(&wide) || !SIDES.contains(&high) || wide % 4 != 0 || high % 4 != 0 {
        return None;
    }
    let (w, h, row) = (wide as usize, high as usize, row_bytes as usize);
    if row < w / 4 * long || blocks.len() < row * (h / 4) {
        return None;
    }
    let pitch = w * 4;
    let mut rgba = vec![0; pitch * h];
    for (y, rows) in rgba.chunks_exact_mut(pitch * 4).enumerate() {
        for x in 0..w / 4 {
            decode(&blocks[y * row + x * long..][..long], &mut rows[x * 16..], pitch);
        }
    }
    Some(Picture { wide, high, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn each_station_has_a_logo_of_its_own() {
        let ids: std::collections::BTreeSet<u32> = LOGOS.iter().map(|l| l.0).collect();
        let keys: std::collections::BTreeSet<u64> = LOGOS.iter().map(|l| l.1).collect();
        assert_eq!((ids.len(), keys.len()), (LOGOS.len(), LOGOS.len()));
        assert_eq!(name(0x0d1d_1def), "0d1d1def");
    }

    #[test]
    fn the_loader_may_have_changed_the_lookup() {
        let code = SITES[0].1;
        let mut there = code.to_vec();
        assert!(same(&there, code));
        there[5..14].copy_from_slice(&[0xe8, 1, 2, 3, 4, 0x0f, 0x1f, 0x40, 0]);
        assert!(same(&there, code) && !same(&there, SITES[1].1));
        there[0] = 0xe9;
        assert!(!same(&there, code));
        assert!(!same(&[0; 14], SITES[1].1));
    }

    #[test]
    fn blocks_are_put_where_they_belong() {
        // BC1: a block of one colour each, red but for the second of the
        // second row (blue), and a last one with see-through texels.
        let block = |colour: u16| [&colour.to_le_bytes()[..], &[0; 6]].concat();
        let mut blocks: Vec<u8> = (0..16).flat_map(|i| block(if i == 5 { 0x001f } else { 0xf800 })).collect();
        blocks[15 * 8..].copy_from_slice(&[0, 0, 1, 0, 0xff, 0xff, 0xff, 0xff]);
        let p = decoded(0x47, 16, 16, 32, &blocks).unwrap();
        let at = |x: usize, y: usize| <[u8; 4]>::try_from(&p.rgba[(y * 16 + x) * 4..][..4]).unwrap();
        assert_eq!((p.wide, p.high, p.rgba.len()), (16, 16, 1024));
        assert_eq!((at(0, 0), at(3, 4), at(8, 7)), ([255, 0, 0, 255], [255, 0, 0, 255], [255, 0, 0, 255]));
        assert_eq!((at(4, 4), at(7, 7), at(15, 15)[3]), ([0, 0, 255, 255], [0, 0, 255, 255], 0));
        // BC7, mode 5 of one colour: white, wholly there.
        let mut white = [0u8; 16];
        let bits = 0x20u128 | ((1u128 << 58) - 1) << 8;
        white.copy_from_slice(&bits.to_le_bytes());
        let p = decoded(0x62, 16, 16, 64, &white.repeat(16)).unwrap();
        assert!(p.rgba.iter().all(|&b| b == 255));
        // Others, and too few bytes, are none.
        assert!(decoded(0x1c, 16, 16, 32, &blocks).is_none() && decoded(0x47, 16, 16, 32, &blocks[1..]).is_none());
        assert!(decoded(0x47, 8, 8, 16, &blocks).is_none() && decoded(0x47, 18, 16, 40, &[0; 400]).is_none());
    }

    #[test]
    fn a_picture_goes_whole_and_a_refusal_is_one() {
        let picture = Picture { wide: 16, high: 20, rgba: (0..16 * 20 * 4).map(|i| i as u8).collect() };
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let to = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let t = std::thread::spawn(move || {
            let mut got = Vec::new();
            l.accept().unwrap().0.read_to_end(&mut got).unwrap();
            got
        });
        give(to, 0xf7aa_5da0, &picture).unwrap();
        assert_eq!(t.join().unwrap(), [&b"CARART1 f7aa5da0 16 20\n"[..], &picture.rgba].concat());
    }

    #[test]
    fn a_picture_is_named_only_to_the_program_that_has_it() {
        let id = 1;
        connected(true);
        assert_eq!((named(id), state().wanted), (None, None));
        state().pictures.insert(id, Arc::new(Picture { wide: 16, high: 16, rgba: vec![0; 1024] }));
        assert_eq!((named(id), state().wanted.take()), (None, Some(id)));
        state().sent.insert(id, true);
        assert_eq!((named(id), state().wanted), (Some("00000001".into()), None));
        connected(false);
        assert_eq!((named(id), state().wanted), (None, None));
        connected(true);
        assert_eq!((named(id), state().wanted.take()), (None, Some(id)));
        // One that does not take it is not asked again and again.
        state().sent.insert(id, false);
        assert_eq!((named(id), state().wanted), (None, None));
    }
}
