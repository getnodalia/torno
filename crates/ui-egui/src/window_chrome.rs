// SPDX-License-Identifier: MIT OR Apache-2.0
//! Desktop window frame chrome: viewport defaults, title-bar window controls, drag/maximize handle,
//! and re-exported resize-edge / stale-input helpers.

pub mod edges;
pub mod input;
pub mod native_menu;

pub use edges::{dpi_scaled_size, resize_border_px, resize_hit, resize_zones};
pub use input::{mark_input_stale, reapply_cursor_on_return, release_press_taken_by_os, release_stale_input};

use egui::{Context, Id, PointerButton, Rect, Sense, Ui, UiBuilder, ViewportBuilder, ViewportCommand};
use nodalia_theme::titlebar::{Insets, Owner, Placement, Side};
use nodalia_theme::window_controls::{self, Action as ControlAction, Labels as ControlLabels};

const DEFAULT_INNER_SIZE: [f32; 2] = [1600.0, 1000.0];
const MIN_INNER_SIZE: [f32; 2] = [960.0, 600.0];

fn handle_id() -> Id {
    Id::unique("window-handle")
}

fn handle_grabbed_key() -> Id {
    handle_id().with("grabbed")
}

fn controls_scope_id() -> Id {
    Id::unique("window-controls")
}

/// Builds the desktop [`ViewportBuilder`] with Torno's window sizing and frame configuration.
pub fn viewport(title: &str, app_id: &str, own_frame: bool) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_inner_size(DEFAULT_INNER_SIZE)
        .with_min_inner_size(MIN_INNER_SIZE)
        .with_title(title)
        .with_app_id(app_id)
        .with_drag_and_drop(true)
        .with_decorations(!own_frame)
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_title_shown(false)
}

/// High-level window management command triggered by chrome buttons, double-click, or script API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowAction {
    Minimize,
    Maximize,
    Restore,
    Toggle,
    Close,
}

impl WindowAction {
    /// Parses a scripted window action identifier.
    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "minimize" => Ok(Self::Minimize),
            "maximize" => Ok(Self::Maximize),
            "restore" => Ok(Self::Restore),
            "toggle" => Ok(Self::Toggle),
            "close" => Ok(Self::Close),
            _ => Err(format!("unknown window action `{name}` (minimize, maximize, restore, toggle, close)")),
        }
    }

    /// Dispatches the corresponding [`ViewportCommand`] to `ctx`.
    pub fn send(self, ctx: &Context) {
        let command = match self {
            Self::Minimize => ViewportCommand::Minimized(true),
            Self::Maximize => ViewportCommand::Maximized(true),
            Self::Restore => ViewportCommand::Maximized(false),
            Self::Toggle => {
                let maximized = ctx.input(|input| input.viewport().maximized == Some(true));
                ViewportCommand::Maximized(!maximized)
            }
            Self::Close => ViewportCommand::Close,
        };
        ctx.send_viewport_cmd(command);
    }
}

impl From<ControlAction> for WindowAction {
    fn from(action: ControlAction) -> Self {
        match action {
            ControlAction::Minimize => Self::Minimize,
            ControlAction::Maximize => Self::Maximize,
            ControlAction::Restore => Self::Restore,
            ControlAction::Close => Self::Close,
        }
    }
}

/// Arrangement of window caption controls inside or outside the title bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowButtons {
    /// Native title bar lives outside the egui viewport; no inset or client drag handle.
    Outside,
    /// macOS system traffic lights overlay the leading side of the title bar.
    Lights,
    /// Client-drawn Nodalia window controls pinned to `Side`.
    Nodalia(Side),
    /// Native Windows caption controls drawn on the right edge via `nodalia-caption`.
    Windows,
}

impl WindowButtons {
    /// Selects the window-button arrangement for the current frame configuration.
    pub fn of(own_frame: bool, under_lights: bool) -> Self {
        match (own_frame, under_lights) {
            (true, _) if nodalia_caption::WANTED => Self::Windows,
            (true, _) => Self::Nodalia(nodalia_theme::titlebar::system_side()),
            (false, true) => Self::Lights,
            (false, false) => Self::Outside,
        }
    }

    /// Horizontal margins reserved at the left and right edges of the title bar.
    pub fn insets(self) -> Insets {
        match self {
            Self::Outside => Insets::default(),
            Self::Lights => Placement { owner: Owner::System, side: Side::Left }.insets(true),
            Self::Nodalia(side) => Placement::nodalia(side).insets(false),
            Self::Windows => Insets { left: 0.0, right: nodalia_caption::WIDTH },
        }
    }

