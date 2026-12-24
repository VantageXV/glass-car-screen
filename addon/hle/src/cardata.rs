//! What the car screen shows of the car itself (`"car"` in `crate::car`'s
//! message): speed, engine, gear, pedals, fuel, damage, lights, tyres, doors.
//! Build 1.0.2.1 only. What cannot be read is left out, never made up; there
//! is no odometer and no engine temperature known in this title.
//! `LARP_CAR_SCREEN_DATA=0` leaves all of it out.
//!
//! Part is read from the car's components ([`parts`], through the kernel as
//! in `crate::car`); part the title is asked for ([`frame`], ten times a
//! second on its own thread, its script commands' lock held), by functions
//! that only look, the ones its script commands use:
//! - Which lights are switched on ([`IS_LIT`], by name, in the lights'
//!   component): steady while an indicator blinks, as the player's own
//!   indicator button goes by it (0x36a2f90). Right is the one the title
//!   lights for a place on the vehicle's right (0xb94359 with 0x4a615c0).
//!   Its mode, the low three bits at 0x60, is 0 while the title decides over
//!   the headlights: its own prompt has a face of its own for that
//!   (0x4ec3da0), beside those for off, on and full beam.
//! - The pedals, the steering and the handbrake, 0 where they have no value.
//! - The velocity, as `GET_ENTITY_SPEED` has it (0x2084a7b).
//! - The damage of a part, as the engine's health (0x1733d60) and the body's
//!   (0x1a9c9c0) have it.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use crate::car::{VEH_COMP_ENGINE, VEH_TABLES, component, pointer, read, read_into, read_u32, there};
use crate::carradio::Title;
use crate::carsound::ms;

/// Slots of a vehicle's components.
const GEARBOX: usize = 0x10;
const DOORS: usize = 0x0f;
const WHEELS: usize = 0x32;

/// The title's functions: a component by the vehicle's handle ...
const LIGHTS_OF: usize = 0x04e9_dbe0;
const CONTROLS_OF: usize = 0x04ec_2d10;
const PHYSICS_OF: usize = 0x050b_b780;
const DAMAGE_OF: usize = 0x04db_7b80;
const WRECK_OF: usize = 0x0504_9640;
/// ... and what is asked of them.
const IS_LIT: usize = 0x0006_bd00;
const THROTTLE: usize = 0x04ec_2d60;
const BRAKE: usize = 0x04ec_2f00;
const STEER: usize = 0x0549_43e0;
const HANDBRAKE: usize = 0x04fc_f9d0;
const VELOCITY: usize = 0x04e4_0a00;
const PARTS_OF: usize = 0x0038_9ab0;
const PART_DAMAGE: usize = 0x04f7_c510;

/// The lights' names.
const LEFT: u32 = 0xe91d_4563;
const RIGHT: u32 = 0xf9c8_d7fc;
const HAZARD: u32 = 0x4549_7c0d;
const HEADLIGHTS: u32 = 0xc6a2_c4f2;
const FULL_BEAM: u32 = 0xe3a0_bac9;
/// The parts'.
const ENGINE: u32 = 0xc647_b0e0;
const BODY: u32 = 0x7570_e9f7;

