//! What a car's centre screen needs to know of the game (`LARP_DASH_SCREEN`):
//! the game's own time and weekday, whether the player is in a vehicle and
//! whether its engine runs. Read straight from build 1.0.2.1's memory by a
//! thread of ours, 20 times a second, with no mod and no script; nothing is
//! written. Handed to the screen's picture (`larp_gpu::dashscreen`), and four
//! times a second to a program on this PC ([`PORT`]), which is also told there
//! what the mouse does on the screen (`crate::carscreen`).
//!
//! Every read goes through the kernel (`ReadProcessMemory`), so that a pointer
//! the title just let go is a value not known, never a fault.
//!
//! Where the values are, from the title's code ([`SITES`]):
//! - The clock's getters (0x3ce30f0 to 0x3ce3150, what the script commands
//!   `GET_CLOCK_HOURS` and its like return) each load one field of [`CLOCK`]:
//!   weekday (0 is Sunday, as 0x51ace30 works it out), day, month (from 0),
//!   year, hour, minute, second.
//! - `SET_VEHICLE_ENGINE_ON` (0x1b8a940) takes the vehicle's component 0x12
//!   (0x50572a0); on (0x767660) sets bit 2 of its word at 0x10, off
//!   (0x5883d30) clears it.
//! - `GET_ENTITY_MODEL` (0x3c0a460, by 0xc51630) goes from the entity's model
//!   info, its pointer at 0x20, to the model's 64-bit id at 0x60.

use std::net::{Ipv4Addr, UdpSocket};
use std::time::{Duration, Instant};

use larp_gpu::dashscreen::{Car, DISPLAYS, Showing, Source, displays, picture_size, stand};

use crate::carradio::Radio;
use crate::carscreen;
use crate::vehicle::{
    BUILD_1_0_2_1, ENTITY_TYPE_PED, ENTITY_TYPE_VEHICLE, INVALID_HANDLE_IDX, LOCAL_PLAYER, PED_COMP_MAP, PED_COMP_POOLS,
    PED_COMP_STRIDE, PED_COMP_VEH_ALT, PED_COMP_VEHICLE, PED_IN_VEHICLE_BIT, ptr_ok,
};

/// The port on 127.0.0.1 the values go to, one JSON object a datagram.
pub const PORT: u16 = 47816;
/// How often the game is looked at, a picture may change, and the program is
/// told of the car.
const LOOK: Duration = Duration::from_millis(50);
/// (A picture: a little less than the program's own time between two, so
/// that none of them is missed.)
fn draw_every(fps: u32, in_vehicle: bool) -> Duration {
    // From outside the car it is small.
    Duration::from_millis(900) / if in_vehicle { fps } else { fps.min(8) }
}
const SEND: Duration = Duration::from_millis(250);
/// The same while the program shows it.
const SHOWN: Duration = Duration::from_millis(100);
/// And while nobody sees or hears the screen.
const ASLEEP: Duration = Duration::from_millis(1000);
/// How far from their car the player hears it, in metres: less to begin
/// than to end, so that it does not come and go.
pub(crate) const HEARS: [f32; 2] = [15.0, 20.0];
/// How long after they get out a distance that says "far" is not believed: until
/// the title has them stand beside the car (3 to 7 s were seen) their position is
/// some 30 m off.
const SETTLES: Duration = Duration::from_secs(12);
/// An entity's position.
const POSITION: usize = 0x70;
/// The thread's own steps while the mouse uses the screen, and else.
const STEP: [Duration; 2] = [Duration::from_millis(8), Duration::from_millis(16)];

const CLOCK: usize = 0x0ab5_cdc0;
const VEH_COMP_STRIDE: usize = 0x0abb_dfe4;
const VEH_COMP_MAP: usize = 0x0abb_dff0;
const VEH_COMP_POOLS: usize = 0x0abb_e000;
/// A vehicle's, for [`component`].
pub(crate) const VEH_TABLES: [usize; 3] = [VEH_COMP_STRIDE, VEH_COMP_MAP, VEH_COMP_POOLS];
/// Also its tanks' (`crate::cardata`).
pub(crate) const VEH_COMP_ENGINE: usize = 0x12;
const ENGINE_ON_BIT: u32 = 4;

/// The code the places above were read from: with other bytes there, this is
/// not the image they are of, and nothing is read.
const SITES: [(usize, &[u8]); 8] = [
    // The model info of an entity, and the id in it.
    (0xc5_1659, &[0x48, 0x8b, 0x40, 0x20, 0x48, 0x85, 0xc0, 0x74, 0x16, 0x8b, 0x48, 0x5c]),
    // The getters of the minute, the hour, the weekday and the day.
    (0x3ce_3120, &[0x8b, 0x05, 0xae, 0x9c, 0xe7, 0x06]),
    (0x3ce_3130, &[0x8b, 0x05, 0x9a, 0x9c, 0xe7, 0x06]),
    (0x3ce_3140, &[0x8b, 0x05, 0x7a, 0x9c, 0xe7, 0x06]),
    (0x3ce_3150, &[0x8b, 0x05, 0x6e, 0x9c, 0xe7, 0x06]),
    // The engine component: its tables and its slot.
    (0x505_72b4, &[0x0f, 0xaf, 0x0d, 0x29, 0x6d, 0xb6, 0x05, 0x48, 0x8b, 0x05, 0x2e, 0x6d, 0xb6, 0x05, 0x83, 0xc1, 0x12]),
    (0x505_72d1, &[0x48, 0x8b, 0x0d, 0x28, 0x6d, 0xb6, 0x05, 0x48, 0x0f, 0xaf, 0x81, 0x28, 0x01, 0x00, 0x00]),
    // On: bit 2 of the word at 0x10.
    (0x76_76de, &[0xf6, 0xc1, 0x04, 0x75, 0x14, 0x83, 0xc9, 0x04, 0x89, 0x4e, 0x10]),
];

