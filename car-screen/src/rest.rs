//! Rests the hidden browser while nobody can see or hear the car screen.
//!
//! After a few seconds its pages are halted: no scripts, no pictures, nothing sent. They stay in memory, so the
//! screen is back at once. After some minutes the websites are closed too, and the page opens them again later.

use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde_json::Value;

use crate::{hidden::Hidden, phone::Phone, web::Web};

/// Long enough to stop what plays, and to save.
const SOON: Duration = Duration::from_secs(3);
/// The page has to have loaded once before it can be halted.
const START: Duration = Duration::from_secs(12);

pub struct Rest {
    phone: Arc<Phone>,
    page: Arc<Hidden>,
    web: Arc<Web>,
    now: Mutex<Now>,
}

struct Now {
    asleep: bool,
    /// Since when nobody wants the picture.
    since: Option<Instant>,
    deep: bool,
}

impl Rest {
    pub fn new(phone: Arc<Phone>, page: Arc<Hidden>, web: Arc<Web>) -> Arc<Self> {
        let me = Arc::new(Self { phone, page, web, now: Mutex::new(Now { asleep: false, since: Some(Instant::now()), deep: false }) });
        let m = me.clone();
        // Seconds until the websites are closed too.
        let deep = std::env::var("CAR_SCREEN_CLOSE_AFTER").ok().and_then(|t| t.parse().ok()).map_or(Duration::from_secs(300), Duration::from_secs);
        std::thread::spawn(move || {
            let began = Instant::now();
            loop {
                std::thread::sleep(Duration::from_millis(500));
                if began.elapsed() > START {
                    m.tick(deep);
                }
            }
        });
        me
    }

    /// What the game said last.
    pub fn heard(&self, v: Value, data: &Path) {
        if let Some(on) = v["power"].as_bool()
            && self.phone.set_power(on)
        {
            let _ = std::fs::write(data.join("power"), if on { "on" } else { "off" });
        }
        let mut now = self.now.lock().unwrap();
        if wanted(&v) {
            now.since = None;
            self.phone.set_game(v);
            if now.asleep {
                // The page connects again when it goes on, and hears the newest state then.
                self.page.rest(false);
                self.web.rest(false);
                now.asleep = false;
                println!("the car screen is awake");
            }
        } else {
            now.since.get_or_insert_with(Instant::now);
            self.phone.set_game(v);
        }
    }

    fn tick(&self, deep: Duration) {
        let mut now = self.now.lock().unwrap();
        let Some(since) = now.since else { return };
        if !now.asleep && since.elapsed() > SOON {
            self.web.rest(true);
            self.page.rest(true);
            (now.asleep, now.deep) = (true, false);
            println!("the car screen rests");
        } else if now.asleep && !now.deep && since.elapsed() > deep {
            now.deep = true;
            self.web.close_all();
        }
    }
}

pub fn wanted(v: &Value) -> bool {
    match v["show"].as_bool() {
        Some(show) => show || v["tip"] == true,
        // A game from before "show" only says whether it can be heard, or whether the engine runs.
        None => v["hear"].as_bool().or(v["engine"].as_bool()) == Some(true),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn who_wants_it() {
        for (v, want) in [
            (json!({"show": true}), true),
            (json!({"show": false, "engine": true}), false),
            (json!({"show": false, "tip": true}), true),
            (json!({"engine": true, "hear": false}), false),
            (json!({"engine": true}), true),
            (json!({}), false),
        ] {
            assert_eq!(wanted(&v), want, "{v}");
        }
    }
}
