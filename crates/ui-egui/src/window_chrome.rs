// SPDX-License-Identifier: MIT OR Apache-2.0
//! The frame Torno gives its window: how the window is created, the title bar it draws in the
//! application bar, and what its buttons ask for.
//!
//! The bar belongs to one of three arrangements ([`WindowButtons`]): the desktop draws a title bar
//! of its own, macOS lays its traffic lights over ours, or Torno draws the buttons: the Nodalia
//! controls ([`nodalia_theme::window_controls`]) on the side the desktop keeps them, and on
//! Windows that system's own style (`nodalia-caption`), whose Maximize offers the snap layouts.
//! [`edges`] has the resize border and [`input`] the presses the system takes from the app.

use egui::{Id, PointerButton, Rect, Sense, Ui, UiBuilder, ViewportBuilder, ViewportCommand};
use nodalia_theme::titlebar::{Insets, Placement, Side, system_side};
use nodalia_theme::{Mode, window_controls};

pub mod edges;
pub mod input;
pub mod native_menu;

pub use edges::{dpi_scaled_size, resize_border_px, resize_hit, resize_zones};
pub use input::{mark_input_stale, reapply_cursor_on_return, release_press_taken_by_os, release_stale_input};

/// The window an app opens with. `app_id` is the reverse-DNS id of its desktop entry. With
/// `own_frame` the system draws no decorations and the application bar is the title bar; macOS
/// always runs the content under its own transparent one.
pub fn viewport(title: &str, app_id: &str, own_frame: bool) -> ViewportBuilder {
    let sized = ViewportBuilder::default().with_inner_size([1600.0, 1000.0]).with_min_inner_size([960.0, 600.0]);
    let named = sized.with_title(title).with_app_id(app_id).with_drag_and_drop(true);
    named.with_decorations(!own_frame).with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false)
}

/// Something the window can be asked to do, from its buttons or by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowAction {
    Minimize,
    Maximize,
    Restore,
    /// Whichever of maximize and restore applies.
    Toggle,
    Close,
}

/// The names the control channel uses.
const ACTIONS: [(&str, WindowAction); 5] = [
    ("minimize", WindowAction::Minimize),
    ("maximize", WindowAction::Maximize),
    ("restore", WindowAction::Restore),
    ("toggle", WindowAction::Toggle),
    ("close", WindowAction::Close),
];

impl WindowAction {
    pub fn parse(name: &str) -> Result<Self, String> {
        match ACTIONS.iter().find(|(known, _)| *known == name) {
            Some((_, action)) => Ok(*action),
            None => Err(format!("unknown window action `{name}` ({})", ACTIONS.map(|(known, _)| known).join(", "))),
        }
    }

    /// Carries the action out. Closing is immediate, so ask about unsaved work before.
    pub fn send(self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(match self {
            Self::Minimize => ViewportCommand::Minimized(true),
            Self::Maximize => ViewportCommand::Maximized(true),
            Self::Restore => ViewportCommand::Maximized(false),
            Self::Toggle => ViewportCommand::Maximized(!is_maximized(ctx)),
            Self::Close => ViewportCommand::Close,
        });
    }
}

impl From<window_controls::Action> for WindowAction {
    fn from(action: window_controls::Action) -> Self {
        use window_controls::Action;
        match action {
            Action::Minimize => Self::Minimize,
            Action::Maximize => Self::Maximize,
            Action::Restore => Self::Restore,
            Action::Close => Self::Close,
        }
    }
}

fn is_maximized(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized == Some(true))
}

/// Where the window's buttons are, seen from the application bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowButtons {
    /// In a title bar the desktop draws above the app. The bar is then plain content.
    Outside,
    /// Over the bar's left end: macOS's traffic lights.
    Lights,
    /// In the bar, drawn by Torno.
    Nodalia(Side),
    /// Windows-style buttons at the bar's right end.
    Windows,
}