/// Starts the reading thread if a car screen was asked for and the image is
/// build 1.0.2.1 (`blake3_hex`), mapped at `base`.
pub fn install(blake3_hex: &str, base: usize) {
    if !larp_gpu::dashscreen::enabled() {
        return;
    }
    let known = blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1)
        && SITES.iter().all(|(rva, code)| {
            let mut there = [0u8; 32];
            read_into(base + rva, &mut there[..code.len()]) && crate::hands::same(base + rva, &there[..code.len()], code)
        });
    if !known {
        tracing::warn!("dash screen: this is not the game build its clock and engine places are known for: the screen stays black");
        return;
    }
    let started = std::thread::Builder::new().name("car screen".into()).spawn(move || run(base));
    match started {
        Ok(_) => tracing::info!(port = PORT, "dash screen: reading the game's clock and the player's car"),
        Err(e) => {
            tracing::warn!(error = %e, "dash screen: no thread to read the game with: the screen stays black");
            return;
        }
    }
    if larp_gpu::dashscreen::source() == Some(Source::App) {
        carscreen::install();
        if crate::carradio::install(base) {
            crate::carsound::install(base);
            crate::carart::install(base);
            crate::cardata::install(base);
            crate::carfn::install(base);
            crate::cartv::install(base);
        }
    }
}

