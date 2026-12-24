//! The first-person camera while the car's screen is used
//! (`crate::carscreen`): it goes from where the title has it to a place
//! square in front of the screen and back, over [`EASE`]. Called at the
//! title's final camera handoff (`apps/larp` `first_person_fov.rs`), only for
//! its own first-person view; the title's camera itself is never written, so
//! letting go of ours gives back the title's.
//!
//! Everything is worked out in the car's own space, from the car's place at
//! that moment and the screen's place in it (`larp_gpu::dashscreen::Stand`,
//! one for each screen of a car on the list; it goes from one to another
//! the same way), so that the picture stands still while the
//! car moves. Bent cars' screens are where `crate::carbent` finds them.
//!
//! The frame: right, forward and up at 0, 0x10 and 0x20, the position at
//! 0x30, the vertical field of view in degrees at 0x50. An entity has the
//! same axes at 0x40, 0x50 and 0x60, and its position at 0x70. A position is
//! x and y within a sector of 32 m, z, and the sector's two 16-bit numbers.
//!
//! `LARP_CAR_SCREEN_CAMERA=0` leaves the camera alone.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use larp_gpu::dashscreen::{DISPLAYS, Stand};

/// Seconds from one end to the other.
const EASE: f32 = 0.35;
/// The vertical field of view in front of the screen, in degrees.
const LENS: f32 = 30.0;
/// The most of the view's width and height the screen takes.
const MOST: [f32; 2] = [0.72, 0.82];
/// A camera farther than this from the car is not one in it.
const NEAR: f64 = 8.0;
const SECTOR: f64 = 32.0;

type V = [f32; 3];
type Axes = [V; 3];

/// Where the screens of a car are, by their numbers.
pub(crate) type Stands = [Option<Stand>; DISPLAYS];

/// The car: its address, its handle, and where its screens are.
static CAR: Mutex<Option<(usize, u32, Stands)>> = Mutex::new(None);
/// How far the camera is, `f32` bits, and when that was (ms from the start).
static FAR: AtomicU32 = AtomicU32::new(0);
static WHEN: AtomicU64 = AtomicU64::new(0);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

pub(crate) fn allowed() -> bool {
    static ALLOWED: OnceLock<bool> = OnceLock::new();
    *ALLOWED.get_or_init(|| std::env::var("LARP_CAR_SCREEN_CAMERA").as_deref().map(str::trim) != Ok("0"))
}

/// The car the player is in, if its screens' places are known.
pub(crate) fn car(car: Option<(usize, u32, Stands)>) {
    *lock(&CAR) = car;
}

/// Whether the camera was ours to move a moment ago.
pub(crate) fn moves() -> bool {
    let when = WHEN.load(Ordering::Acquire);
    when != 0 && ms().saturating_sub(when) < 250
}

/// The camera's distance from the screen on an output of this shape.
fn distance(stand: &Stand, shape: f32) -> f32 {
    let tan = (LENS.to_radians() * 0.5).tan();
    (stand.wide * 0.5 / (tan * shape * MOST[0])).max(stand.high * 0.5 / (tan * MOST[1]))
}

/// Whether [`frame`] has anything to do: asked at every handoff.
pub fn wanted() -> bool {
    crate::carscreen::on() && allowed() || FAR.load(Ordering::Relaxed) != 0
}

/// Not the title's own first-person view at this handoff: ours is over.
pub fn not_ours(why: &str) {
    FAR.store(0, Ordering::Relaxed);
    larp_gpu::dof::hold(false);
    // Once each time the screen is used, and not for a frame between views.
    static SINCE: Mutex<(u64, u32)> = Mutex::new((0, 0));
    let mut since = lock(&SINCE);
    let now = ms();
    *since = if now.saturating_sub(since.0) > 100 { (now, 1) } else { (now, since.1.saturating_add(1)) };
    if since.1 == 20 {
        tracing::warn!(why, "car screen: the camera cannot go to the screen");
    }
}