    /// Renders a title bar with background drag/double-click handling, caller `contents` in the
    /// free inset rect, and any client-drawn window buttons on top.
    pub fn title_bar(self, ui: &mut Ui, bar: Rect, contents: impl FnOnce(&mut Ui, Rect)) -> Option<WindowAction> {
        if self != Self::Outside {
            self.run_background_handle(ui, bar);
        }

        let taken = self.insets();
        let left = bar.left() + taken.left;
        let right = (bar.right() - taken.right).max(left);
        let free = Rect::from_min_max(egui::pos2(left, bar.top()), egui::pos2(right, bar.bottom()));
        contents(ui, free);

        self.render_controls(ui, bar)
    }

    fn run_background_handle(self, ui: &mut Ui, bar: Rect) {
        let ctx = ui.ctx();
        let response = ui.interact(bar, handle_id(), Sense::click_and_drag());

        if ctx.input(|input| input.pointer.any_pressed()) {
            let direct_hit = ctx.viewport(|viewport| viewport.hits.click.as_ref().map(|hit| hit.id)) == Some(response.id);
            ctx.data_mut(|data| data.insert_temp(handle_grabbed_key(), direct_hit));
        }

        if response.double_clicked() {
            WindowAction::Toggle.send(ctx);
            return;
        }

        if response.drag_started_by(PointerButton::Primary) {
            let grabbed = ctx.data(|data| data.get_temp::<bool>(handle_grabbed_key())).unwrap_or(false);
            if grabbed {
                input::hand_press_to_os(ctx, ViewportCommand::StartDrag);
            }
        }
    }

    fn render_controls(self, ui: &mut Ui, bar: Rect) -> Option<WindowAction> {
        match self {
            Self::Nodalia(side) => {
                let target = Placement::nodalia(side).controls_rect(bar);
                let dark = torno_theme::is_dark();
                let mode = if dark { nodalia_theme::Mode::Dark } else { nodalia_theme::Mode::Light };
                let palette = torno_theme::ndl::palette(dark);
                let focused = ui.input(|input| input.focused);
                let maximized = ui.ctx().input(|input| input.viewport().maximized == Some(true));
                let labels = ControlLabels {
                    minimize: torno_ui_text::tr("window.minimize"),
                    maximize: torno_ui_text::tr("window.maximize"),
                    restore: torno_ui_text::tr("ui.restore"),
                    close: torno_ui_text::tr("ui.close"),
                };
                let scope = ui.new_child(UiBuilder::new().scope_id(controls_scope_id()).max_rect(target));
                window_controls::show_on(&scope, target, side, &palette, mode, focused, maximized, labels).map(WindowAction::from)
            }
            Self::Windows => {
                let labels = nodalia_caption::Labels {
                    minimize: torno_ui_text::tr_label("Minimize"),
                    maximize: torno_ui_text::tr_label("Maximize"),
                    restore: torno_ui_text::tr_label("Restore"),
                    close: torno_ui_text::tr_label("Close"),
                };
                match nodalia_caption::show(ui, bar, labels)? {
                    ViewportCommand::Minimized(_) => Some(WindowAction::Minimize),
                    ViewportCommand::Maximized(true) => Some(WindowAction::Maximize),
                    ViewportCommand::Maximized(false) => Some(WindowAction::Restore),
                    ViewportCommand::Close => Some(WindowAction::Close),
                    _ => None,
                }
            }
            Self::Outside | Self::Lights => None,
        }
    }
}

