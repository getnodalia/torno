// SPDX-License-Identifier: MIT OR Apache-2.0
//! The large surfaces a ribbon tab recolours, their cross-fade and the motion it follows.

use egui::Color32;
use nodalia_theme::duration;
use torno_color::srgb as transfer;

use crate::Tokens;

/// The surfaces that fade when the ribbon tab changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surfaces {
    pub panel: Color32,
    pub top: Color32,
    pub bottom: Color32,
}

impl Surfaces {
    pub fn of(tokens: Tokens) -> Self {
        Self { panel: tokens.panel, top: tokens.viewport_top, bottom: tokens.viewport_bottom }
    }

    pub fn apply(self, tokens: &mut Tokens) {
        tokens.panel = self.panel;
        tokens.viewport_top = self.top;
        tokens.viewport_bottom = self.bottom;
    }

    /// Eased blend in Oklab; the ends are exact, and a NaN `progress` gives `to`.
    pub fn blend(self, to: Self, progress: f32) -> Self {
        if progress <= 0.0 {
            return self;
        }
        if progress >= 1.0 || progress.is_nan() {
            return to;
        }
        let t = panel_motion_ease(progress);
        Self { panel: blend(self.panel, to.panel, t), top: blend(self.top, to.top, t), bottom: blend(self.bottom, to.bottom, t) }
    }
}

/// A cross-fade between two sets of surfaces, on the host's clock in seconds.
#[derive(Clone, Copy)]
pub struct Fade {
    pub from: Surfaces,
    pub to: Surfaces,
    pub start: f64,
    pub seconds: f64,
}

impl Fade {
    /// What to show at `now`, and whether the fade is still running.
    pub fn sample(self, now: f64) -> (Surfaces, bool) {
        if !now.is_finite() || self.seconds.is_nan() || self.seconds <= 0.0 {
            return (self.to, false);
        }
        let progress = ((now - self.start) / self.seconds).clamp(0.0, 1.0);
        (self.from.blend(self.to, progress as f32), progress < 1.0)
    }
}

/// Cubic ease-out; a non-finite `progress` reads as finished.
pub fn panel_motion_ease(progress: f32) -> f32 {
    if !progress.is_finite() {
        return 1.0;
    }
    let left = 1.0 - progress.clamp(0.0, 1.0);
    1.0 - left * left * left
}

/// Seconds a panel takes to move: the context's animation time within NDL's fast..normal band.
pub fn panel_motion_duration(ctx: &egui::Context, reduced: bool) -> f32 {
    let time = ctx.global_style().animation_time;
    if reduced || !time.is_finite() || time <= 0.0 {
        return 0.0;
    }
    time.clamp(duration::FAST as f32 / 1000.0, duration::NORMAL as f32 / 1000.0)
}

fn blend(from: Color32, to: Color32, t: f32) -> Color32 {
    let t = f64::from(t);
    let lerp = |a: f64, b: f64| a + (b - a) * t;
    let [r1, g1, b1, a1] = from.to_srgba_unmultiplied();
    let [r2, g2, b2, a2] = to.to_srgba_unmultiplied();
    let (from, to) = (oklab([r1, g1, b1]), oklab([r2, g2, b2]));
    let [r, g, b] = from_oklab([lerp(from[0], to[0]), lerp(from[1], to[1]), lerp(from[2], to[2])]);
    let a = lerp(f64::from(a1), f64::from(a2)).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Björn Ottosson's Oklab, from 8-bit sRGB.
fn oklab(rgb: [u8; 3]) -> [f64; 3] {
    let [r, g, b] = rgb.map(transfer::decode8);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

fn from_oklab([lightness, a, b]: [f64; 3]) -> [u8; 3] {
    let l = (lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m = (lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s = (lightness - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
    [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
    ]
    .map(transfer::encode8)
}