impl WindowButtons {
    /// The arrangement of a window whose frame is Torno's (`own_frame`) or whose content runs
    /// under macOS's title bar (`under_lights`).
    pub fn of(own_frame: bool, under_lights: bool) -> Self {
        match (own_frame, under_lights) {
            (true, _) if nodalia_caption::WANTED => Self::Windows,
            (true, _) => Self::Nodalia(system_side()),
            (false, true) => Self::Lights,
            (false, false) => Self::Outside,
        }
    }

    /// The space the buttons take at each end of the bar.
    pub fn insets(self) -> Insets {
        match self {
            Self::Outside => Insets::default(),
            Self::Lights => Placement { owner: nodalia_theme::titlebar::Owner::System, side: Side::Left }.insets(true),
            Self::Nodalia(side) => Placement::nodalia(side).insets(false),
            Self::Windows => Insets { right: nodalia_caption::WIDTH, ..Insets::default() },
        }
    }

    /// Draws a title bar in `bar`: `contents` get the part the buttons leave, and empty space
    /// moves the window. Returns what a button asked for, for the app to run.
    pub fn title_bar(self, ui: &mut Ui, bar: Rect, contents: impl FnOnce(&mut Ui, Rect)) -> Option<WindowAction> {
        if self != Self::Outside {
            // Before the contents: a widget added later is above it and keeps its own presses.
            window_handle(ui, bar);
        }
        let taken = self.insets();
        let free = bar.with_min_x(bar.left() + taken.left).with_max_x((bar.right() - taken.right).max(bar.left() + taken.left));
        contents(ui, free);
        match self {
            Self::Nodalia(side) => controls(ui, bar, side),
            Self::Windows => windows_captions(ui, bar),
            _ => None,
        }
    }
}

/// The part of the bar that stands for the window: drag it to move, double-click it to maximize
/// or restore.
fn window_handle(ui: &Ui, bar: Rect) {
    let ctx = ui.ctx();
    let handle = ui.interact(bar, Id::unique("window-handle"), Sense::click_and_drag());
    // A drag that begins on a button (which only senses clicks) is passed down to the handle, so
    // what the press itself hit decides whether the window moves.
    let grabbed = handle.id.with("grabbed");
    if ctx.input(|i| i.pointer.any_pressed()) {
        let on_handle = ctx.viewport(|v| v.hits.click.as_ref().map(|hit| hit.id)) == Some(handle.id);
        ctx.data_mut(|d| d.insert_temp(grabbed, on_handle));
    }
    if handle.double_clicked() {
        WindowAction::Toggle.send(ctx);
    } else if handle.drag_started_by(PointerButton::Primary) && ctx.data(|d| d.get_temp(grabbed)) == Some(true) {
        input::hand_press_to_os(ctx, ViewportCommand::StartDrag);
    }
}

fn controls_scope() -> Id {
    Id::unique("window-controls")
}

/// The Nodalia window controls at `side` of `bar`.
fn controls(ui: &mut Ui, bar: Rect, side: Side) -> Option<WindowAction> {
    use torno_ui_text::tr;
    let at = Placement::nodalia(side).controls_rect(bar);
    let (dark, focused, maximized) = (torno_theme::is_dark(), ui.input(|i| i.focused), is_maximized(ui.ctx()));
    let mode = if dark { Mode::Dark } else { Mode::Light };
    let labels = window_controls::Labels {
        minimize: tr("window.minimize"),
        maximize: tr("window.maximize"),
        restore: tr("ui.restore"),
        close: tr("ui.close"),
    };
    let scope = ui.new_child(UiBuilder::new().scope_id(controls_scope()).max_rect(at));
    window_controls::show_on(&scope, at, side, &torno_theme::ndl::palette(dark), mode, focused, maximized, labels).map(WindowAction::from)
}