/// The code all that was read from.
const SITES: [(usize, &[u8]); 18] = [
    (LIGHTS_OF, &[0x89, 0xc8, 0x25, 0, 0, 0x3e, 0, 0x3d, 0, 0, 4, 0, 0x75, 0x3a, 0x81, 0xe1]),
    (CONTROLS_OF, &[0x89, 0xc8, 0x25, 0, 0, 0x3e, 0, 0x3d, 0, 0, 4, 0, 0x75, 0x3a, 0x81, 0xe1]),
    (PHYSICS_OF, &[0xb8, 0x11, 5, 0, 0, 0x48, 0x8d, 0x15, 0x24, 0x3c, 0xb0, 5, 0xc4, 0xe2, 0x78, 0xf7]),
    (DAMAGE_OF, &[0xb8, 0x11, 5, 0, 0, 0x48, 0x8d, 0x15, 0x24, 0x78, 0xe0, 5, 0xc4, 0xe2, 0x78, 0xf7]),
    (WRECK_OF, &[0xb8, 0x11, 5, 0, 0, 0x48, 0x8d, 0x15, 0x64, 0x5d, 0xb7, 5, 0xc4, 0xe2, 0x78, 0xf7]),
    (0x04ec_3dc1, &[0x8a, 0x48, 0x60, 0x48, 0x89, 0xc7, 0xe8, 0x54, 0, 0, 0, 0xba, 0x17, 0, 0, 0]),
    (IS_LIT, &[0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce, 0x89, 0xd1, 0xe8, 0xd1, 1, 0, 0, 0x83]),
    (THROTTLE, &[0x48, 0x83, 0xec, 0x28, 0x48, 0x8d, 0x54, 0x24, 0x20, 0x49, 0xb8, 0, 0, 0, 0, 0xdc]),
    (BRAKE, &[0x48, 0x83, 0xec, 0x28, 0x48, 0x8d, 0x54, 0x24, 0x20, 0x49, 0xb8, 0, 0, 0, 0, 0x3c]),
    (STEER, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x89, 0xcf, 0x8b, 0x49, 0x1c, 0x48, 0xbe, 0]),
    (HANDBRAKE, &[0x56, 0x48, 0x83, 0xec, 0x30, 0x48, 0x8d, 0x74, 0x24, 0x28, 0x49, 0xb8, 0, 0, 0, 0]),
    (VELOCITY, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xf8]),
    (PARTS_OF, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x60, 0x8b, 0xb9, 0x9c, 0, 0, 0, 0x48, 0x89, 0xce]),
    (PART_DAMAGE, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x88, 2, 0, 0, 0xc5]),
    // The slots of the gearbox, the wheels and the doors.
    (0x0505_6882, &[0x83, 0xc1, 0x10]),
    (0x0515_d932, &[0x83, 0xc1, 0x32]),
    (0x04f1_bf32, &[0x83, 0xc1, 0x0f]),
    // What is left of a tyre.
    (0x0095_9874, &[0xc5, 0xfa, 0x10, 0x00, 0xc5, 0xfa, 0x5c, 0x41, 0x10, 0xc3]),
];

/// From one look of [`frame`]'s to the next, and how long one counts, in ms.
const EVERY: u64 = 90;
const COUNTS: u64 = 1000;
/// Slower than this, in m/s, is no driving backwards.
const BACKWARDS: f32 = 0.3;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The car asked about: its address and handle.
static CAR: Mutex<Option<(usize, u32)>> = Mutex::new(None);
static ASKED: Mutex<Option<(u64, (usize, u32), Asked)>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the title was asked.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Asked {
    /// Along the car, and all of it, in m/s.
    speed: Option<(f32, f32)>,
    /// Left, right, headlights, full beam.
    lit: Option<[bool; 4]>,
    /// Whether the title switches the headlights by itself.
    auto: Option<bool>,
    /// Throttle, brake, steering, handbrake.
    controls: Option<([f32; 3], bool)>,
    engine: Option<f32>,
    body: Option<f32>,
}

/// What is read from the car's components.
#[derive(Clone, Debug, Default, PartialEq)]
struct Parts {
    /// The engine's speed and its highest, in rad/s.
    turns: Option<[f32; 2]>,
    gear: Option<i32>,
    fuel: Option<f32>,
    /// Front left and right, rear left and right, then those between.
    tyres: Option<Vec<Option<f32>>>,
    /// By the title's number: front left and right, rear left and right,
    /// bonnet, boot. None: the car has no such door.
    doors: Option<Vec<Option<bool>>>,
}

/// `base`: where build 1.0.2.1 is mapped, `crate::carradio` in use there.
pub(crate) fn install(base: usize) {
    if std::env::var("LARP_CAR_SCREEN_DATA").as_deref().map(str::trim) == Ok("0") {
        tracing::info!("car data: off (LARP_CAR_SCREEN_DATA=0)");
        return;
    }
    let other = SITES.iter().find(|(rva, code)| {
        let mut there = [0u8; 16];
        !(read_into(base + rva, &mut there[..code.len()]) && crate::hands::same(base + rva, &there[..code.len()], code))
    });
    match other {
        Some((rva, _)) => tracing::warn!("car data: unexpected code at title+{rva:#x}: the car screen gets none"),
        None => BASE.store(base, Ordering::Release),
    }
}