/// Moves the camera of the frame at `frame`.
///
/// # Safety
/// `frame` is a camera frame of the title's (0x54 bytes and more), aligned,
/// read and written by nobody else meanwhile.
pub unsafe fn frame(frame: *mut f32) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let car = *lock(&CAR);
    let Some((at, handle, stands)) = car else { return not_ours("no car with a screen known here") };
    let Some(place) = place(at, handle) else { return not_ours("the car's place is not where it is looked for") };
    // SAFETY: the caller's frame, 0x54 bytes of it.
    let f = unsafe { std::slice::from_raw_parts_mut(frame, 0x15) };
    let Some(cam) = Place::of(&f[..0x10]) else { return not_ours("the camera's frame is not as expected") };
    let dt = lock(&LAST).replace(Instant::now()).map_or(0.0, |t| t.elapsed().min(Duration::from_millis(50)).as_secs_f32());
    let from = f32::from_bits(FAR.load(Ordering::Relaxed));
    let to = if crate::carscreen::on() { from + dt / EASE } else { from - dt / EASE }.clamp(0.0, 1.0);
    let shape = larp_gpu::output_shape().filter(|s| (0.5..8.0).contains(s)).unwrap_or(16.0 / 9.0);
    static AIM: Mutex<Aim> = Mutex::new(Aim::NEW);
    let display = crate::carscreen::here();
    let Some(stand) = stands[display].or(stands[0]) else { return not_ours("no screen to go to") };
    let goal = square(&stand, distance(&stand, shape));
    let goal = lock(&AIM).step((handle, display), goal, from > 0.0, dt / EASE);
    let Some((new, lens)) = between(&cam, f[0x14], &place, &goal, to) else {
        return not_ours("the camera is not in the car");
    };
    if to > 0.0 {
        new.put(&mut f[..0x10]);
        f[0x14] = lens;
    }
    if from < 1.0 && to == 1.0 {
        let (screen, distance) = (display, distance(&stand, shape));
        tracing::info!(screen, distance, "car screen: the camera is at the screen");
    }
    FAR.store(to.to_bits(), Ordering::Relaxed);
    larp_gpu::dof::hold(to > 0.0);
    WHEN.store(ms(), Ordering::Release);
}

/// The car's place, if that is still the car.
fn place(at: usize, handle: u32) -> Option<Place> {
    let mut b = [0u8; 0xa0];
    crate::car::read_into(at, &mut b).then_some(())?;
    let word = |i: usize| u32::from_le_bytes(std::array::from_fn(|k| b[i + k]));
    (b[0x30] == crate::vehicle::ENTITY_TYPE_VEHICLE && word(0x9c) == handle).then_some(())?;
    Place::of(&std::array::from_fn::<f32, 16, _>(|i| f32::from_bits(word(0x40 + i * 4))))
}

/// Axes (right, forward, up) and a position in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    axes: Axes,
    at: [f64; 3],
}

fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

impl Place {
    /// From the title's sixteen floats; none if they are no such place.
    fn of(f: &[f32]) -> Option<Place> {
        let axes: Axes = std::array::from_fn(|i| std::array::from_fn(|k| f[i * 4 + k]));
        let [r, u, w] = axes;
        let square = [dot(r, r) - 1.0, dot(u, u) - 1.0, dot(w, w) - 1.0, dot(r, u), dot(u, w), dot(w, r), dot(cross(r, u), w) - 1.0];
        let sector = f[15].to_bits();
        let at = [
            f64::from(f[12]) + f64::from(sector as i16) * SECTOR,
            f64::from(f[13]) + f64::from((sector >> 16) as i16) * SECTOR,
            f64::from(f[14]),
        ];
        (square.iter().all(|e| e.abs() < 0.01) && at.iter().all(|v| v.abs() < 1e6)).then_some(Place { axes, at })
    }

    fn put(&self, f: &mut [f32]) {
        for (i, axis) in self.axes.iter().enumerate() {
            f[i * 4..i * 4 + 3].copy_from_slice(axis);
        }
        // As the title packs it: the sector cut toward zero.
        let sector = [0, 1].map(|i| (self.at[i] / SECTOR).trunc());
        for i in 0..2 {
            f[12 + i] = (self.at[i] - sector[i] * SECTOR) as f32;
        }
        f[14] = self.at[2] as f32;
        f[15] = f32::from_bits(u32::from(sector[0] as i16 as u16) | u32::from(sector[1] as i16 as u16) << 16);
    }

    /// From the place's own space to the world's, and back.
    fn out(&self, v: V) -> V {
        std::array::from_fn(|k| (0..3).map(|i| v[i] * self.axes[i][k]).sum())
    }

    fn own(&self, v: V) -> V {
        self.axes.map(|a| dot(v, a))
    }
}

/// A camera in the car's own space: where it is, and its axes.
type Pose = (V, Axes);

/// The camera `d` in front of a screen.
fn square(stand: &Stand, d: f32) -> Pose {
    // Into the dashboard; the camera is on the other side.
    let ahead = cross(stand.up, stand.right);
    (std::array::from_fn(|i| stand.centre[i] - ahead[i] * d), [stand.right, ahead, stand.up])
}

