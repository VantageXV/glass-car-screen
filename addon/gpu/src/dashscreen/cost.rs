//! What the car screen costs, in the log every ten seconds while its picture
//! changes: how often each of its steps ran, how long on average and at
//! most, and what they moved. Nothing is measured with the log off.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

#[derive(Clone, Copy)]
pub enum Step {
    /// A picture of the program's read off its connection.
    Received,
    /// A picture lit and written to upload memory, on the screen's thread.
    Drawn,
    /// The copies handed to a submission, on the thread that submits.
    Submitted,
    /// The car's data and radio read, on the title's thread.
    Game,
    /// The camera, on the title's thread.
    Camera,
}

const STEPS: usize = 5;
/// Per step: times, microseconds, the most microseconds, bytes.
static SPENT: [[AtomicU64; 4]; STEPS] = [const { [const { AtomicU64::new(0) }; 4] }; STEPS];
/// Copies sent where the graphics queue had nothing to wait for, and those
/// it waited for the compute queue for.
static SENT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| tracing::enabled!(tracing::Level::INFO))
}

pub fn timed<R>(step: Step, f: impl FnOnce() -> R) -> R {
    if !on() {
        return f();
    }
    let began = Instant::now();
    let r = f();
    spent(step, began, 0);
    r
}

pub fn spent(step: Step, began: Instant, bytes: u64) {
    if !on() {
        return;
    }
    let micros = began.elapsed().as_micros() as u64;
    let s = &SPENT[step as usize];
    s[0].fetch_add(1, Relaxed);
    s[1].fetch_add(micros, Relaxed);
    s[2].fetch_max(micros, Relaxed);
    s[3].fetch_add(bytes, Relaxed);
}

pub(super) fn sent(waits: bool) {
    SENT[usize::from(waits)].fetch_add(1, Relaxed);
}

/// The line, if it is time for one.
pub(super) fn say() {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    if !on() {
        return;
    }
    let mut last = super::lock(&LAST);
    let since = last.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
    if since < 10.0 {
        return;
    }
    *last = Some(Instant::now());
    let [free, waited] = [0, 1].map(|i| SENT[i].swap(0, Relaxed));
    let told: [String; STEPS] = std::array::from_fn(|i| {
        let [n, micros, most, bytes] = [0, 1, 2, 3].map(|k| SPENT[i][k].swap(0, Relaxed));
        let ms = |v: f32| v / 1000.0;
        let size = if bytes == 0 { String::new() } else { format!(", {} KB each", bytes / n.max(1) / 1024) };
        format!("{:.1}/s, {:.3} ms, worst {:.2}{size}", n as f32 / since, ms(micros as f32 / n.max(1) as f32), ms(most as f32))
    });
    let [received, drawn, submitted, game, camera] = &told;
    if !drawn.starts_with("0.0/s") || !received.starts_with("0.0/s") {
        tracing::info!(received, drawn, submitted, sent_free = free, sent_waiting = waited, game, camera, "car screen: what it costs");
    }
}