/// The car to look at from now on.
pub(crate) fn at(car: Option<(usize, u32)>) {
    *lock(&CAR) = car;
}

/// On a title's thread, once a frame.
pub fn frame() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    let Some(car) = *lock(&CAR) else { return };
    let now = ms();
    if now < LAST.load(Ordering::Relaxed) + EVERY || !there(car) {
        return;
    }
    LAST.store(now, Ordering::Relaxed);
    // SAFETY: SITES, and carradio's, say this is the image; a title's thread,
    // during its frame.
    let title = unsafe { Title::enter(base) };
    let asked = ask(&title, base, car);
    drop(title);
    *lock(&ASKED) = Some((now, car, asked));
}

fn ask(title: &Title, base: usize, (vehicle, handle): (usize, u32)) -> Asked {
    let of = |getter: usize| Some(title.call1(getter, handle as usize)).filter(|&c| c != 0);
    let auto = of(LIGHTS_OF).and_then(|lights| read::<1>(lights + 0x60)).map(|mode| mode[0] & 7 == 0);
    let lit = of(LIGHTS_OF).map(|lights| {
        // SAFETY: the title's function, of its lights' component.
        let is = |name| unsafe { std::mem::transmute::<usize, extern "system" fn(usize, u32) -> u8>(base + IS_LIT)(lights, name) } != 0;
        let hazard = is(HAZARD);
        [hazard || is(LEFT), hazard || is(RIGHT), is(HEADLIGHTS), is(FULL_BEAM)]
    });
    let controls = of(CONTROLS_OF).and_then(|controls| {
        // SAFETY: the title's functions, of its controls' component.
        let value = |at: usize| unsafe { std::mem::transmute::<usize, extern "system" fn(usize) -> f32>(base + at)(controls) };
        // SAFETY: the same.
        let hand = unsafe { std::mem::transmute::<usize, extern "system" fn(usize) -> u8>(base + HANDBRAKE)(controls) } != 0;
        let all = [value(THROTTLE), value(BRAKE), value(STEER)];
        all.iter().all(|v| v.is_finite()).then_some((all, hand))
    });
    let speed = of(PHYSICS_OF).and_then(|physics| {
        #[repr(C, align(16))]
        struct Vector([f32; 4]);
        let mut v = Vector([f32::NAN; 4]);
        // SAFETY: the title's function: it writes one aligned vector.
        unsafe { std::mem::transmute::<usize, extern "system" fn(usize, *mut Vector)>(base + VELOCITY)(physics, &mut v) };
        along([v.0[0], v.0[1], v.0[2]], floats(vehicle + 0x50)?)
    });
    let damage = |name: u32| {
        // (An undamaged car has none, and the title says 0 then.)
        let Some(component) = of(DAMAGE_OF) else { return Some(0.0) };
        let parts = title.call1(PARTS_OF, vehicle);
        let (count, list) = (read_u32(parts + 0x2c)?, pointer(parts + 0x30)?);
        let part = (0..count.min(256) as usize).map(|i| list + i * 0x18).find(|&p| read_u32(p) == Some(name))?;
        // SAFETY: the title's function, of its component and one of its parts;
        // the last is what its script commands give it.
        let d = unsafe { std::mem::transmute::<usize, extern "system" fn(usize, usize, u32) -> f32>(base + PART_DAMAGE)(component, part, 1000) };
        // (-1: it has nothing to say.)
        (0.0..=1.0).contains(&d).then_some(d)
    };
    let wreck = of(WRECK_OF).map_or(Some(0.0), |c| read(c + 0x2a4).map(f32::from_le_bytes));
    Asked {
        speed,
        lit,
        auto,
        controls,
        engine: damage(ENGINE).map(|d| 1.0 - d),
        body: damage(BODY).zip(wreck).and_then(|(part, all)| body(part, all)),
    }
}