fn run(base: usize) {
    let since = Instant::now();
    let out = sender(PORT);
    if out.is_none() {
        tracing::warn!("dash screen: no socket, the values go to the screen only");
    }
    let tell = |s: &str| {
        if let Some(out) = &out {
            // Nobody listening is no error of ours.
            let _ = out.send(s.as_bytes());
        }
    };
    let mut said = None;
    let mut told = None;
    let mut now = None;
    let (mut looked, mut drew, mut sent, mut measured) = (None, None, None, None);
    // The player's last car with a screen, and whether they hear theirs.
    let mut last: Option<Theirs> = None;
    // The one the program is told of.
    let mut whose: Option<Theirs> = None;
    // The model of the one whose screens are drawn.
    let mut shown: Option<u64> = None;
    let mut hears = Hears::default();
    // They hear one with a screen.
    let mut near = false;
    // When the player got out.
    let mut left: Option<Instant> = None;
    let due = |last: &mut Option<Instant>, every: Duration| {
        let due = last.is_none_or(|t| t.elapsed() >= every);
        if due {
            *last = Some(Instant::now());
        }
        due
    };
    loop {
        let apps: [_; DISPLAYS] = std::array::from_fn(carscreen::picture);
        let app = &apps[0];
        if due(&mut looked, LOOK) || now.is_none() {
            let (car, model, at) = car(base);
            now = Some(car);
            let listed = model.is_some_and(larp_gpu::dashscreen::listed);
            crate::carcam::car(at.zip(model.filter(|_| listed)).map(|((at, handle), m)| (at, handle, crate::carbent::stands(base, handle, std::array::from_fn(|n| stand(m, n))))));
            if listed {
                carscreen::needed();
            }
            carscreen::can(usable(&car, model, carscreen::power(), app.is_some()), listed);
            carscreen::tidy();
            let name = model.and_then(larp_gpu::dashscreen::name);
            let theirs = at.map(|at| Theirs { at, listed: name.is_some(), name, model });
            if let Some(new) = theirs.filter(|t| t.listed) {
                last = Some(new);
            } else if last.is_some_and(|t| !there(t.at)) {
                last = None;
                tracing::info!("car screen: the car the player left is gone");
            }
            let theirs = if car.in_vehicle { theirs } else { last };
            whose = theirs.filter(|_| app.is_some());
            shown = theirs.filter(|t| t.listed).and_then(|t| t.model);
            // (Its screen may have been made larger since.)
            carscreen::want(std::array::from_fn(|n| shown.and_then(|m| picture_size(Some(m), n))));
            carscreen::screens(shown.map_or([false; DISPLAYS], displays));
            // (Getting in and out counts at once, the distance now and then.)
            if due(&mut measured, SEND) || hears.inside != car.in_vehicle || car.in_vehicle && hears.engine != car.engine {
                let on = if car.in_vehicle { car.engine } else { theirs.and_then(|t| engine(base, t.at.1)).unwrap_or(false) };
                let far = if car.in_vehicle { Some(0.0) } else { theirs.filter(|_| on).and_then(|t| apart(base, t.at.0)) };
                if car.in_vehicle || !hears.inside && left.is_none() {
                    left = None;
                } else if hears.inside {
                    left = Some(Instant::now());
                }
                let new = hears.next(car.in_vehicle, on, far, left.is_some_and(|t| t.elapsed() < SETTLES));
                if new != hears {
                    tracing::info!(hears = new.yes, engine = on, inside = car.in_vehicle, metres = ?far.map(f32::sqrt), "car screen: whether the player hears their car");
                    hears = new;
                }
            }
            near = hears.yes && theirs.is_some_and(|t| t.listed);
            let awake = near && carscreen::power();
            crate::cardata::at(whose.filter(|_| awake).map(|t| t.at));
            // (Also with the engine off.)
            crate::carfn::at(whose.map(|t| t.at), at);
            crate::carradio::at(crate::carradio::Place {
                car: theirs.filter(|t| t.listed).map(|t| t.at),
                inside: car.in_vehicle,
                usable: awake && app.is_some(),
            });
            if !car.in_vehicle {
                now = Some(Car { engine: hears.engine, near: hears.yes, ..car });
            }
            // In the log, each time the car or its engine changes.
            let state = (car.in_vehicle, car.engine, model);
            if said.replace(state) != Some(state) {
                let id = model.map_or("unknown".to_owned(), |m| format!("{m:016x}"));
                tracing::info!(in_vehicle = car.in_vehicle, engine = car.engine, model = id, minutes = ?car.minutes, day = ?car.day, "dash screen: the player's car");
                // (It may be one of theirs: its id is what the list needs.)
                if model.is_some() && !listed {
                    tracing::info!(model = id, textures = ?larp_gpu::dashscreen::loaded(), "dash screen: a car not on the list, with these cars' textures on the card");
                }
            }
        }
        let Some(car) = &now else { continue };
        carscreen::take().iter().for_each(|s| tell(s));
        let every = draw_every(carscreen::fps(), car.in_vehicle);
        let on = carscreen::On::now(near);
        if due(&mut drew, every) {
            // (Off, as with the engine off.)
            let car = Car { engine: car.engine && (on.show || on.tip), ..*car };
            let pointer = carscreen::pointer();
            let showing: [Showing; DISPLAYS] = std::array::from_fn(|n| Showing {
                app: apps[n].as_deref(),
                on: carscreen::shows(n),
                pointer: pointer.filter(|p| p.0 == n).map(|p| p.1),
            });
            larp_gpu::dashscreen::show(&car, since.elapsed(), shown, &showing, carscreen::gauges(), carscreen::brightness());
        }
        // (Its use at once: the program draws its hints by it.)
        let awake = on.show || on.tip;
        let radio = crate::carradio::state().filter(|_| awake);
        let art = radio.as_ref().filter(|r| r.on).and_then(|r| crate::carart::named(crate::ondemand::picture(r.id)));
        let demand = crate::ondemand::told().filter(|_| awake);
        let tv = crate::cartv::told().filter(|_| awake);
        let works = whose.and_then(|t| crate::carfn::told(t.at));
        let state = (carscreen::panel(), carscreen::labels(), radio, on, art, larp_gpu::hdr::hdr_presented(), works, demand, tv);
        if due(&mut sent, if !awake { ASLEEP } else if app.is_some() { SHOWN } else { SEND }) || told.as_ref() != Some(&state) {
            let data = whose.filter(|_| awake).and_then(|t| crate::cardata::told(base, t.at, t.name));
            let model = whose.filter(|_| awake).and_then(|t| t.model);
            let data = with_gauges(data, model.and_then(larp_gpu::dashscreen::gauges));
            let data = with_sizes(data, model.and_then(larp_gpu::dashscreen::first_sizes));
            let all = with_hdr(message(car, state.3, state.0, &state.1, state.2.as_ref(), state.4.as_deref(), data.as_deref()), state.5);
            let all = crate::ondemand::with_demand(crate::carfn::with_fn(all, state.6.as_deref()), state.7.as_deref());
            tell(&crate::cartv::with_tv(all, state.8.as_deref()));
            told = Some(state);
        }
        // (Not past the next picture's time.)
        let next = drew.map_or(every, |t: Instant| every.saturating_sub(t.elapsed()));
        let step = STEP[usize::from(!carscreen::on())];
        std::thread::sleep(if app.is_some() && awake { step.min(next).max(Duration::from_millis(1)) } else { step });
    }
}

/// A car of the player's: its address and handle, and whether it has a screen
/// known here.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Theirs {
    at: (usize, u32),
    listed: bool,
    name: Option<&'static str>,
    model: Option<u64>,
}

/// Whether the player hears their car: its engine runs, and they are in it or
/// near.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Hears {
    yes: bool,
    inside: bool,
    engine: bool,
    /// A distance was near since they got out.
    settled: bool,
}

impl Hears {
    /// `far`: the square of the distance, none if it is not known. `just`: they
    /// got out a moment ago ([`SETTLES`]).
    fn next(self, inside: bool, engine: bool, far: Option<f32>, just: bool) -> Self {
        let within = |m: f32| far.is_some_and(|d| d <= m * m);
        let settled = !inside && (self.settled || within(HEARS[0]) || !just);
        Self { yes: engine && (inside || !settled || within(HEARS[usize::from(self.yes)])), inside, engine, settled }
    }
}

/// Whether the vehicle is still the one with this handle.
pub(crate) fn there((vehicle, handle): (usize, u32)) -> bool {
    read::<1>(vehicle + 0x30) == Some([ENTITY_TYPE_VEHICLE]) && read_u32(vehicle + 0x9c) == Some(handle)
}

/// A place as the title keeps it (0x4dc3790): x and y are within a sector of
/// 32 m, whose two numbers (i16) come after z.
pub(crate) fn unpacked(b: &[u8; 16]) -> [f32; 3] {
    let v = |i: usize| f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let sector = |i: usize| f32::from(i16::from_le_bytes([b[i], b[i + 1]])) * 32.0;
    [v(0) + sector(12), v(4) + sector(14), v(8)]
}

