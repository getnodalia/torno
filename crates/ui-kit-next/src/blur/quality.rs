// SPDX-License-Identifier: MIT OR Apache-2.0
//! How strong the blur is, how many steps it takes, and when to ask less of a slow GPU.

use super::PaintedFrame;

const MAX_RADIUS: f32 = 60.0;
const MAX_LEVELS: usize = 5;
const MIN_LEVELS: usize = 2;
/// A frame slower than this counts against the quality.
const SLOW_MS: f64 = 22.0;
/// Consecutive slow frames before the quality drops.
const SLOW_FRAMES: u8 = 60;
const REMEMBERED: usize = 64;

/// The radius in physical pixels, when it is one the blur takes.
pub fn validate_radius(radius: f32) -> Result<f32, &'static str> {
    if radius.is_finite() && (0.0..=MAX_RADIUS).contains(&radius) {
        Ok(radius)
    } else {
        Err("blur radius must be finite and between 0 and 60 physical pixels")
    }
}

/// The halving steps and the sample reach of a radius; `None` when there is nothing to blur.
pub fn schedule(radius: f32) -> Option<(usize, f32)> {
    schedule_capped(radius, MAX_LEVELS)
}

/// [`schedule`] with at most `cap` steps (itself within 2..=5).
pub fn schedule_capped(radius: f32, cap: usize) -> Option<(usize, f32)> {
    let radius = validate_radius(radius).ok().filter(|r| *r > 0.0)?;
    let (levels, spread): (usize, f32) = match radius {
        r if r <= 8.0 => (2, 15.0),
        r if r <= 18.0 => (3, 63.0),
        r if r <= 30.0 => (4, 255.0),
        _ => (5, 1023.0),
    };
    let capped = levels.min(cap.clamp(MIN_LEVELS, MAX_LEVELS));
    // 4^levels - 1
    let spread = match capped {
        2 => 15.0,
        3 => 63.0,
        4 => 255.0,
        5 => 1023.0,
        _ => spread,
    };
    Some((capped, radius / 2.0 / (35.0_f32 / 18.0 * spread).sqrt()))
}

/// Lowers the quality on a GPU that cannot keep up.
#[derive(Debug)]
pub struct Guard {
    /// The most steps the blur may take.
    pub cap: usize,
    pub streak: u8,
    /// The person has not yet been told that the quality dropped.
    pub notice: bool,
    /// The person took the quality back.
    pub opted_out: bool,
    announced: bool,
}

impl Default for Guard {
    fn default() -> Self {
        Self { cap: MAX_LEVELS, streak: 0, notice: false, opted_out: false, announced: false }
    }
}

impl Guard {
    pub fn reset(&mut self) {
        self.streak = 0;
    }

    pub fn observe(&mut self, radius: f32, interval_ms: f64, eligible: bool) {
        let can_drop = schedule_capped(radius, self.cap).is_some_and(|(levels, _)| levels > MIN_LEVELS);
        if !(eligible && interval_ms > SLOW_MS && can_drop && !self.opted_out) {
            self.streak = 0;
            return;
        }
        self.streak = self.streak.saturating_add(1);
        if self.streak >= SLOW_FRAMES {
            self.streak = 0;
            self.cap = self.cap.clamp(MIN_LEVELS + 1, MAX_LEVELS) - 1;
            if !self.announced {
                self.announced = true;
                self.notice = true;
            }
        }
    }

    /// The person takes the quality back; it is not lowered again.
    pub fn undo(&mut self) {
        self.cap = MAX_LEVELS;
        self.streak = 0;
        self.notice = false;
        self.opted_out = true;
    }
}

/// What the host keeps beside the blur from frame to frame.
#[derive(Default)]
pub struct Session {
    pub guard: Guard,
    pub harness_radius: Option<f32>,
    pub harness_unavailable: Option<&'static str>,
    pub evidence_fixture: Option<&'static str>,
    setting: Option<(u64, u32)>,
    last: Option<u64>,
    dismissed: Vec<u64>,
}

impl Session {
    /// Feeds the guard with the last painted frame. Call once per frame.
    pub fn sample(&mut self, ctx: &egui::Context, revision: u64, radius: f32, available: bool, paint: Option<PaintedFrame>) {
        let setting = Some((revision, radius.to_bits()));
        if self.setting != setting {
            self.setting = setting;
            self.restart();
        }
        let visible = ctx.input(|i| i.viewport().visible()) != Some(false);
        let Some(paint) = paint.filter(|_| available && radius > 0.0 && visible) else {
            self.restart();
            return;
        };
        if self.last == Some(paint.frame) {
            return;
        }
        let consecutive = self.last.is_none_or(|last| last.checked_add(1) == Some(paint.frame));
        self.last = Some(paint.frame);
        let eligible = consecutive && paint.continuous && ctx.has_requested_repaint() && paint.interval_ms.is_some();
        self.guard.observe(radius, paint.interval_ms.unwrap_or(0.0), eligible);
    }

    fn restart(&mut self) {
        self.guard.reset();
        self.last = None;
    }

    pub fn dismissed(&self, key: u64) -> bool {
        self.dismissed.contains(&key)
    }

    pub fn dismiss(&mut self, key: u64) {
        if self.dismissed(key) {
            return;
        }
        if self.dismissed.len() >= REMEMBERED {
            self.dismissed.remove(0);
        }
        self.dismissed.push(key);
    }
}