fn mixed(a: V, b: V, s: f32) -> V {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * s)
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Where the camera goes to while the player goes from one screen to another.
struct Aim {
    /// The car and its screen.
    at: Option<(u32, usize)>,
    /// Where it was when that changed, and how far from there it is.
    from: Option<(Pose, f32)>,
    now: Option<Pose>,
    /// Where it was to go to the last time.
    goal: Option<Pose>,
}

/// Whether the way from one to the other would be seen as a jump.
fn moved(a: Pose, b: Pose) -> bool {
    let far = |a: V, b: V| (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max);
    far(a.0, b.0) > 0.002 || (0..3).any(|i| far(a.1[i], b.1[i]) > 0.004)
}

impl Aim {
    const NEW: Aim = Aim { at: None, from: None, now: None, goal: None };

    /// `goal`: the place before the screen `at`; `there`: the camera is on its
    /// way to a screen, or at it; `by`: how much of the way has gone by.
    fn step(&mut self, at: (u32, usize), goal: Pose, there: bool, by: f32) -> Pose {
        let was = self.at.replace(at);
        let before = self.goal.replace(goal);
        if !there || was.is_none_or(|w| w.0 != at.0) {
            self.from = None;
        } else if was != Some(at) || before.is_some_and(|b| moved(b, goal)) {
            // (The same screen elsewhere: the car was bent just now.)
            self.from = self.now.map(|now| (now, 0.0));
        }
        let pose = match &mut self.from {
            Some((from, t)) if *t + by < 1.0 => {
                *t += by;
                let s = smooth(*t);
                (mixed(from.0, goal.0, s), turn(from.1, goal.1, s))
            }
            _ => {
                self.from = None;
                goal
            }
        };
        self.now = Some(pose);
        pose
    }
}

/// The camera `t` of the way from `cam` with `lens` to `goal`, and its lens.
/// None if `cam` is not in the car.
fn between(cam: &Place, lens: f32, car: &Place, goal: &Pose, t: f32) -> Option<(Place, f32)> {
    let off: [f64; 3] = std::array::from_fn(|i| cam.at[i] - car.at[i]);
    if off.iter().map(|v| v * v).sum::<f64>() > NEAR * NEAR || !(1.0..=130.0).contains(&lens) {
        return None;
    }
    if t <= 0.0 {
        return Some((*cam, lens));
    }
    let s = smooth(t);
    let at = car.out(mixed(car.own(off.map(|v| v as f32)), goal.0, s));
    let turned = turn(cam.axes.map(|a| car.own(a)), goal.1, s);
    let tan = |v: f32| (v.to_radians() * 0.5).tan();
    let lens = (2.0 * (tan(lens) + (tan(LENS) - tan(lens)) * s).atan()).to_degrees();
    Some((Place { axes: turned.map(|a| car.out(a)), at: std::array::from_fn(|i| car.at[i] + f64::from(at[i])) }, lens))
}