/// Where an entity is in the world.
pub(crate) fn position(entity: usize) -> Option<[f32; 3]> {
    read(entity + POSITION).map(|b| unpacked(&b))
}

/// The square of the distance between the player and an entity.
pub(crate) fn apart(base: usize, entity: usize) -> Option<f32> {
    let (a, b) = (position(pointer(base + LOCAL_PLAYER)?)?, position(entity)?);
    let far = (0..3).map(|i| (a[i] - b[i]) * (a[i] - b[i])).sum::<f32>();
    far.is_finite().then_some(far)
}

/// Whether the player can use the car's screen, and if not, why.
fn usable(car: &Car, model: Option<u64>, power: bool, picture: bool) -> Result<(), &'static str> {
    if !car.in_vehicle {
        Err("the player is in no car")
    } else if !model.is_some_and(larp_gpu::dashscreen::listed) {
        Err("this car has no screen known here")
    } else if !car.engine {
        Err(carscreen::ENGINE_OFF)
    } else if !power {
        Err(carscreen::IS_OFF)
    } else if !picture {
        Err(carscreen::lacking())
    } else {
        Ok(())
    }
}

/// A socket that only ever sends to `port` on this PC, and never waits.
fn sender(port: u16) -> Option<UdpSocket> {
    let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    s.set_nonblocking(true).ok()?;
    s.connect((Ipv4Addr::LOCALHOST, port)).ok()?;
    Some(s)
}

/// `{"v":1,"min":845,"day":2,"engine":true,"invehicle":true,"hear":true,"power":true,"show":true,"tip":false,"panel":"","labels":{"select":"A"},"radio":{"on":true,"station":"x","title":"","artist":""}}`;
/// a value not known is left out. `hear`, `power`, `show`, `tip`:
/// [`carscreen::On`], `panel`:
/// [`carscreen::panel`], `labels`: [`carscreen::labels`], `data`:
/// `crate::cardata`'s, under `"car"`.
fn message(car: &Car, on: carscreen::On, panel: &str, labels: &[(&str, &str)], radio: Option<&Radio>, art: Option<&str>, data: Option<&str>) -> String {
    let labels: Vec<String> = labels
        .iter()
        .map(|(what, name)| (what, name.chars().filter(|c| !c.is_control() && !matches!(c, '"' | '\\')).collect::<String>()))
        .map(|(what, name)| format!("\"{what}\":\"{name}\""))
        .collect();
    let labels = labels.join(",");
    let text = |t: &str| t.chars().filter(|c| !c.is_control()).collect::<String>().replace('\\', "\\\\").replace('"', "\\\"");
    let radio = radio.map_or_else(String::new, |r| match r.on {
        false => ",\"radio\":{\"on\":false}".to_owned(),
        true => {
            let art = art.map_or_else(String::new, |a| format!(",\"art\":\"{a}\""));
            format!(",\"radio\":{{\"on\":true,\"station\":\"{}\",\"title\":\"{}\",\"artist\":\"{}\"{art}}}", text(&r.station), text(&r.title), text(&r.artist))
        }
    });
    let data = data.map_or_else(String::new, |d| format!(",\"car\":{d}"));
    let field = |name: &str, v: Option<u32>| v.map(|v| format!("\"{name}\":{v},")).unwrap_or_default();
    format!(
        "{{\"v\":1,{3}{4}\"engine\":{5},\"invehicle\":{6},\"hear\":{0},\"power\":{1},\"show\":{0},\"tip\":{2},\"panel\":\"{panel}\",\"labels\":{{{labels}}}{radio}{data}}}",
        on.show,
        on.power,
        on.tip,
        field("min", car.minutes),
        field("day", car.day),
        car.engine,
        car.in_vehicle
    )
}

/// `message` with whether the game's own picture is HDR now, `"hdr":false`, if
/// that is known: the program puts HDR video back to SDR by it.
fn with_hdr(message: String, hdr: Option<bool>) -> String {
    match (hdr, message.strip_prefix('{')) {
        (Some(hdr), Some(rest)) => format!("{{\"hdr\":{hdr},{rest}"),
        _ => message,
    }
}

/// `data` with where the dials are on the picture for the gauges:
/// `"gauges":[lx,ly,lr,rx,ry,rr,x0,y0,x1,y1]` ([`larp_gpu::dashscreen::gauges`]), and
/// the smaller ones if there are: `"small":[lx,ly,lr,rx,ry,rr]`.
fn with_gauges(data: Option<String>, gauges: Option<([u32; 10], Option<[u32; 6]>)>) -> Option<String> {
    let Some((g, small)) = gauges else { return data };
    let small = small.map(|s| format!("\"small\":[{}],", s.map(|v| v.to_string()).join(","))).unwrap_or_default();
    let rest = data.as_deref().and_then(|d| d.strip_prefix('{')).unwrap_or("}");
    let comma = if rest == "}" { "" } else { "," };
    Some(format!("{{{small}\"gauges\":[{}]{comma}{rest}", g.map(|v| v.to_string()).join(",")))
}

