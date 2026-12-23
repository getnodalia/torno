//! How much work a radius takes, and doing less of it when frames run late.

use std::collections::VecDeque;

use super::PaintedFrame;

/// The largest radius, in physical pixels.
const MOST_RADIUS: f32 = 60.0;
/// The fewest and the most times the picture is halved.
const LEVELS: (usize, usize) = (2, 5);
/// The largest radius each number of halvings below the most is used for.
const LEVELS_UP_TO: [(f32, usize); 3] = [(8.0, 2), (18.0, 3), (30.0, 4)];

/// A frame slower than this is late.
const LATE_MS: f64 = 22.0;
/// So many late frames in a row take one level away.
const LATE_FRAMES: u8 = 60;
/// The notices remembered as closed.
const MOST_DISMISSED: usize = 64;

/// The radius, if it is one the blur can draw.
pub fn validate_radius(radius: f32) -> Result<f32, &'static str> {
    // NaN and the infinities are outside every range.
    (0.0..=MOST_RADIUS).contains(&radius).then_some(radius).ok_or("blur radius must be finite and between 0 and 60 physical pixels")
}

/// The halvings for `radius` and how far apart each pass samples, in its input's texels.
/// `None` when there is nothing to blur.
pub fn schedule(radius: f32) -> Option<(usize, f32)> {
    schedule_capped(radius, LEVELS.1)
}

/// [`schedule`] with at most `cap` halvings. Fewer halvings are cheaper and coarser; the samples
/// spread out so the blur stays as wide.
pub fn schedule_capped(radius: f32, cap: usize) -> Option<(usize, f32)> {
    let radius = validate_radius(radius).ok().filter(|radius| *radius > 0.0)?;
    let wanted = LEVELS_UP_TO.iter().find(|(up_to, _)| radius <= *up_to).map_or(LEVELS.1, |(_, levels)| *levels);
    let levels = wanted.min(cap.clamp(LEVELS.0, LEVELS.1));
    // Samples one texel apart spread the picture by a variance of 1/2 going down and 4/3 coming
    // up. A level's texel is twice the one before, so its variance counts four times as much
    // (coming up, the input is the smaller picture: 4/3 of 4). The sum of that series, for each
    // axis, is 35/18 (4^levels - 1). The radius is two standard deviations.
    let spread = (35.0 / 18.0 * (4.0_f32.powi(levels as i32) - 1.0)).sqrt();
    Some((levels, radius / 2.0 / spread))
}

/// Lowers the quality when blurred frames keep arriving late, and says so once.
#[derive(Debug)]
pub struct Guard {
    /// The most halvings allowed now.
    pub cap: usize,
    /// Late frames in a row.
    pub streak: u8,
    /// The person should be told the quality was lowered.
    pub notice: bool,
    /// The person asked for full quality back: the guard no longer acts.
    pub opted_out: bool,
    told: bool,
}

impl Default for Guard {
    fn default() -> Self {
        Self { cap: LEVELS.1, streak: 0, notice: false, opted_out: false, told: false }
    }
}

impl Guard {
    /// Start counting late frames again.
    pub fn reset(&mut self) {
        self.streak = 0;
    }

    /// A blurred frame took `interval_ms`. `eligible` is false for a frame that proves nothing:
    /// a lone repaint, a hidden window, no blur painted.
    pub fn observe(&mut self, radius: f32, interval_ms: f64, eligible: bool) {
        let levels = schedule_capped(radius, self.cap).map_or(0, |(levels, _)| levels);
        let late = interval_ms.is_finite() && interval_ms > LATE_MS;
        if !eligible || !late || self.opted_out || levels <= LEVELS.0 {
            return self.reset();
        }
        self.streak += 1;
        if self.streak < LATE_FRAMES {
            return;
        }
        self.reset();
        self.cap = levels - 1;
        self.notice |= !self.told;
        self.told = true;
    }

    /// Back to full quality, and no more lowering in this session.
    pub fn undo(&mut self) {
        *self = Self { opted_out: true, told: self.told, ..Self::default() };
    }
}

/// The blur's state for one run of the app; none of it is saved.
#[derive(Default)]
pub struct Session {
    pub guard: Guard,
    /// A radius the control channel asked for, over the theme's.
    pub harness_radius: Option<f32>,
    /// A reason the control channel asked to show; it never makes an unavailable blur available.
    pub harness_unavailable: Option<&'static str>,
    pub evidence_fixture: Option<&'static str>,
    /// The theme's revision and the radius the guard is counting for.
    subject: Option<(u64, u32)>,
    /// The last interface frame and the last painted frame looked at.
    seen: Option<u64>,
    painted: Option<u64>,
    dismissed: VecDeque<u64>,
}

impl Session {
    /// Show the guard the last painted frame. Called once a frame; the interface's extra layout
    /// passes over one frame count as one.
    pub fn sample(&mut self, ctx: &egui::Context, revision: u64, radius: f32, available: bool, paint: Option<PaintedFrame>) {
        let frame = ctx.cumulative_frame_nr();
        if self.seen.replace(frame) == Some(frame) {
            return;
        }
        let before = std::mem::replace(&mut self.painted, paint.map(|paint| paint.frame));
        let subject = Some((revision, radius.to_bits()));
        if std::mem::replace(&mut self.subject, subject) != subject {
            return self.guard.reset();
        }
        // The frame just before this one, not looked at yet, and in the middle of a run.
        let fresh = |paint: &PaintedFrame| paint.continuous && paint.frame.checked_add(1) == Some(frame) && before != Some(paint.frame);
        let shown = || ctx.requested_repaint_last_pass() && ctx.input(|input| input.viewport().visible() != Some(false));
        let counted = paint.filter(fresh).filter(|_| available && radius > 0.0 && shown());
        self.guard.observe(radius, counted.and_then(|paint| paint.interval_ms).unwrap_or_default(), counted.is_some());
    }

    /// Whether the notice `key` was closed.
    pub fn dismissed(&self, key: u64) -> bool {
        self.dismissed.contains(&key)
    }

    /// Remember that the notice `key` was closed; the oldest is forgotten when there are many.
    pub fn dismiss(&mut self, key: u64) {
        if self.dismissed(key) {
            return;
        }
        self.dismissed.push_back(key);
        if self.dismissed.len() > MOST_DISMISSED {
            self.dismissed.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The spread the comment in `schedule_capped` works out, added up pass by pass.
    #[test]
    fn the_passes_add_up_to_the_radius_at_every_quality() {
        for radius in [1.0_f32, 8.0, 18.0, 30.0, 60.0] {
            for cap in 0..=7 {
                let (levels, offset) = schedule_capped(radius, cap).unwrap();
                let variance: f32 = (0..levels as i32)
                    .map(|level| {
                        let texel = 2.0_f32.powi(level) * offset;
                        0.5 * texel.powi(2) + 4.0 / 3.0 * (2.0 * texel).powi(2)
                    })
                    .sum();
                assert!((2.0 * variance.sqrt() - radius).abs() < 1e-3 * radius, "{radius} at {cap}: {levels} levels");
            }
        }
    }

    #[test]
    fn closed_notices_are_remembered_up_to_a_limit() {
        let mut session = Session::default();
        for key in 0..=MOST_DISMISSED as u64 {
            session.dismiss(key);
            session.dismiss(key);
        }
        assert!(!session.dismissed(0) && session.dismissed(1) && session.dismissed(MOST_DISMISSED as u64));
        assert_eq!(session.dismissed.len(), MOST_DISMISSED);
    }
}
