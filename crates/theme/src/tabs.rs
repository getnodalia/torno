// SPDX-License-Identifier: MIT OR Apache-2.0
//! The accent of each ribbon tab: which ramp it uses and what is drawn in it.

use std::sync::OnceLock;

use egui::{Color32, Stroke, StrokeKind};
use nodalia_theme::border_width;

use crate::Tokens;
use crate::color::{black_or_white, composite, contrast_ratio};
use crate::panel::TEXT_CONTRAST;

/// A set of accent tokens a tab can draw in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AccentRamp {
    #[default]
    Main,
    Sketch,
    Surface,
    Mesh,
    Form,
    Sheet,
    Render,
}

impl AccentRamp {
    pub const ALL: [AccentRamp; 7] = [Self::Main, Self::Sketch, Self::Surface, Self::Mesh, Self::Form, Self::Sheet, Self::Render];
}

/// How one ribbon tab looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabStyle {
    pub name: &'static str,
    pub ramp: AccentRamp,
    pub icon_accent: Option<&'static str>,
}

/// The application's ribbon tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabTable(&'static [TabStyle]);

impl TabTable {
    pub const fn new(tabs: &'static [TabStyle]) -> Self {
        Self(tabs)
    }

    pub fn names(&self) -> impl ExactSizeIterator<Item = &'static str> {
        self.0.iter().map(|tab| tab.name)
    }

    pub fn get(&self, name: &str) -> Option<&'static TabStyle> {
        self.0.iter().find(|tab| tab.name == name)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    pub fn icon_accent(&self, name: &str) -> Option<&'static str> {
        self.get(name).and_then(|tab| tab.icon_accent)
    }

    /// The accent of a tab; an unlisted tab has the main one.
    pub fn accent(&self, tokens: &Tokens, name: &str) -> TabAccent {
        TabAccent::for_ramp(tokens, self.get(name).map(|tab| tab.ramp).unwrap_or_default())
    }
}

static TABS: OnceLock<TabTable> = OnceLock::new();

/// Sets the process's tab table once; true if the installed table is `table`.
pub fn install_tabs(table: TabTable) -> bool {
    *TABS.get_or_init(|| table) == table
}

pub fn installed_tabs() -> TabTable {
    TABS.get().copied().unwrap_or(TabTable::new(&[]))
}

/// What a context remembers about the tab being shown.
#[derive(Clone, Copy)]
struct Current {
    accent: TabAccent,
    icon_accent: Option<&'static str>,
    focus: Option<AccentRamp>,
    tool_active: bool,
}

fn current_id() -> egui::Id {
    egui::Id::unique("torno-theme/tab-accent")
}

fn stored(ctx: &egui::Context) -> Option<Current> {
    ctx.data(|data| data.get_temp(current_id()))
}

/// A tab's fill, label ink and tint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabAccent {
    pub color: Color32,
    pub ink: Color32,
    pub soft: Color32,
}

impl TabAccent {
    /// The ramp's colours, with an ink that reads on the tint even if a theme's slots are poor.
    pub fn for_ramp(tokens: &Tokens, ramp: AccentRamp) -> Self {
        let t = tokens;
        let [color, ink, soft] = match ramp {
            AccentRamp::Main => [t.accent, t.selected_ink, t.accent_soft],
            AccentRamp::Sketch => [t.sketch_accent, t.sketch_ink, t.sketch_soft],
            AccentRamp::Surface => [t.surface_fill, t.surface_ink, t.surface_soft],
            AccentRamp::Mesh => [t.mesh_fill, t.mesh_ink, t.mesh_soft],
            AccentRamp::Form => [t.form_fill, t.form_tab_ink, t.form_soft],
            AccentRamp::Sheet => [t.sheet_fill, t.sheet_ink, t.sheet_soft],
            AccentRamp::Render => [t.render_fill, t.render_ink, t.render_soft],
        };
        let ground = composite(soft, t.panel);
        let ink = [ink, color, t.text]
            .into_iter()
            .find(|candidate| contrast_ratio(*candidate, ground) >= TEXT_CONTRAST)
            .unwrap_or_else(|| black_or_white(ground));
        Self { color, ink, soft }
    }

    /// The ink for text and icons on the fill.
    pub fn on_fill(self, tokens: &Tokens) -> Color32 {
        [tokens.on_accent, tokens.tab_on_fill_dark]
            .into_iter()
            .find(|candidate| contrast_ratio(*candidate, self.color) >= TEXT_CONTRAST)
            .unwrap_or_else(|| black_or_white(self.color))
    }

    /// The accent last set on this context, else the main one.
    pub fn current(ctx: &egui::Context) -> Self {
        stored(ctx).map_or_else(|| Self::for_ramp(&Tokens::get(), AccentRamp::Main), |current| current.accent)
    }

    pub fn current_icon_accent(ctx: &egui::Context) -> Option<&'static str> {
        stored(ctx).and_then(|current| current.icon_accent)
    }

    /// Remembers the shown tab in `ctx` without restyling anything.
    pub fn set_current(self, icon_accent: Option<&'static str>, focus: Option<AccentRamp>, tool_active: bool, ctx: &egui::Context) {
        let current = Current { accent: self, icon_accent, focus, tool_active };
        ctx.data_mut(|data| data.insert_temp(current_id(), current));
    }

    /// Rings a focused number field of an active tool in the tool's accent, when that is not the
    /// accent egui already rings it with.
    pub fn number_focus(ui: &egui::Ui, response: &egui::Response) {
        let Some(current) = stored(ui.ctx()).filter(|current| current.tool_active && response.has_focus()) else {
            return;
        };
        let tokens = Tokens::get();
        let color = current.focus.map_or(current.accent.color, |ramp| Self::for_ramp(&tokens, ramp).color);
        if color != tokens.accent {
            let ring = response.rect.shrink(border_width::THIN);
            ui.painter().rect_stroke(ring, tokens.radius_sm, Stroke::new(border_width::THIN, color), StrokeKind::Inside);
        }
    }
}