/// `data` with how large its screens' pictures are by themselves:
/// `"sizes":[1232,608,0,0,1000,344]`, width and height of each, 0 for none.
fn with_sizes(data: Option<String>, sizes: Option<[Option<(u32, u32)>; DISPLAYS]>) -> Option<String> {
    let Some(all) = sizes else { return data };
    let rest = data.as_deref().and_then(|d| d.strip_prefix('{')).unwrap_or("}");
    let comma = if rest == "}" { "" } else { "," };
    let all = all.map(|s| s.unwrap_or_default()).map(|(w, h)| format!("{w},{h}")).join(",");
    Some(format!("{{\"sizes\":[{all}]{comma}{rest}"))
}

/// The car, its model's id, and its address and handle.
fn car(base: usize) -> (Car, Option<u64>, Option<(usize, u32)>) {
    let clock = clock(base);
    let vehicle = vehicle(base);
    let car = Car {
        minutes: clock.map(|c| c.0),
        day: clock.and_then(|c| c.1),
        in_vehicle: vehicle.is_some(),
        near: false,
        engine: vehicle.and_then(|v| engine(base, v.1)).unwrap_or(false),
    };
    (car, vehicle.and_then(|v| v.2), vehicle.map(|v| (v.0, v.1)))
}

pub fn read_into(at: usize, to: &mut [u8]) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut done = 0;
    // SAFETY: `to` is writable for its length; the kernel checks `at`.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, to.as_mut_ptr().cast(), to.len(), &mut done) };
    ok != 0 && done == to.len()
}

pub(crate) fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
    let mut b = [0; N];
    read_into(at, &mut b).then_some(b)
}

pub(crate) fn read_u32(at: usize) -> Option<u32> {
    read(at).map(u32::from_le_bytes)
}

fn read_u64(at: usize) -> Option<u64> {
    read(at).map(u64::from_le_bytes)
}

pub(crate) fn pointer(at: usize) -> Option<usize> {
    read_u64(at).filter(|&p| ptr_ok(p)).map(|p| p as usize)
}

/// The game's minute of the day, and its weekday if that fits its date.
fn clock(base: usize) -> Option<(u32, Option<u32>)> {
    // Twice alike, or the title was writing it.
    let raw = read::<24>(base + CLOCK)?;
    if read::<24>(base + CLOCK)? != raw {
        return clock_of(&read::<24>(base + CLOCK)?);
    }
    clock_of(&raw)
}

fn clock_of(raw: &[u8; 24]) -> Option<(u32, Option<u32>)> {
    let v: [u32; 6] = std::array::from_fn(|i| u32::from_le_bytes(std::array::from_fn(|k| raw[i * 4 + k])));
    let [weekday, day, month, year, hour, minute] = v;
    // (All zeros until the title has set it: no date has day 0.)
    if hour > 23 || minute > 59 || !(1..=31).contains(&day) || month > 11 || !(1970..3000).contains(&year) {
        return None;
    }
    Some((hour * 60 + minute, (weekday == weekday_of(year, month, day)).then_some(weekday)))
}

/// The weekday of a date (Sakamoto), `month` from 0; 0 is Sunday.
fn weekday_of(year: u32, month: u32, day: u32) -> u32 {
    let y = if month < 2 { year - 1 } else { year };
    (y + y / 4 - y / 100 + y / 400 + [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][month as usize] + day) % 7
}

/// The vehicle the player is in: its address, its handle, and its model's id.
fn vehicle(base: usize) -> Option<(usize, u32, Option<u64>)> {
    let kind = |entity: usize| read::<1>(entity + 0x30).map(|b| b[0]);
    let player = pointer(base + LOCAL_PLAYER).filter(|&p| kind(p) == Some(ENTITY_TYPE_PED))?;
    let handle = read_u32(player + 0x9c)?;
    if handle & 0x003e_0000 != 0x0006_0000 {
        return None;
    }
    let part = |slot| component(base, [PED_COMP_STRIDE, PED_COMP_MAP, PED_COMP_POOLS], handle, slot);
    let is_vehicle = |v: &usize| kind(*v) == Some(ENTITY_TYPE_VEHICLE);
    let first = || {
        let c = part(PED_COMP_VEHICLE)?;
        (read_u32(c + 0x10)? & PED_IN_VEHICLE_BIT != 0).then_some(())?;
        pointer(c + 0x898).filter(is_vehicle)
    };
    let other = || {
        let c = part(PED_COMP_VEH_ALT)?;
        (read::<1>(c + 0xdb2)?[0] & 1 != 0).then_some(())?;
        pointer(c + 0xda0).filter(is_vehicle)
    };
    let v = first().or_else(other)?;
    let model = pointer(v + 0x20).and_then(|info| read_u64(info + 0x60)).filter(|&m| m != 0);
    Some((v, read_u32(v + 0x9c)?, model))
}

/// Whether the engine of the vehicle with this handle runs.
pub(crate) fn engine(base: usize, vehicle: u32) -> Option<bool> {
    if vehicle & 0x003e_0000 != 0x0004_0000 {
        return None;
    }
    let c = component(base, VEH_TABLES, vehicle, VEH_COMP_ENGINE)?;
    Some(read_u32(c + 0x10)? & ENGINE_ON_BIT != 0)
}