/// The body's health from its part's damage and the whole car's, as the title
/// has it.
fn body(part: f32, all: f32) -> Option<f32> {
    let health = 1.0 - part + 0.2 * (part - all);
    health.is_finite().then(|| health.clamp(0.0, 1.0))
}

/// A velocity's part along `ahead`, and its length.
fn along(v: [f32; 3], ahead: [f32; 3]) -> Option<(f32, f32)> {
    let dot = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| a[i] * b[i]).sum::<f32>();
    let (along, long) = (dot(v, ahead), dot(v, v).sqrt());
    (along.is_finite() && long < 500.0).then_some((along, long))
}

fn floats<const N: usize>(at: usize) -> Option<[f32; N]> {
    let mut all = [0.0; N];
    for (i, v) in all.iter_mut().enumerate() {
        *v = f32::from_le_bytes(read(at + i * 4)?);
    }
    Some(all)
}

fn parts(base: usize, handle: u32) -> Parts {
    let part = |slot| component(base, VEH_TABLES, handle, slot);
    let float = |at| floats::<1>(at).map(|v| v[0]).filter(|v| v.is_finite());
    let whole = |at| read(at).map(i32::from_le_bytes);
    let gearbox = part(GEARBOX);
    // (The gearbox' 0x94 is its ratio.)
    let turns = || {
        let c = part(VEH_COMP_ENGINE)?;
        Some([float(c + 0x12c)?, float(c + 0x168)?]).filter(|t| t[1] > 0.0 && t[1] < 5000.0 && t[0].abs() < 5000.0)
    };
    let wheel = |at: usize| {
        let tyre = pointer(pointer(at)? + 0x12e8)?;
        // A value of its own, or its kind's.
        let new = pointer(tyre + 8).or_else(|| Some(pointer(pointer(tyre)? + 0x10)? + 8)).and_then(float)?;
        left(new, float(tyre + 0x10)?)
    };
    let list = |count: Option<u32>| count.filter(|n| (1..=16).contains(n)).map(|n| 0..n as usize);
    let tyres = || {
        let c = part(WHEELS)?;
        let wheels = pointer(c + 0x98)?;
        let count = list(read_u32(c + 0x94))?.len();
        // Where each place's wheel is in the list (0x52eb880), from the
        // place 0x1e on: the script commands' first is that, front left.
        let places: Vec<_> = read::<8>(c + 0xc8)?.iter().map(|&i| wheel_at(i, count)).collect();
        placed(places.into_iter().map(|i| i.map(|i| wheel(wheels + i * 8))))
    };
    let doors = || {
        let c = part(DOORS)?;
        let all = pointer(c + 0x30)?;
        // (0 closed, 1 as far as it goes.)
        let mut doors = [None; 16];
        for at in list(read_u32(c + 0x24))?.map(|i| all + i * 0xc0) {
            let number = read_u32(at + 0x60)? as usize;
            *doors.get_mut(number)? = Some(Some(float(pointer(at + 8)? + 8)? > 0.02));
        }
        placed(doors)
    };
    let fuel = || {
        let c = part(VEH_COMP_ENGINE)?;
        let tanks = pointer(c + 0xc8)?;
        let all: Option<Vec<_>> = list(read_u32(c + 0xc4))?.map(|i| floats::<2>(tanks + i * 0x14)).collect();
        filled(&all?)
    };
    Parts {
        turns: turns(),
        gear: gearbox.and_then(|c| gear(whole(c + 0xd4)?, whole(c + 0xf8)?)),
        fuel: fuel(),
        tyres: tyres(),
        doors: doors(),
    }
}

fn wheel_at(index: u8, count: usize) -> Option<usize> {
    Some(usize::from(index)).filter(|&i| i < count)
}

/// Things by their place, as far as there are any; none at all if one that is
/// there cannot be read.
fn placed<T>(all: impl IntoIterator<Item = Option<Option<T>>>) -> Option<Vec<Option<T>>> {
    let mut placed = Vec::new();
    for one in all {
        placed.push(match one {
            Some(read) => Some(read?),
            None => None,
        });
    }
    let end = placed.iter().rposition(Option::is_some)? + 1;
    placed.truncate(end);
    Some(placed)
}