/// The axes `s` of the way from `a` to `b`, the short way round.
fn turn(a: Axes, b: Axes, s: f32) -> Axes {
    let (p, mut q) = (quaternion(a), quaternion(b));
    let mut cos: f32 = (0..4).map(|i| p[i] * q[i]).sum();
    if cos < 0.0 {
        (q, cos) = (q.map(|v| -v), -cos);
    }
    let angle = cos.min(1.0).acos();
    let (m, n) = if angle < 1e-3 { (1.0 - s, s) } else { (((1.0 - s) * angle).sin(), (s * angle).sin()) };
    let mixed: [f32; 4] = std::array::from_fn(|i| p[i] * m + q[i] * n);
    let long = mixed.iter().map(|v| v * v).sum::<f32>().sqrt();
    let [w, x, y, z] = mixed.map(|v| v / long);
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + w * z), 2.0 * (x * z - w * y)],
        [2.0 * (x * y - w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + w * x)],
        [2.0 * (x * z + w * y), 2.0 * (y * z - w * x), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

/// w, x, y, z of the turn that takes the axes of space to `a`.
fn quaternion(a: Axes) -> [f32; 4] {
    let [[xx, xy, xz], [yx, yy, yz], [zx, zy, zz]] = a;
    let q = [1.0 + xx + yy + zz, 1.0 + xx - yy - zz, 1.0 - xx + yy - zz, 1.0 - xx - yy + zz];
    let most = (0..4).fold(0, |m, i| if q[i] > q[m] { i } else { m });
    let r = q[most].max(0.0).sqrt() * 0.5;
    let e = 0.25 / r;
    match most {
        0 => [r, (yz - zy) * e, (zx - xz) * e, (xy - yx) * e],
        1 => [(yz - zy) * e, r, (xy + yx) * e, (zx + xz) * e],
        2 => [(zx - xz) * e, (xy + yx) * e, r, (yz + zy) * e],
        _ => [(xy - yx) * e, (zx + xz) * e, (yz + zy) * e, r],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dubsta() -> Stand {
        larp_gpu::dashscreen::stand(0x2e0b_7176_d197_8a5c, 0).unwrap()
    }

    /// Turned by yaw, then pitch, then roll.
    fn axes(yaw: f32, pitch: f32, roll: f32) -> Axes {
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let (sr, cr) = roll.sin_cos();
        let (r, f, u) = ([cy, sy, 0.0], [-sy * cp, cy * cp, sp], [sy * sp, -cy * sp, cp]);
        [std::array::from_fn(|i| r[i] * cr - u[i] * sr), f, std::array::from_fn(|i| u[i] * cr + r[i] * sr)]
    }

    fn close(a: &Place, b: &Place, by: f64) -> bool {
        (0..3).all(|i| (a.at[i] - b.at[i]).abs() < by && (0..3).all(|k| f64::from((a.axes[i][k] - b.axes[i][k]).abs()) < by))
    }

    #[test]
    fn a_place_is_read_and_written_as_the_title_has_it() {
        for at in [[5000.25, -7012.5, 33.0], [-0.5, 31.99, 2.0], [-32.0, 64.0, -5.0]] {
            let p = Place { axes: axes(2.0, 0.3, -0.1), at };
            let mut f = [7.0f32; 16];
            p.put(&mut f);
            assert!(close(&Place::of(&f).unwrap(), &p, 1e-5), "{at:?}");
            assert!(f[12].abs() < 32.0 && f[13].abs() < 32.0 && [f[3], f[7], f[11]] == [7.0; 3]);
        }
        // Left-handed, stretched, or nothing.
        let mut f = [0.0f32; 16];
        assert!(Place::of(&f).is_none());
        (f[0], f[5], f[10]) = (-1.0, 1.0, 1.0);
        assert!(Place::of(&f).is_none());
        (f[0], f[5]) = (1.0, 1.1);
        assert!(Place::of(&f).is_none());
    }

    #[test]
    fn the_way_starts_at_the_titles_camera_and_ends_square_before_the_screen() {
        let stand = dubsta();
        for (yaw, look) in [(0.0, 0.0), (2.5, 0.4), (-1.2, 3.1), (3.1, -2.0)] {
            let car = Place { axes: axes(yaw, 0.1, -0.05), at: [-3210.7, 4100.2, 55.0] };
            let eye = car.out([-0.4, 0.0, 1.2]);
            let cam = Place { axes: axes(yaw + look, -0.2, 0.0), at: std::array::from_fn(|i| car.at[i] + f64::from(eye[i])) };
            let d = distance(&stand, 16.0 / 9.0);
            let go = |t| between(&cam, 55.0, &car, &square(&stand, d), t).unwrap();
            assert_eq!(go(0.0), (cam, 55.0));
            assert!(close(&go(0.001).0, &cam, 1e-3));
            let (end, lens) = go(1.0);
            assert!((lens - LENS).abs() < 1e-3);
            // It is between the seats, behind the screen and above it.
            let seat = car.own(std::array::from_fn(|i| (end.at[i] - car.at[i]) as f32));
            assert!(seat[0].abs() < 1e-3 && seat[1] < stand.centre[1] - 0.2 && seat[2] > stand.centre[2], "{seat:?}");
            // The screen's corners, seen from there.
            let tan = (LENS.to_radians() * 0.5).tan();
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner: V = std::array::from_fn(|i| {
                    stand.centre[i] + stand.right[i] * sx * stand.wide * 0.5 + stand.up[i] * sy * stand.high * 0.5
                });
                let world = car.out(corner);
                let seen = end.own(std::array::from_fn(|i| (car.at[i] + f64::from(world[i]) - end.at[i]) as f32));
                let (x, y) = (seen[0] / seen[1] / (tan * 16.0 / 9.0), seen[2] / seen[1] / tan);
                let most = MOST[0];
                assert!(seen[1] > 0.0 && (x - sx * most).abs() < 1e-3 && y * sy > 0.0 && y.abs() < MOST[1], "{x} {y}");
            }
            // Square and unhurried all the way.
            let mut before = cam;
            for i in 1..=100 {
                let now = go(i as f32 / 100.0).0;
                let mut f = [0.0; 16];
                now.put(&mut f);
                assert!(Place::of(&f).is_some());
                assert!(close(&now, &before, 0.06), "{i}");
                before = now;
            }
        }
    }

    #[test]
    fn a_moving_car_does_not_move_the_picture() {
        let stand = dubsta();
        let mut first = None;
        for i in 0..500 {
            let car = Place { axes: axes(i as f32 * 0.01, 0.05, 0.02), at: [6000.0 + f64::from(i) * 0.7, -6000.0 - f64::from(i), 40.0] };
            let cam = Place { axes: car.axes, at: [car.at[0], car.at[1], 41.0] };
            let (end, _) = between(&cam, 60.0, &car, &square(&stand, 0.4), 1.0).unwrap();
            let mut f = [0.0; 16];
            end.put(&mut f);
            let end = Place::of(&f).unwrap();
            let seen = car.own(std::array::from_fn(|k| (end.at[k] - car.at[k]) as f32));
            let first = *first.get_or_insert(seen);
            assert!((0..3).all(|k| (seen[k] - first[k]).abs() < 2e-5), "{i} {seen:?}");
        }
    }

    #[test]
    fn the_screen_fits_every_output() {
        for shape in [4.0 / 3.0, 16.0 / 9.0, 21.0 / 9.0, 32.0 / 9.0] {
            let d = distance(&dubsta(), shape);
            assert!((0.2..1.0).contains(&d), "{shape}: {d}");
        }
    }

    /// Every screen of every car on the list can be gone to, and the way from one
    /// to another starts where the camera is and has no jump.
    #[test]
    fn the_camera_goes_from_one_screen_to_another() {
        const ANIMUS: u64 = 0xda58_f0e6_efc4_0711;
        let stands: Stands = std::array::from_fn(|n| larp_gpu::dashscreen::stand(ANIMUS, n));
        let goals = stands.map(|s| square(&s.unwrap(), distance(&s.unwrap(), 16.0 / 9.0)));
        let far = |a: Pose, b: Pose| (0..3).map(|i| (a.0[i] - b.0[i]).abs() + (0..3).map(|k| (a.1[i][k] - b.1[i][k]).abs()).sum::<f32>()).fold(0.0, f32::max);
        for (g, s) in goals.iter().zip(stands) {
            let s = s.unwrap();
            assert!(dot(s.right, s.up).abs() < 1e-5 && (dot(s.right, s.right) - 1.0).abs() < 1e-5 && (dot(s.up, s.up) - 1.0).abs() < 1e-5);
            // Behind the screen and above it, on the seats' side.
            assert!(g.0[1] < s.centre[1] - 0.1 && g.0[2] > s.centre[2] && far(*g, *g) == 0.0, "{g:?}");
        }
        let mut aim = Aim::NEW;
        assert_eq!(aim.step((7, 0), goals[0], false, 0.1), goals[0]);
        assert_eq!(aim.step((7, 0), goals[0], true, 0.1), goals[0]);
        let mut last = goals[0];
        for (n, steps) in [(1, 30), (2, 8), (0, 200)] {
            for i in 0..steps {
                let now = aim.step((7, n), goals[n], true, 0.02);
                assert!(far(now, last) < 0.08, "{n} {i}: {}", far(now, last));
                last = now;
            }
        }
        assert_eq!(last, goals[0], "it is there");
        // The screen is bent away while it is used: there without a jump too.
        let mut bent = goals[0];
        bent.0 = std::array::from_fn(|i| bent.0[i] + [0.05, -0.1, 0.03][i]);
        for i in 0..80 {
            let now = aim.step((7, 0), bent, true, 0.02);
            assert!(far(now, last) < 0.02, "{i}: {}", far(now, last));
            last = now;
        }
        assert_eq!(last, bent, "it is there");
        // Another car, or the camera with the title: no way in between.
        assert_eq!(aim.step((8, 1), goals[1], true, 0.02), goals[1]);
        assert_eq!(aim.step((8, 2), goals[2], false, 0.02), goals[2]);
    }

    #[test]
    fn a_camera_not_in_the_car_is_left_alone() {
        let car = Place { axes: axes(0.0, 0.0, 0.0), at: [0.0; 3] };
        let cam = Place { axes: car.axes, at: [9.0, 0.0, 0.0] };
        assert!(between(&cam, 55.0, &car, &square(&dubsta(), 0.4), 0.5).is_none());
        assert!(between(&car, f32::NAN, &car, &square(&dubsta(), 0.4), 0.5).is_none());
        assert!(place(0x10, 1).is_none());
    }
}