/// Component `slot` of the entity `handle`, from its kind's tables (stride,
/// map, pools).
pub(crate) fn component(base: usize, tables: [usize; 3], handle: u32, slot: usize) -> Option<usize> {
    let index = (handle & INVALID_HANDLE_IDX) as usize;
    let stride = read_u32(base + tables[0])? as usize;
    if index == INVALID_HANDLE_IDX as usize || !(1..=512).contains(&stride) || slot >= stride {
        return None;
    }
    let map = read_u64(base + tables[1])? as usize;
    let pools = pointer(base + tables[2])?;
    let place = u16::from_le_bytes(read(map.checked_add((index * stride + slot) * 2)?)?);
    if place == 0xffff {
        return None;
    }
    let pool = pointer(pools + slot * 16)?;
    let size = read_u64(pools + slot * 16 + 8)?;
    (1..=0x4_0000).contains(&size).then(|| pool + usize::from(place) * size as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(v: [u32; 6]) -> [u8; 24] {
        std::array::from_fn(|i| v[i / 4].to_le_bytes()[i % 4])
    }

    #[test]
    fn the_clock_is_the_games_and_a_weekday_that_does_not_fit_is_left_out() {
        // Tuesday, 22 December 2026, 14:05.
        assert_eq!(clock_of(&raw([2, 22, 11, 2026, 14, 5])), Some((845, Some(2))));
        assert_eq!(clock_of(&raw([3, 22, 11, 2026, 14, 5])), Some((845, None)));
        assert_eq!(clock_of(&raw([0; 6])), None);
        assert_eq!(clock_of(&raw([2, 22, 11, 2026, 24, 5])), None);
        assert_eq!(clock_of(&raw([2, 22, 12, 2026, 14, 5])), None);
        // 1 January 2000 and 29 February 2024: a Saturday and a Thursday.
        assert_eq!((weekday_of(2000, 0, 1), weekday_of(2024, 1, 29)), (6, 4));
    }

    #[test]
    fn a_message_has_what_is_known() {
        const SHOWN: carscreen::On = carscreen::On { power: true, show: true, tip: false };
        const OFF: carscreen::On = carscreen::On { power: false, show: false, tip: true };
        let mut car = Car { minutes: Some(845), day: Some(2), in_vehicle: true, engine: true, near: false };
        let labels = [("select", "A"), ("back", "\"\\")];
        assert_eq!(
            message(&car, SHOWN, "pad", &labels, None, None, None),
            r#"{"v":1,"min":845,"day":2,"engine":true,"invehicle":true,"hear":true,"power":true,"show":true,"tip":false,"panel":"pad","labels":{"select":"A","back":""}}"#
        );
        car = Car { minutes: Some(0), day: None, in_vehicle: true, engine: false, near: false };
        assert_eq!(message(&car, OFF, "", &[], None, None, None), r#"{"v":1,"min":0,"engine":false,"invehicle":true,"hear":false,"power":false,"show":false,"tip":true,"panel":"","labels":{}}"#);
        let mut radio = Radio { on: true, id: 7, station: r#"A "B" \ C"#.into(), title: "T\n".into(), artist: String::new() };
        assert_eq!(
            message(&car, OFF, "", &[], Some(&radio), None, None),
            r#"{"v":1,"min":0,"engine":false,"invehicle":true,"hear":false,"power":false,"show":false,"tip":true,"panel":"","labels":{},"radio":{"on":true,"station":"A \"B\" \\ C","title":"T","artist":""}}"#
        );
        assert!(message(&car, OFF, "", &[], Some(&radio), Some("00000007"), None).ends_with(r#""artist":"","art":"00000007"}}"#));
        assert_eq!(with_hdr(r#"{"v":1}"#.into(), Some(false)), r#"{"hdr":false,"v":1}"#);
        assert_eq!(with_hdr(r#"{"v":1}"#.into(), Some(true)), r#"{"hdr":true,"v":1}"#);
        assert_eq!(with_hdr(r#"{"v":1}"#.into(), None), r#"{"v":1}"#);
        radio.on = false;
        assert!(message(&car, OFF, "", &[], Some(&radio), Some("00000007"), None).ends_with(r#""labels":{},"radio":{"on":false}}"#));
    }

    #[test]
    fn a_car_is_heard_near_it_with_its_engine_on() {
        let near = |m: f32| Some(m * m);
        let inside = Hears::default().next(true, true, near(0.0), false);
        assert!(inside.yes && !inside.next(true, false, near(0.0), false).yes);
        // Just out, the title has them elsewhere for some seconds.
        let leaving = inside.next(false, true, near(30.7), true).next(false, true, None, true);
        assert!(leaving.yes && !leaving.next(false, false, near(30.7), true).yes && !leaving.next(false, true, near(30.7), false).yes);
        let out = leaving.next(false, true, near(1.8), true);
        assert!(out.yes && !out.next(false, true, near(20.1), true).yes);
        let out = out.next(false, true, near(19.9), false);
        assert!(out.yes && !out.next(false, false, near(1.0), false).yes && !out.next(false, true, None, false).yes);
        let away = out.next(false, true, near(20.1), false);
        assert!(!away.yes && !away.next(false, true, near(15.1), false).yes && away.next(false, true, near(14.9), false).yes);
    }

    #[test]
    fn the_screen_is_used_only_in_a_listed_car_that_runs() {
        const DUBSTA: Option<u64> = Some(0x2e0b_7176_d197_8a5c);
        let runs = Car { minutes: None, day: None, in_vehicle: true, engine: true, near: false };
        assert!(usable(&runs, DUBSTA, true, true).is_ok());
        assert!(usable(&runs, DUBSTA, true, false).is_err() && usable(&runs, Some(1), true, true).is_err() && usable(&runs, None, true, true).is_err());
        assert_eq!(usable(&runs, DUBSTA, false, true), Err(carscreen::IS_OFF));
        assert_eq!(usable(&Car { engine: false, ..runs }, DUBSTA, false, true), Err(carscreen::ENGINE_OFF));
        assert!(usable(&Car { engine: false, ..runs }, DUBSTA, true, true).is_err());
        assert!(usable(&Car { in_vehicle: false, ..runs }, DUBSTA, true, true).is_err());
    }

    #[test]
    fn the_dials_places_go_with_what_is_told_of_the_car() {
        let g = Some(([152, 218, 152, 847, 218, 152, 339, 0, 661, 320], None));
        let told = r#""gauges":[152,218,152,847,218,152,339,0,661,320]"#;
        assert_eq!(with_gauges(Some(r#"{"speed":1.5}"#.into()), g), Some(format!(r#"{{{told},"speed":1.5}}"#)));
        assert_eq!((with_gauges(None, g), with_gauges(Some("{}".into()), g)), (Some(format!("{{{told}}}")), Some(format!("{{{told}}}"))));
        let both = Some((g.unwrap().0, Some([1, 2, 3, 4, 5, 6])));
        assert_eq!(with_gauges(Some(r#"{"speed":1.5}"#.into()), both), Some(format!(r#"{{"small":[1,2,3,4,5,6],{told},"speed":1.5}}"#)));
        assert_eq!((with_gauges(None, None), with_gauges(Some("{}".into()), None)), (None, Some("{}".into())));
    }

    /// The program takes 2048 bytes.
    #[test]
    fn the_longest_message_fits() {
        let long = "x".repeat(160);
        let radio = Radio { on: true, id: 1, station: long.clone(), title: long.clone(), artist: long };
        let labels = [("select", "Page Down"), ("back", "Backspace"), ("menu", "Page Down"), ("play", "Page Down"), ("previous", "Page Down"), ("next", "Page Down"), ("switch", "Page Down"), ("pointer", "Page Down"), ("leave", "Page Down"), ("display", "Page Down")];
        let data = r#"{"name":"Benefactor Dubsta Long Name","speed":123.45,"reverse":false,"rpm":0.125,"revs":10000,"maxRevs":10000,"gear":-1,"fuel":0.750,"engineHealth":1.000,"bodyHealth":1.000,"left":false,"right":false,"lights":false,"beam":false,"lightsAuto":false,"handbrake":false,"throttle":0.500,"brake":1.000,"steer":-1.000,"tyres":[1.000,0.000,1.000,1.000,1.000,1.000,1.000,1.000],"doors":[false,false,false,false,false,false,false,false]}"#;
        let data = with_gauges(Some(data.into()), Some(([1000; 10], Some([1000; 6]))));
        let car = Car { minutes: Some(1439), day: Some(6), in_vehicle: false, near: false, engine: false };
        let all = message(&car, carscreen::On { show: false, power: false, tip: false }, "keyboard", &labels, Some(&radio), Some(&"f".repeat(64)), data.as_deref());
        let all = crate::carfn::with_fn(with_hdr(all, Some(false)), Some(&crate::carfn::longest_for_test()));
        println!("longest: {} bytes, of it the functions: {}", all.len(), crate::carfn::longest_for_test().len());
        assert!(all.len() < 2048, "{} bytes", all.len());
    }

    #[test]
    fn a_datagram_arrives_on_this_pc_and_no_listener_is_no_wait() {
        let there = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        there.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let out = sender(there.local_addr().unwrap().port()).unwrap();
        out.send(b"{}").unwrap();
        let mut b = [0; 8];
        let (n, from) = there.recv_from(&mut b).unwrap();
        assert!(&b[..n] == b"{}" && from.ip().is_loopback());
        drop(there);
        let began = Instant::now();
        (0..100).for_each(|_| drop(out.send(b"{}")));
        assert!(began.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn places_not_there_are_not_known_and_no_fault() {
        assert!(read_u64(0x10).is_none() && pointer(usize::MAX - 64).is_none());
        let zeros = vec![0u8; 4096];
        let base = (zeros.as_ptr() as usize).wrapping_sub(CLOCK);
        assert!(clock(base).is_none());
    }

    /// A made-up image: tables, a player in a vehicle, its engine off, then on.
    #[test]
    fn the_players_vehicle_and_its_engine_are_found_through_the_tables() {
        const HIGH: usize = 0x0ac0_0000;
        let mut image = vec![0u8; HIGH - PED_COMP_POOLS.min(LOCAL_PLAYER) + 0x1000];
        // Only the pages the tables are on are held: `base` lies below them.
        let low = LOCAL_PLAYER.min(VEH_COMP_STRIDE) & !0xfff;
        let base = (image.as_ptr() as usize).wrapping_sub(low);
        let mut heap = vec![0u8; 0x8000];
        let h = heap.as_ptr() as usize;
        let (player, veh, ped_map, veh_map, pools, comp, eng) =
            (h, h + 0x100, h + 0x200, h + 0x600, h + 0x1000, h + 0x2000, h + 0x4000);
        fn set(m: &mut [u8], at: usize, v: &[u8]) {
            m[at..at + v.len()].copy_from_slice(v);
        }
        for (at, v) in [(LOCAL_PLAYER, player), (PED_COMP_MAP, ped_map), (PED_COMP_POOLS, pools), (VEH_COMP_MAP, veh_map), (VEH_COMP_POOLS, pools)] {
            set(&mut image, at - low, &v.to_le_bytes());
        }
        for at in [PED_COMP_STRIDE, VEH_COMP_STRIDE] {
            set(&mut image, at - low, &0x60u32.to_le_bytes());
        }
        let mut put = |at: usize, v: &[u8]| set(&mut heap, at - h, v);
        put(player + 0x30, &[ENTITY_TYPE_PED]);
        put(player + 0x9c, &0x0006_0001u32.to_le_bytes());
        put(veh + 0x30, &[ENTITY_TYPE_VEHICLE]);
        put(veh + 0x9c, &0x0004_0002u32.to_le_bytes());
        let info = h + 0x7000;
        put(info + 0x60, &0x2e0b_7176_d197_8a5cu64.to_le_bytes());
        put(ped_map + (0x60 + PED_COMP_VEH_ALT) * 2, &[0xff, 0xff]);
        put(pools + PED_COMP_VEHICLE * 16, &comp.to_le_bytes());
        put(pools + PED_COMP_VEHICLE * 16 + 8, &0x1000u64.to_le_bytes());
        put(comp + 0x898, &veh.to_le_bytes());
        put(veh_map + (2 * 0x60 + VEH_COMP_ENGINE) * 2, &3u16.to_le_bytes());
        put(pools + VEH_COMP_ENGINE * 16, &eng.to_le_bytes());
        put(pools + VEH_COMP_ENGINE * 16 + 8, &0x200u64.to_le_bytes());
        assert_eq!(vehicle(base), None, "on foot");
        for (at, v) in [(player, [1.0f32, 2.0, 3.0]), (veh, [4.0, 6.0, 15.0])] {
            let b: Vec<u8> = v.iter().flat_map(|v| v.to_le_bytes()).collect();
            set(&mut heap, at + POSITION - h, &b);
        }
        assert_eq!(apart(base, veh), Some(169.0));
        // The same two places, the car's told from another sector.
        let b: Vec<u8> = [36.0f32, -26.0, 15.0].iter().flat_map(|v| v.to_le_bytes()).chain([255, 255, 1, 0]).collect();
        set(&mut heap, veh + POSITION - h, &b);
        assert_eq!((position(veh), apart(base, veh)), (Some([4.0, 6.0, 15.0]), Some(169.0)));
        assert!(there((veh, 0x0004_0002)) && !there((veh, 0x0104_0002)) && !there((player, 0x0006_0001)));
        set(&mut heap, comp + 0x10 - h, &PED_IN_VEHICLE_BIT.to_le_bytes());
        assert_eq!(vehicle(base), Some((veh, 0x0004_0002, None)));
        set(&mut heap, veh + 0x20 - h, &info.to_le_bytes());
        assert_eq!(vehicle(base), Some((veh, 0x0004_0002, Some(0x2e0b_7176_d197_8a5c))));
        assert_eq!(engine(base, 0x0004_0002), Some(false));
        set(&mut heap, eng + 3 * 0x200 + 0x10 - h, &(ENGINE_ON_BIT | 0x4000).to_le_bytes());
        assert_eq!(engine(base, 0x0004_0002), Some(true));
        assert_eq!(engine(base, 0x0006_0002), None, "not a vehicle");
        // Its gearbox, tanks, wheels and doors.
        assert_eq!(crate::cardata::read_for_test(base, 0x0004_0002), None);
        let (gears, wheels, doors, more) = (h + 0x5000, h + 0x5200, h + 0x5400, h + 0x5600);
        for (slot, at) in [(0x10usize, gears), (0x32, wheels), (0x0f, doors)] {
            set(&mut heap, veh_map + (2 * 0x60 + slot) * 2 - h, &0u16.to_le_bytes());
            set(&mut heap, pools + slot * 16 - h, &at.to_le_bytes());
            set(&mut heap, pools + slot * 16 + 8 - h, &0x200u64.to_le_bytes());
        }
        let tanks = eng + 3 * 0x200;
        let (wheel, wheel2) = (h + 0x7100, h + 0x6000);
        for (at, v) in [(tanks + 0x12c, 335.103f32), (tanks + 0x168, 670.206), (more, 60.0), (more + 4, 45.0), (more + 0x100, 200.0), (more + 0x710, 50.0), (more + 0x208, 0.5), (more + 0x308, 0.0)] {
            set(&mut heap, at - h, &v.to_le_bytes());
        }
        for (at, v) in [(gears + 0xd4, 3u32), (gears + 0xf8, 1), (tanks + 0xc4, 1), (wheels + 0x94, 1), (wheels + 0xc8, 0xffff_00ff), (wheels + 0xcc, u32::MAX), (doors + 0x24, 2), (more + 0x460, 2)] {
            set(&mut heap, at - h, &v.to_le_bytes());
        }
        for (at, v) in [
            (tanks + 0xc8, more),
            (wheels + 0x98, wheel),
            (wheel, wheel2),
            (wheel2 + 0x12e8, more + 0x700),
            (more + 0x708, more + 0x100),
            (doors + 0x30, more + 0x400),
            (more + 0x408, more + 0x200),
            (more + 0x4c8, more + 0x300),
        ] {
            set(&mut heap, at - h, &v.to_le_bytes());
        }
        assert_eq!(
            crate::cardata::read_for_test(base, 0x0004_0002).unwrap(),
            r#"{"rpm":0.500,"revs":3200,"maxRevs":6400,"gear":3,"fuel":0.750,"tyres":[null,0.750],"doors":[false,null,true]}"#
        );
    }
}