fn windows_captions(ui: &Ui, bar: Rect) -> Option<WindowAction> {
    let text = |id: &str| torno_ui_text::tr_label(id).to_string();
    let (minimize, maximize, restore, close) = (text("Minimize"), text("Maximize"), text("Restore"), text("Close"));
    let labels = nodalia_caption::Labels { minimize: &minimize, maximize: &maximize, restore: &restore, close: &close };
    match nodalia_caption::show(ui, bar, labels)? {
        ViewportCommand::Minimized(_) => Some(WindowAction::Minimize),
        ViewportCommand::Maximized(true) => Some(WindowAction::Maximize),
        ViewportCommand::Maximized(false) => Some(WindowAction::Restore),
        ViewportCommand::Close => Some(WindowAction::Close),
        _ => None,
    }
}

/// The rects of the Nodalia controls drawn last frame, in the order minimize, maximize, close.
#[cfg(test)]
pub(crate) fn control_rects(ctx: &egui::Context, side: Side) -> Option<[Rect; 3]> {
    let drawn = |slot: usize| ctx.read_response(controls_scope().with(("ndl_window_control", slot))).map(|r| r.rect);
    let mut rects = [drawn(0)?, drawn(1)?, drawn(2)?];
    if side == Side::Left {
        rects.reverse();
    }
    Some(rects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Pos2, RawInput, ViewportId, pos2, vec2};
    use nodalia_theme::titlebar::{CONTENT_GAP, EDGE_GAP, MAC_LIGHTS};

    const WIDTH: f32 = 1200.0;
    const HEIGHT: f32 = 40.0;

    /// A window that is only a title bar.
    struct Bar {
        ctx: egui::Context,
        buttons: WindowButtons,
        time: f64,
        free: Rect,
        asked: Vec<WindowAction>,
    }

    impl Bar {
        fn new(buttons: WindowButtons) -> Self {
            let mut bar = Self { ctx: crate::fonts::test_context(), buttons, time: 0.0, free: Rect::NOTHING, asked: vec![] };
            bar.frame(vec![]);
            bar
        }

        fn frame(&mut self, events: Vec<Event>) -> Vec<ViewportCommand> {
            self.time += 0.05;
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, 700.0));
            let raw = RawInput { screen_rect: Some(screen), time: Some(self.time), events, ..Default::default() };
            let (buttons, free, asked) = (self.buttons, &mut self.free, &mut self.asked);
            let mut out = self.ctx.run_ui(raw, |ui| {
                asked.extend(buttons.title_bar(ui, Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, HEIGHT)), |_, rest| *free = rest));
            });
            out.textures_delta.clear();
            out.viewport_output.remove(&ViewportId::ROOT).map(|v| v.commands).unwrap_or_default()
        }

        /// Presses at the first point, moves through the others and lets go at the last.
        fn drag(&mut self, points: &[Pos2]) -> Vec<ViewportCommand> {
            let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            let mut sent = self.frame(vec![Event::PointerMoved(points[0])]);
            sent.extend(self.frame(vec![button(points[0], true)]));
            for p in &points[1..] {
                sent.extend(self.frame(vec![Event::PointerMoved(*p)]));
            }
            sent.extend(self.frame(vec![button(points[points.len() - 1], false)]));
            sent
        }
    }

    #[test]
    fn the_contents_get_the_bar_without_the_buttons() {
        let own = nodalia_theme::window_controls::WIDTH + EDGE_GAP + CONTENT_GAP;
        for (buttons, left, right) in [
            (WindowButtons::Outside, 0.0, WIDTH),
            (WindowButtons::Lights, MAC_LIGHTS, WIDTH),
            (WindowButtons::Nodalia(Side::Right), 0.0, WIDTH - own),
            (WindowButtons::Nodalia(Side::Left), own, WIDTH),
        ] {
            let bar = Bar::new(buttons);
            assert_eq!(bar.free, Rect::from_min_max(pos2(left, 0.0), pos2(right, HEIGHT)), "{buttons:?}");
            let own_frame = matches!(buttons, WindowButtons::Nodalia(_));
            for side in [Side::Left, Side::Right] {
                assert_eq!(control_rects(&bar.ctx, side).is_some(), own_frame, "{buttons:?}");
            }
        }
    }

    #[test]
    fn a_window_has_one_arrangement_of_buttons() {
        assert_eq!(WindowButtons::of(false, false), WindowButtons::Outside);
        assert_eq!(WindowButtons::of(false, true), WindowButtons::Lights);
        assert!(matches!(WindowButtons::of(true, false), WindowButtons::Nodalia(_)));
        assert!(matches!(WindowButtons::of(true, true), WindowButtons::Nodalia(_)), "Torno's own frame has no traffic lights");
    }

    #[test]
    fn empty_bar_moves_the_window_and_a_double_click_maximizes_it() {
        let empty = pos2(600.0, 20.0);
        for buttons in [WindowButtons::Lights, WindowButtons::Nodalia(Side::Right), WindowButtons::Nodalia(Side::Left)] {
            let mut bar = Bar::new(buttons);
            let sent = bar.drag(&[empty, empty + vec2(15.0, 3.0), empty + vec2(40.0, 9.0)]);
            assert_eq!(sent, [ViewportCommand::StartDrag], "{buttons:?}");
            bar.time += 1.0;
            let mut sent = bar.drag(&[empty]);
            sent.extend(bar.drag(&[empty]));
            assert_eq!(sent, [ViewportCommand::Maximized(true)], "{buttons:?}");
        }
        let mut bar = Bar::new(WindowButtons::Outside);
        assert!(bar.drag(&[empty, empty + vec2(40.0, 9.0)]).is_empty(), "the desktop's own title bar moves the window");
    }

    #[test]
    fn the_buttons_ask_and_the_app_decides() {
        for side in [Side::Right, Side::Left] {
            let mut bar = Bar::new(WindowButtons::Nodalia(side));
            let [minimize, maximize, close] = control_rects(&bar.ctx, side).unwrap().map(|r| r.center());
            for p in [minimize, maximize, close] {
                assert!(bar.drag(&[p]).is_empty(), "{side:?}: nothing is sent to the window yet");
            }
            assert_eq!(bar.asked, [WindowAction::Minimize, WindowAction::Maximize, WindowAction::Close], "{side:?}");
            let nearest = if side == Side::Right { WIDTH - close.x } else { close.x };
            assert_eq!(nearest, EDGE_GAP + 14.0, "{side:?}: close is the one at the window's edge");
            assert!(bar.drag(&[minimize, pos2(600.0, 20.0)]).is_empty(), "{side:?}: a drag from a button moves nothing");
        }
    }

    #[test]
    fn every_action_has_a_name() {
        for (name, action) in ACTIONS {
            assert_eq!(WindowAction::parse(name), Ok(action));
        }
        let unknown = WindowAction::parse("shrink").unwrap_err();
        assert!(unknown.contains("`shrink`") && ACTIONS.iter().all(|(name, _)| unknown.contains(name)), "{unknown}");
    }

    #[test]
    fn only_a_window_with_its_own_frame_drops_the_systems() {
        for own_frame in [false, true] {
            let window = viewport("Lathe", "org.example.Lathe", own_frame);
            assert_eq!((window.title.as_deref(), window.app_id.as_deref()), (Some("Lathe"), Some("org.example.Lathe")));
            assert_eq!(window.decorations, Some(!own_frame));
            assert_eq!([window.fullsize_content_view, window.titlebar_shown, window.title_shown], [Some(true), Some(false), Some(false)]);
            assert_eq!([window.inner_size, window.min_inner_size], [Some(vec2(1600.0, 1000.0)), Some(vec2(960.0, 600.0))]);
            assert_eq!(window.drag_and_drop, Some(true));
        }
    }
}