/// The gear as a driver counts, from the title's number and that of the first
/// gear ahead: -1 is reverse. The title has no neutral.
fn gear(number: i32, first: i32) -> Option<i32> {
    ((0..=2).contains(&first) && (0..=20).contains(&number)).then_some(if number < first { -1 } else { number - first + 1 })
}

/// How full tanks are, each its size and what is in it.
fn filled(tanks: &[[f32; 2]]) -> Option<f32> {
    let [size, now] = tanks.iter().fold([0.0; 2], |sum, t| [sum[0] + t[0], sum[1] + t[1]]);
    (size.is_finite() && size > 0.0 && now.is_finite()).then(|| (now / size).clamp(0.0, 1.0))
}

/// What is left of a tyre worth `new` after `damage`.
fn left(new: f32, damage: f32) -> Option<f32> {
    (new > 0.0).then(|| ((new - damage) / new).clamp(0.0, 1.0))
}

/// The car as the message has it, `{"name":"Benefactor Dubsta","speed":13.42,...}`,
/// if anything of it is known.
pub(crate) fn told(base: usize, car: (usize, u32), name: Option<&str>) -> Option<String> {
    if BASE.load(Ordering::Acquire) == 0 {
        return None;
    }
    let asked = lock(&ASKED).filter(|a| a.1 == car && ms() < a.0 + COUNTS).map(|a| a.2).unwrap_or_default();
    let parts = parts(base, car.1);
    let text = object(name, &asked, &parts);
    log(car.1, &asked, &parts, &text);
    text
}

fn object(name: Option<&str>, asked: &Asked, parts: &Parts) -> Option<String> {
    let mut all = Vec::new();
    let mut put = |name: &str, value: Option<String>| all.extend(value.map(|v| format!("\"{name}\":{v}")));
    let share = |v: f32| format!("{v:.3}");
    put("speed", asked.speed.map(|s| format!("{:.2}", s.1)));
    put("reverse", asked.speed.map(|s| (s.0 < -BACKWARDS).to_string()));
    let turns = |rad: f32| format!("{:.0}", rad.max(0.0) * 60.0 / std::f32::consts::TAU);
    put("rpm", parts.turns.map(|t| share((t[0] / t[1]).clamp(0.0, 1.0))));
    put("revs", parts.turns.map(|t| turns(t[0])));
    put("maxRevs", parts.turns.map(|t| turns(t[1])));
    put("gear", parts.gear.map(|g| g.to_string()));
    put("fuel", parts.fuel.map(share));
    put("engineHealth", asked.engine.map(share));
    put("bodyHealth", asked.body.map(share));
    for (i, name) in ["left", "right", "lights", "beam"].into_iter().enumerate() {
        put(name, asked.lit.map(|l| l[i].to_string()));
    }
    put("lightsAuto", asked.auto.map(|a| a.to_string()));
    put("handbrake", asked.controls.map(|c| c.1.to_string()));
    put("throttle", asked.controls.map(|c| share(c.0[0].clamp(0.0, 1.0))));
    put("brake", asked.controls.map(|c| share(c.0[1].clamp(0.0, 1.0))));
    put("steer", asked.controls.map(|c| share(c.0[2].clamp(-1.0, 1.0))));
    let none = || "null".to_owned();
    put("tyres", parts.tyres.as_ref().map(|t| format!("[{}]", t.iter().map(|v| v.map_or_else(none, share)).collect::<Vec<_>>().join(","))));
    put("doors", parts.doors.as_ref().map(|d| format!("[{}]", d.iter().map(|v| v.map_or_else(none, |v| v.to_string())).collect::<Vec<_>>().join(","))));
    // (A name alone says nothing.)
    (!all.is_empty()).then(|| {
        let name = name.map_or_else(String::new, |n| format!("\"name\":\"{n}\","));
        format!("{{{name}{}}}", all.join(","))
    })
}

