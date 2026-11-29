// SPDX-License-Identifier: GPL-3.0-or-later
//! Opt-in handled-pointer-event to Cairo-frame completion probe. No document dumps.
use std::{fs::File, io::Write, time::Instant};
pub(super) struct Probe {
    file: File,
    start: Instant,
    first: Option<Instant>,
    last: Option<Instant>,
    events: usize,
    frame: u64,
}
impl Probe {
    pub fn from_environment() -> Option<Self> {
        let path = std::env::var_os("BEZZIATOR_FRAME_TIMING")?;
        match File::create(path) {
            Ok(file) => Some(Self {
                file,
                start: Instant::now(),
                first: None,
                last: None,
                events: 0,
                frame: 0,
            }),
            Err(error) => {
                eprintln!("Frame timing probe unavailable: {error}");
                None
            }
        }
    }
    pub fn input(&mut self) {
        let now = Instant::now();
        self.first.get_or_insert(now);
        self.last = Some(now);
        self.events += 1;
    }
    pub fn frame(
        &mut self,
        draw: Instant,
        success: bool,
        revision: u64,
        generation: u64,
        appearance_pending: bool,
    ) {
        let now = Instant::now();
        let Some(first) = self.first.take() else {
            return;
        };
        let last = self.last.take().unwrap();
        self.frame += 1;
        let value = serde_json::json!({"frame":self.frame,"elapsed_ms":now.duration_since(self.start).as_secs_f64()*1000.,"events":self.events,"first_input_to_draw_ms":now.duration_since(first).as_secs_f64()*1000.,"last_input_to_draw_ms":now.duration_since(last).as_secs_f64()*1000.,"draw_ms":now.duration_since(draw).as_secs_f64()*1000.,"success":success,"revision":revision,"render_generation":generation,"appearance_pending":appearance_pending});
        self.events = 0;
        let _ = writeln!(self.file, "{value}");
    }
}