/// Returns the rendered rects of the three Nodalia window buttons in canonical
/// `[minimize, maximize_or_restore, close]` order, when present from the prior frame.
#[cfg(test)]
pub(crate) fn control_rects(ctx: &Context, side: Side) -> Option<[Rect; 3]> {
    let scope = controls_scope_id();
    let mut rects = [
        ctx.read_response(scope.with(("ndl_window_control", 0usize)))?.rect,
        ctx.read_response(scope.with(("ndl_window_control", 1usize)))?.rect,
        ctx.read_response(scope.with(("ndl_window_control", 2usize)))?.rect,
    ];
    if side == Side::Left {
        rects.reverse();
    }
    Some(rects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, Pos2, RawInput, vec2};

    fn run_bar(ctx: &Context, events: Vec<Event>, buttons: WindowButtons, maximized: bool) -> (Rect, Option<WindowAction>, Vec<ViewportCommand>) {
        let bar = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 36.0));
        let mut free = Rect::NOTHING;
        let mut action = None;
        let mut raw =
            RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))), events, focused: true, ..Default::default() };
        raw.viewports.entry(egui::ViewportId::ROOT).or_default().maximized = Some(maximized);
        let mut output = ctx.run_ui(raw, |ui| {
            action = buttons.title_bar(ui, bar, |ui, rect| {
                free = rect;
                ui.interact(Rect::from_min_size(rect.min, vec2(60.0, rect.height())), Id::unique("bar-btn"), Sense::click());
            });
        });
        output.textures_delta.clear();
        let cmds = output.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.commands.clone()).unwrap_or_default();
        (free, action, cmds)
    }

    #[test]
    fn the_contents_get_the_bar_without_the_buttons() {
        let ctx = Context::default();
        let (free_out, _, _) = run_bar(&ctx, vec![], WindowButtons::Outside, false);
        assert_eq!(free_out.left(), 0.0);
        assert_eq!(free_out.right(), 800.0);

        let (free_lights, _, _) = run_bar(&ctx, vec![], WindowButtons::Lights, false);
        assert_eq!(free_lights.left(), nodalia_theme::titlebar::MAC_LIGHTS);
        assert_eq!(free_lights.right(), 800.0);

        let (free_right, _, _) = run_bar(&ctx, vec![], WindowButtons::Nodalia(Side::Right), false);
        assert_eq!(free_right.left(), 0.0);
        assert!(free_right.right() < 800.0);

        let (free_left, _, _) = run_bar(&ctx, vec![], WindowButtons::Nodalia(Side::Left), false);
        assert!(free_left.left() > 0.0);
        assert_eq!(free_left.right(), 800.0);

        let (free_win, _, _) = run_bar(&ctx, vec![], WindowButtons::Windows, false);
        assert_eq!(free_win.left(), 0.0);
        assert_eq!(free_win.right(), 800.0 - nodalia_caption::WIDTH);
    }

    #[test]
    fn a_window_has_one_arrangement_of_buttons() {
        assert_eq!(WindowButtons::of(false, false), WindowButtons::Outside);
        assert_eq!(WindowButtons::of(false, true), WindowButtons::Lights);
        let expected_own =
            if nodalia_caption::WANTED { WindowButtons::Windows } else { WindowButtons::Nodalia(nodalia_theme::titlebar::system_side()) };
        assert_eq!(WindowButtons::of(true, false), expected_own);
        assert_eq!(WindowButtons::of(true, true), expected_own);
    }

    #[test]
    fn empty_bar_moves_the_window_and_a_double_click_maximizes_it() {
        let ctx = Context::default();
        let buttons = WindowButtons::Nodalia(Side::Right);
        let empty = Pos2::new(300.0, 18.0);
        run_bar(&ctx, vec![], buttons, false);
        run_bar(
            &ctx,
            vec![
                Event::PointerMoved(empty),
                Event::PointerButton { pos: empty, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
            ],
            buttons,
            false,
        );
        let (_, _, cmds) = run_bar(&ctx, vec![Event::PointerMoved(Pos2::new(340.0, 18.0))], buttons, false);
        assert!(cmds.contains(&ViewportCommand::StartDrag));

        let ctx2 = Context::default();
        run_bar(&ctx2, vec![], buttons, false);
        for _ in 0..2 {
            run_bar(
                &ctx2,
                vec![
                    Event::PointerMoved(empty),
                    Event::PointerButton { pos: empty, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
                ],
                buttons,
                false,
            );
            let (_, _, cmds) = run_bar(
                &ctx2,
                vec![
                    Event::PointerMoved(empty),
                    Event::PointerButton { pos: empty, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
                ],
                buttons,
                false,
            );
            if cmds.contains(&ViewportCommand::Maximized(true)) {
                return;
            }
        }
        panic!("double-click on empty title bar must toggle maximize");
    }

    #[test]
    fn the_buttons_ask_and_the_app_decides() {
        let ctx = Context::default();
        let buttons = WindowButtons::Nodalia(Side::Right);
        run_bar(&ctx, vec![], buttons, false);
        let [min_r, max_r, close_r] = control_rects(&ctx, Side::Right).expect("three window control rects");
        for (rect, expected) in [(min_r, WindowAction::Minimize), (max_r, WindowAction::Maximize), (close_r, WindowAction::Close)] {
            let at = rect.center();
            run_bar(
                &ctx,
                vec![
                    Event::PointerMoved(at),
                    Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
                ],
                buttons,
                false,
            );
            let (_, action, cmds) = run_bar(
                &ctx,
                vec![
                    Event::PointerMoved(at),
                    Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
                ],
                buttons,
                false,
            );
            assert_eq!(action, Some(expected));
            assert!(cmds.is_empty(), "clicking a window button asks the caller rather than sending ViewportCommand directly");
        }
    }

    #[test]
    fn every_action_has_a_name() {
        for (name, expected) in [
            ("minimize", WindowAction::Minimize),
            ("maximize", WindowAction::Maximize),
            ("restore", WindowAction::Restore),
            ("toggle", WindowAction::Toggle),
            ("close", WindowAction::Close),
        ] {
            assert_eq!(WindowAction::parse(name), Ok(expected));
        }
        assert_eq!(WindowAction::parse("zoom"), Err("unknown window action `zoom` (minimize, maximize, restore, toggle, close)".to_owned()));
    }

    #[test]
    fn only_a_window_with_its_own_frame_drops_the_systems() {
        assert_eq!(viewport("Torno", "id", true).decorations, Some(false));
        assert_eq!(viewport("Torno", "id", false).decorations, Some(true));
    }
}