/// In the log when the car, its lights, its gear, its way or a door changes, and every
/// ten seconds.
fn log(handle: u32, asked: &Asked, parts: &Parts, text: &Option<String>) {
    type Said = (u32, Option<[bool; 4]>, Option<bool>, [bool; 2], Option<Vec<Option<bool>>>);
    static SAID: Mutex<Option<(u64, Said)>> = Mutex::new(None);
    if !tracing::enabled!(tracing::Level::INFO) {
        return;
    }
    let back = asked.speed.is_some_and(|s| s.0 < -BACKWARDS);
    let state = (handle, asked.lit, asked.auto, [parts.gear == Some(-1), back], parts.doors.clone());
    let mut said = lock(&SAID);
    if said.as_ref().is_none_or(|(at, was)| *was != state || ms() > at + 10_000) {
        tracing::info!(car = text.as_deref().unwrap_or("nothing"), "car data");
        *said = Some((ms(), state));
    }
}

/// [`parts`] as the message has them.
#[cfg(test)]
pub(crate) fn read_for_test(base: usize, handle: u32) -> Option<String> {
    object(None, &Asked::default(), &parts(base, handle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_known_is_told_and_nothing_else() {
        assert_eq!(object(Some("X"), &Asked::default(), &Parts::default()), None);
        let asked = Asked {
            speed: Some((-4.0, 4.123)),
            lit: Some([true, false, true, false]),
            auto: Some(true),
            controls: Some(([0.5, 1.2, -1.1], true)),
            engine: Some(1.0),
            body: None,
        };
        let parts = Parts {
            turns: Some([83.776, 670.206]),
            gear: Some(-1),
            fuel: None,
            tyres: Some(vec![Some(1.0), Some(0.0)]),
            doors: Some(vec![Some(false), None, Some(true)]),
        };
        assert_eq!(
            object(Some("X"), &asked, &parts).unwrap(),
            r#"{"name":"X","speed":4.12,"reverse":true,"rpm":0.125,"revs":800,"maxRevs":6400,"gear":-1,"engineHealth":1.000,"left":true,"right":false,"lights":true,"beam":false,"lightsAuto":true,"handbrake":true,"throttle":0.500,"brake":1.000,"steer":-1.000,"tyres":[1.000,0.000],"doors":[false,null,true]}"#
        );
    }

    #[test]
    fn gears_tanks_tyres_and_the_body_as_a_driver_has_them() {
        assert_eq!([gear(0, 1), gear(1, 1), gear(6, 1), gear(0, 0), gear(-3, 1), gear(1, 900)], [Some(-1), Some(1), Some(6), Some(1), None, None]);
        assert_eq!((filled(&[[60.0, 15.0], [20.0, 5.0]]), filled(&[[0.0, 0.0]]), filled(&[[60.0, f32::NAN]])), (Some(0.25), None, None));
        assert_eq!((left(200.0, 50.0), left(200.0, 900.0), left(0.0, 0.0)), (Some(0.75), Some(0.0), None));
        assert_eq!((body(0.0, 0.0), body(1.0, 1.0), body(f32::NAN, 0.0)), (Some(1.0), Some(0.0), None));
    }

    #[test]
    fn things_have_their_places() {
        assert_eq!(placed([Some(Some(1)), None, Some(Some(2)), None]), Some(vec![Some(1), None, Some(2)]));
        assert_eq!((placed::<i32>([None, None]), placed([Some(Some(1)), Some(None)])), (None, None));
        assert_eq!((wheel_at(3, 4), wheel_at(0xff, 4)), (Some(3), None));
    }

    #[test]
    fn the_speed_has_a_direction() {
        let ahead = [0.0, 1.0, 0.0];
        assert_eq!(along([3.0, 4.0, 0.0], ahead), Some((4.0, 5.0)));
        assert_eq!(along([0.0, -2.0, 0.0], ahead), Some((-2.0, 2.0)));
        assert!(along([f32::NAN; 3], ahead).is_none() && along([0.0, 900.0, 0.0], ahead).is_none());
    }
}
