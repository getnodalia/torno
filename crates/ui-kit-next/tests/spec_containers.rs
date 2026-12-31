// SPDX-License-Identifier: MIT OR Apache-2.0
//! Black-box tests of surfaces, popups, tooltips, dialog docking, menus, the radial menu and the
//! settings of the blur, through the public API and the widget registry.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::Cell;
use std::sync::Once;

use egui::{Color32, Context, Event, Id, Key, Modifiers, PointerButton, Pos2, Rect, Shape, Vec2, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_kit_next as kit;
use torno_ui_kit_next::blur;
use torno_ui_kit_next::container::{
    BackingTooltipExt as _, Container, DockEdges, FeatureWindow, LayoutMode, SHELL_GAP, Surface, is_canvas, set_input_blocked,
};
use torno_ui_kit_next::frame::{self, Side};
use torno_ui_kit_next::menu::{self, Item, Menu, MenuItem, WorkspaceMenu, WorkspaceStyle};
use torno_ui_kit_next::{RADIAL_RADIUS, radial_menu};
use torno_ui_registry as registry;

// ---------------------------------------------------------------------------------------------
// Harness

static CATALOG: torno_ui_text::Catalog = torno_ui_text::Catalog::new(
    "en",
    "English",
    r#"{"spec.open": "Open it", "ui.ribbon_workspace": "Workspace", "ui.workspace_current": "Current", "ui.workspace_planned": "Planned"}"#,
);
static LANGUAGES: [&torno_ui_text::Catalog; 1] = [&CATALOG];

const SCREEN: Vec2 = vec2(900.0, 700.0);

struct App {
    ctx: Context,
    time: Cell<f64>,
}

impl App {
    fn new() -> Self {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            torno_ui_text::install(&LANGUAGES);
        });
        let ctx = Context::default();
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        let app = Self { ctx, time: Cell::new(0.0) };
        app.run(vec![], |_| {});
        kit::type_face::install_weight_families(&app.ctx);
        app.run(vec![], |_| {});
        app
    }

    /// One frame, a tenth of a second after the one before; the registry is cleared first.
    fn run(&self, events: Vec<Event>, draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
        self.after(0.1, events, draw)
    }

    fn after(&self, seconds: f64, events: Vec<Event>, draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
        registry::clear_handles();
        self.time.set(self.time.get() + seconds);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            time: Some(self.time.get()),
            events,
            focused: true,
            ..Default::default()
        };
        let mut out = self.ctx.run_ui(input, draw);
        out.textures_delta.clear();
        out
    }

    fn settle(&self, mut draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
        self.run(vec![], &mut draw);
        self.run(vec![], &mut draw);
        self.run(vec![], &mut draw)
    }

    fn click_at(&self, at: Pos2, button: PointerButton, mut draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
        self.run(vec![Event::PointerMoved(at), pointer(at, button, true)], &mut draw);
        self.run(vec![pointer(at, button, false)], &mut draw)
    }

    fn click(&self, name: &str, mut draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
        self.settle(&mut draw);
        let at = at(name);
        self.click_at(at, PointerButton::Primary, draw)
    }

    fn key(&self, key: Key, draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
        self.run(vec![pressed(key)], draw)
    }
}

fn pointer(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }
}

fn pressed(key: Key) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }
}

fn at(name: &str) -> Pos2 {
    registry::handle_at(name).unwrap_or_else(|| panic!("no handle {name}: {:?}", registry::handles("")))
}

fn rect(name: &str) -> Rect {
    registry::rect_of(name).unwrap_or_else(|| panic!("no rect {name}: {:?}", registry::rects("")))
}

fn has(name: &str) -> bool {
    registry::handle_at(name).is_some()
}

fn flat(out: &egui::FullOutput) -> Vec<Shape> {
    fn flatten(shape: &Shape, into: &mut Vec<Shape>) {
        match shape {
            Shape::Vec(list) => list.iter().for_each(|s| flatten(s, into)),
            Shape::Noop => {}
            other => into.push(other.clone()),
        }
    }
    let mut all = Vec::new();
    out.shapes.iter().for_each(|c| flatten(&c.shape, &mut all));
    all
}

fn text(out: &egui::FullOutput) -> Vec<String> {
    flat(out).into_iter().filter_map(|s| if let Shape::Text(t) = s { Some(t.galley.text().to_owned()) } else { None }).collect()
}

fn hostile_rects() -> [Rect; 4] {
    [
        Rect::from_min_max(pos2(100.0, 100.0), pos2(10.0, 10.0)),
        Rect::from_min_max(pos2(f32::NAN, 0.0), pos2(10.0, f32::NAN)),
        Rect::EVERYTHING,
        Rect::NOTHING,
    ]
}

// ---------------------------------------------------------------------------------------------
// Surfaces and layout

#[test]
fn the_layout_keeps_its_stored_names_and_is_published_for_the_pass() {
    assert_eq!(serde_json::to_string(&LayoutMode::Floating).unwrap(), "\"floating\"");
    assert_eq!(serde_json::to_string(&LayoutMode::Docked).unwrap(), "\"compact\"");
    for stored in ["\"compact\"", "\"docked\""] {
        assert_eq!(serde_json::from_str::<LayoutMode>(stored).unwrap(), LayoutMode::Docked);
    }
    let app = App::new();
    assert_eq!(LayoutMode::current(&app.ctx), LayoutMode::Floating);
    LayoutMode::Docked.publish(&app.ctx);
    assert_eq!(LayoutMode::current(&app.ctx), LayoutMode::Docked);
    assert!(!Container::new(&app.ctx, Surface::Panel).floating());
    assert!(Container::floating_card(Surface::Panel).floating(), "a floating card floats in any layout");
}

#[test]
fn surfaces_float_as_cards_or_attach_to_the_edge() {
    let app = App::new();
    let t = Tokens::get();
    let frame = |layout, surface| Container::for_layout(layout, surface).frame(&app.ctx, t.panel, Side::Right);
    for surface in [Surface::Panel, Surface::Chrome, Surface::Palette, Surface::Feature] {
        let floating = frame(LayoutMode::Floating, surface);
        let docked = frame(LayoutMode::Docked, surface);
        assert_ne!(floating.shadow, egui::Shadow::NONE, "{surface:?}");
        assert_eq!(docked.shadow, egui::Shadow::NONE, "{surface:?}");
        assert!(floating.corner_radius.nw > 0 && floating.corner_radius.se > 0, "{surface:?}");
    }
    assert_eq!(frame(LayoutMode::Floating, Surface::Panel).corner_radius, t.radius_lg.into());
    assert_eq!(frame(LayoutMode::Floating, Surface::Window).corner_radius, t.radius_xl.into());
    assert_eq!(frame(LayoutMode::Floating, Surface::Toast).corner_radius, t.radius_md.into());
    for surface in [Surface::Feature, Surface::Window] {
        assert_eq!(frame(LayoutMode::Floating, surface).stroke.color, t.dialog_border, "forms are outlined");
    }
    for surface in [Surface::Canvas, Surface::Viewport, Surface::InputShield] {
        assert_eq!(frame(LayoutMode::Floating, surface).corner_radius, egui::CornerRadius::ZERO);
    }
    // A docked form hangs from its side.
    let right = frame(LayoutMode::Docked, Surface::Feature).corner_radius;
    assert_eq!((right.ne, right.se), (0, 0));
    assert!(right.nw > 0 && right.sw > 0);
    assert_eq!(Container::for_layout(LayoutMode::Floating, Surface::Panel).gap(), SHELL_GAP);
    assert_eq!(SHELL_GAP, 7.0);
    assert_eq!(Container::for_layout(LayoutMode::Docked, Surface::Panel).gap(), 0.0);

    let menu = Container::menu_frame();
    assert_eq!(menu.fill, t.dialog_body);
    assert_eq!(menu.stroke.color, t.dialog_border);
    assert_eq!(menu.corner_radius, t.radius_xl.into());
    assert_eq!(menu.inner_margin, egui::Margin::from(t.space_6));
}

#[test]
fn joined_surfaces_share_one_outline_and_round_only_free_corners() {
    let app = App::new();
    let t = Tokens::get();
    let joined = |edges| Container::for_layout(LayoutMode::Docked, Surface::Panel).joined(edges).frame(&app.ctx, t.panel, Side::Left);
    let left = joined(DockEdges { left: true, ..DockEdges::default() });
    assert_eq!(left.outer_margin.left, -(left.stroke.width.ceil() as i8));
    assert_eq!((left.corner_radius.nw, left.corner_radius.sw), (0, 0));
    assert_eq!((left.corner_radius.ne, left.corner_radius.se), (t.radius_lg, t.radius_lg));
    let top = joined(DockEdges { top: true, ..DockEdges::default() });
    assert_eq!(top.outer_margin.top, -(top.stroke.width.ceil() as i8));
    assert_eq!(joined(DockEdges::ALL).corner_radius, egui::CornerRadius::ZERO);
}

#[test]
fn strips_stay_inside_and_survive_hostile_numbers() {
    let area = Rect::from_min_size(pos2(10.0, 10.0), vec2(300.0, 200.0));
    let floating = Container::floating_card(Surface::Panel);
    let strip = floating.bottom_strip_rect(area, 40.0);
    assert_eq!(strip, Rect::from_min_max(pos2(17.0, 163.0), pos2(303.0, 203.0)));
    for height in [f32::NAN, f32::INFINITY, -5.0, 1e30] {
        let strip = floating.bottom_strip_rect(area, height);
        assert!(strip.height() >= 0.0 && strip.width() >= 0.0, "{height}: {strip:?}");
    }
    for rect in hostile_rects() {
        floating.bottom_strip_rect(rect, 40.0);
        Container::below_navigation_row(rect);
    }
    let below = Container::below_navigation_row(area);
    assert!(below.top() > area.top() && below.bottom() == area.bottom());
    let thin = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 4.0));
    assert!(Container::below_navigation_row(thin).height() >= 0.0);
}

#[test]
fn blocked_input_reaches_no_area_but_the_shield_and_canvas_layers_are_known() {
    let app = App::new();
    let clicks = Cell::new((0, 0));
    let draw = |ui: &mut egui::Ui| {
        let ctx = ui.ctx().clone();
        for (surface, x) in [(Surface::Toast, 40.0), (Surface::InputShield, 300.0)] {
            Container::new(&ctx, surface).area(Id::unique(("spec", x as u32))).fixed_pos(pos2(x, 40.0)).show(&ctx, |ui| {
                let response = ui.button("Press");
                registry::publish_target(&format!("spec:{}", x as u32), response.rect);
                if response.clicked() {
                    let (a, b) = clicks.get();
                    clicks.set(if x < 100.0 { (a + 1, b) } else { (a, b + 1) });
                }
            });
        }
    };
    set_input_blocked(true);
    app.click("spec:40", draw);
    app.click("spec:300", draw);
    set_input_blocked(false);
    assert_eq!(clicks.get(), (0, 1));
    app.click("spec:40", draw);
    assert_eq!(clicks.get(), (1, 1));

    let id = Id::unique("spec-canvas");
    app.run(vec![], |ui| {
        let ctx = ui.ctx().clone();
        Container::new(&ctx, Surface::Canvas).area(id).show(&ctx, |ui| ui.label("view"));
    });
    assert!(is_canvas(egui::LayerId::new(egui::Order::Middle, id)));
    assert!(is_canvas(egui::LayerId::new(egui::Order::Background, id)), "an owner may move the area under its windows");
    assert!(!is_canvas(egui::LayerId::new(egui::Order::Middle, Id::unique("other"))));
}

#[test]
fn hosts_and_painters_take_hostile_rects() {
    let app = App::new();
    let t = Tokens::get();
    app.settle(|ui| {
        let frame = Container::menu_frame();
        for rect in hostile_rects() {
            Container::paint_frame(ui.painter(), frame, rect);
            Container::for_layout(LayoutMode::Docked, Surface::Panel).paint_background(ui.painter(), frame, rect);
            Container::paint_inset(ui.painter(), rect, frame);
            Container::paint_inset_clipped(ui.painter(), rect, frame, rect);
            Container::floating_card(Surface::Panel).show_frame(ui, frame, rect, |ui| ui.label("x"));
        }
        let ctx = ui.ctx().clone();
        let nan = pos2(f32::NAN, f32::INFINITY);
        Container::navigation_card(&ctx, Id::unique("nav"), nan, egui::Align2::CENTER_TOP, |ui| ui.label("x"));
        for (k, rect) in hostile_rects().into_iter().enumerate() {
            Container::selection_card(&ctx, Id::unique(("card", k)), nan, rect, |ui| ui.label("x"));
        }
        Container::show_backing(ui, Container::popup_frame(ui.style()).fill(t.panel), |ui| ui.label("backed"));
    });
}

#[test]
fn panels_along_the_edges_and_the_centre_lay_out() {
    let app = App::new();
    let t = Tokens::get();
    let mut seen = Vec::new();
    app.settle(|ui| {
        seen.clear();
        for edge in [kit::container::Edge::Left, kit::container::Edge::Right, kit::container::Edge::Top, kit::container::Edge::Bottom] {
            let host = Container::new(ui.ctx(), Surface::Panel);
            let panel = host.edge(("edge", format!("{edge:?}")), edge);
            let shown = host.show_edge(ui, panel, host.edge_frame(t.panel), |ui| {
                ui.label("side");
            });
            seen.push(shown.response.rect);
        }
        let host = Container::new(ui.ctx(), Surface::Viewport);
        let central = Container::show_central(ui, host.central(), egui::Frame::NONE, |ui| ui.available_rect_before_wrap());
        seen.push(central.inner);
    });
    let [left, right, top, bottom, centre] = seen[..] else { panic!("{seen:?}") };
    assert!(left.right() <= centre.left() && right.left() >= centre.right());
    assert!(top.bottom() <= centre.top() && bottom.top() >= centre.bottom());
}

// ---------------------------------------------------------------------------------------------
// The window ledger

#[test]
fn the_ledger_gives_up_on_any_region_it_cannot_trust() {
    let app = App::new();
    let good = Rect::from_min_size(pos2(1.0, 2.0), vec2(30.0, 40.0));
    let regions = |records: &[Option<Rect>]| {
        let mut out = None;
        app.run(vec![], |ui| {
            Container::begin_host_windows(ui.ctx());
            for (k, record) in records.iter().enumerate() {
                Container::record_host_window(ui.ctx(), Id::unique(k), *record);
            }
            out = Container::host_window_regions(ui.ctx());
        });
        out
    };
    assert_eq!(regions(&[]), Some(vec![]));
    assert_eq!(regions(&[Some(good), Some(good)]), Some(vec![good, good]));
    assert_eq!(regions(&[Some(good), None]), None);
    for rect in [Rect::NOTHING, Rect::EVERYTHING, Rect::from_min_size(pos2(f32::NAN, 0.0), vec2(1.0, 1.0)), Rect::ZERO] {
        assert_eq!(regions(&[Some(rect)]), None, "{rect:?}");
    }
    assert_eq!(regions(&vec![Some(good); 256]).map(|r| r.len()), Some(256));
    assert_eq!(regions(&vec![Some(good); 100_000]), None);
}

#[test]
fn raised_layers_are_listed_for_the_pass_that_raised_them() {
    let app = App::new();
    let layer = egui::LayerId::new(egui::Order::Middle, Id::unique("raised"));
    app.run(vec![], |ui| {
        assert_eq!(Container::current_layer_raises(ui.ctx()), Some(vec![]));
        Container::bring_to_front(ui.ctx(), layer);
        Container::bring_to_front(ui.ctx(), layer);
        assert_eq!(Container::current_layer_raises(ui.ctx()), Some(vec![layer]));
    });
    app.run(vec![], |ui| assert_eq!(Container::current_layer_raises(ui.ctx()), Some(vec![])));
    app.run(vec![], |ui| {
        for k in 0..2000 {
            Container::bring_to_front(ui.ctx(), egui::LayerId::new(egui::Order::Middle, Id::unique(k)));
        }
        assert_eq!(Container::current_layer_raises(ui.ctx()), None);
    });
}

#[test]
fn the_host_takes_escape_unless_a_modal_wants_it() {
    let app = App::new();
    app.key(Key::Escape, |ui| {
        assert!(!Container::modal_input_blocked(ui.ctx()));
        assert!(Container::reserve_host_escape(ui.ctx()));
        assert!(!ui.input(|i| i.key_pressed(Key::Escape)));
        assert!(!Container::reserve_host_escape(ui.ctx()), "taken once");
    });
    // A modal opened later in the same pass gets it back.
    app.key(Key::Escape, |ui| {
        assert!(Container::reserve_host_escape(ui.ctx()));
        let ctx = ui.ctx().clone();
        let shown = Container::new(&ctx, Surface::Window).modal(Id::unique("late")).show(&ctx, |ui| ui.input(|i| i.key_pressed(Key::Escape)));
        assert!(shown.inner, "the modal saw Escape");
    });
}

#[test]
fn a_modal_blocks_what_is_behind_it() {
    let app = App::new();
    let behind = Cell::new(0);
    let inside = Cell::new(0);
    let draw = |ui: &mut egui::Ui| {
        let response = ui.button("Behind");
        registry::publish_target("spec:behind", response.rect);
        behind.set(behind.get() + u32::from(response.clicked()));
        let ctx = ui.ctx().clone();
        let t = Tokens::get();
        Container::new(&ctx, Surface::Window).modal(Id::unique("ask")).backdrop_color(t.overlay).frame(Container::menu_frame()).show(&ctx, |ui| {
            let response = ui.button("Inside");
            registry::publish_target("spec:inside", response.rect);
            inside.set(inside.get() + u32::from(response.clicked()));
        });
        assert!(Container::modal_input_blocked(ui.ctx()));
        assert!(!Container::reserve_host_escape(ui.ctx()));
    };
    app.click("spec:behind", draw);
    app.click("spec:inside", draw);
    assert_eq!((behind.get(), inside.get()), (0, 1));
}

#[test]
fn a_feature_window_records_its_region_while_it_is_seen() {
    let app = App::new();
    let id = Id::unique("spec-feature");
    let open = Cell::new(true);
    let frame = |ui: &mut egui::Ui| {
        let ctx = ui.ctx().clone();
        Container::begin_host_windows(&ctx);
        let host = Container::new(&ctx, Surface::Feature);
        let mut shown = open.get();
        let window = host.window("Feature").fixed_pos(pos2(100.0, 100.0));
        FeatureWindow::new(window, id, Container::menu_frame()).fixed_size(vec2(200.0, 100.0)).open(&mut shown).show(&ctx, |ui| {
            ui.label("inside");
        });
    };
    let mut regions = None;
    let mut read = |app: &App| {
        app.run(vec![], |ui| {
            frame(ui);
            regions = Container::host_window_regions(ui.ctx());
        });
        regions.clone().unwrap()
    };
    assert_eq!(read(&app), [], "still sizing");
    read(&app);
    let seen = read(&app);
    assert_eq!(seen.len(), 1);
    assert!(seen[0].contains(pos2(150.0, 150.0)), "{seen:?}");
    open.set(false);
    assert_eq!(read(&app), [], "closed");
    // Hostile sizes neither panic nor record nonsense.
    for size in [vec2(f32::NAN, f32::INFINITY), vec2(-10.0, -10.0), vec2(1e30, 1e30)] {
        app.settle(|ui| {
            let ctx = ui.ctx().clone();
            let window = egui::Window::new("Odd");
            FeatureWindow::new(window, Id::unique("odd"), Container::menu_frame()).fixed_size(size).show(&ctx, |ui| {
                ui.label("x");
            });
        });
    }
}

// ---------------------------------------------------------------------------------------------
// Popups and tooltips

#[test]
fn menus_open_on_a_click_and_context_menus_on_a_right_click() {
    let app = App::new();
    let draw = |ui: &mut egui::Ui| {
        let click = ui.button("Menu");
        registry::publish_target("spec:menu", click.rect);
        Container::new(ui.ctx(), Surface::Popup).menu(&click).width(200.0).frame(Container::menu_frame()).show(|ui| {
            registry::publish_target("spec:in-menu", ui.label("in the menu").rect);
        });
        let context = ui.button("Context");
        registry::publish_target("spec:context", context.rect);
        Container::new(ui.ctx(), Surface::Popup).context_menu(&context).gap(f32::NAN).show(|ui| {
            registry::publish_target("spec:in-context", ui.label("in the context menu").rect);
        });
    };
    app.click("spec:menu", draw);
    app.settle(draw);
    assert!(registry::rect_of("spec:in-menu").is_some());
    app.key(Key::Escape, draw);
    app.settle(draw);
    assert!(registry::rect_of("spec:in-menu").is_none());
    app.click_at(at("spec:context"), PointerButton::Secondary, draw);
    app.settle(draw);
    assert!(registry::rect_of("spec:in-context").is_some());
}

/// The accessibility node of the widget published as `name`.
fn node(out: &egui::FullOutput, id: Id) -> egui::accesskit::Node {
    let update = out.platform_output.accesskit_update.as_ref().expect("accessibility is on");
    update.nodes.iter().find(|(node, _)| *node == id.accesskit_id()).map(|(_, node)| node.clone()).expect("the widget has a node")
}

#[test]
fn a_tip_describes_its_widget_and_names_a_nameless_one() {
    let app = App::new();
    app.ctx.enable_accesskit();
    let ids = Cell::new([Id::NULL; 4]);
    let out = app.settle(|ui| {
        let bare = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::click()).1.backing_on_hover_text("Orbit");
        let label = ui.label("Mass").backing_on_hover_text("In kilograms");
        let mut off = ui.add_enabled(false, egui::Button::new("Cut"));
        off = off.backing_on_disabled_hover_text("Nothing selected").backing_on_hover_text("never said");
        let status = ui.button("State").backing_on_hover_status(&kit::StatusTip {
            head: "Solved".to_owned(),
            error: Some("one face lost".to_owned()),
            warning: None,
            tail: String::new(),
        });
        ids.set([bare.id, label.id, off.id, status.id]);
    });
    let [bare, label, off, status] = ids.get();
    let bare = node(&out, bare);
    assert_eq!((bare.label(), bare.description()), (Some("Orbit"), Some("Orbit")));
    let label = node(&out, label);
    assert_eq!(label.description(), Some("In kilograms"));
    assert_ne!(label.label(), Some("In kilograms"));
    let off = node(&out, off);
    assert_eq!(off.description(), Some("Nothing selected"));
    assert_eq!(off.label(), Some("Cut"));
    assert!(node(&out, status).description().is_some_and(|d| d.contains("Solved") && d.contains("one face lost")));
}

#[test]
fn a_tip_opens_beside_and_publishes_itself() {
    let app = App::new();
    let widget = Cell::new(Rect::NOTHING);
    let draw = |ui: &mut egui::Ui| {
        ui.add_space(100.0);
        let response = ui.button("Help");
        widget.set(response.rect);
        Container::tooltip(&response, "Explains the thing");
    };
    app.settle(draw);
    app.run(vec![Event::PointerMoved(widget.get().center())], draw);
    for _ in 0..10 {
        app.after(0.5, vec![], draw);
    }
    let out = app.run(vec![], draw);
    assert!(text(&out).contains(&"Explains the thing".to_owned()), "{:?}", text(&out));
    let tip = rect("kit:tooltip");
    assert!(tip.left() >= widget.get().right(), "{tip:?} beside {:?}", widget.get());
}

// ---------------------------------------------------------------------------------------------
// Dialog docking

#[test]
fn docked_dialogs_stay_reachable_whatever_the_numbers() {
    assert_eq!((frame::DIALOG_MIN_W, frame::DIALOG_MAX_W), (260.0, 380.0));
    assert_eq!(Side::Right.dialog_offset_key(), "torno_command_dialog_right");
    assert_eq!(Side::Left.dialog_offset_key(), "torno_command_dialog_left");
    let view = Rect::from_min_size(pos2(100.0, 50.0), vec2(800.0, 500.0));
    assert_eq!((Side::Right.anchor_x(view), Side::Left.anchor_x(view)), (900.0, 100.0));
    let right = pos2(900.0, 60.0);
    assert_eq!(frame::offset_anchor(right, vec2(-10.0, 5.0), view, Side::Right), pos2(890.0, 65.0));
    assert_eq!(frame::offset_anchor(right, vec2(-9999.0, -9999.0), view, Side::Right), pos2(360.0, 50.0));
    assert_eq!(frame::offset_anchor(right, vec2(9999.0, 9999.0), view, Side::Right), pos2(900.0, 510.0));
    assert_eq!(frame::offset_anchor(pos2(100.0, 60.0), vec2(9999.0, 0.0), view, Side::Left), pos2(640.0, 60.0));
    // A window too small for the range keeps the dialog docked.
    let tiny = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 20.0));
    assert_eq!(frame::offset_anchor(pos2(100.0, 0.0), vec2(-50.0, 10.0), tiny, Side::Right), pos2(100.0, 0.0));
    for rect in hostile_rects() {
        for side in [Side::Left, Side::Right] {
            frame::offset_anchor(pos2(1.0, 1.0), vec2(f32::NAN, f32::INFINITY), rect, side);
        }
    }
}

#[test]
fn a_dialog_is_dragged_by_its_band_and_forgets_what_the_limits_refused() {
    let app = App::new();
    let view = Rect::from_min_size(Pos2::ZERO, SCREEN);
    let docked = pos2(view.right(), 100.0);
    let key = Side::Right.dialog_offset_key();
    assert_eq!(frame::dock_offset(&app.ctx, key), Vec2::ZERO);
    let dragging = Cell::new(false);
    let draw = |ui: &mut egui::Ui| {
        let moved = frame::dock_offset(ui.ctx(), key);
        let anchor = frame::offset_anchor(docked, moved, view, Side::Right);
        let band = Rect::from_min_size(anchor - vec2(300.0, 0.0), vec2(300.0, 30.0));
        frame::drag_dock(ui, band, key, moved, anchor - docked);
        dragging.set(frame::dock_dragging(ui.ctx()));
    };
    app.settle(draw);
    let start = at("dialog:title");
    let drag = |to: Pos2| {
        app.run(vec![Event::PointerMoved(start), pointer(start, PointerButton::Primary, true)], draw);
        app.run(vec![Event::PointerMoved(start + vec2(-20.0, 0.0))], draw);
        app.run(vec![Event::PointerMoved(to)], draw);
        app.run(vec![], draw);
        assert!(dragging.get());
    };
    drag(start + vec2(-100.0, 40.0));
    app.run(vec![pointer(start + vec2(-100.0, 40.0), PointerButton::Primary, false)], draw);
    app.settle(draw);
    assert!(!dragging.get());
    assert_eq!(frame::dock_offset(&app.ctx, key), vec2(-100.0, 40.0));

    // Far to the right the dialog stops at the edge; on release the excess is gone.
    let start = at("dialog:title");
    let far = start + vec2(4000.0, 0.0);
    app.run(vec![Event::PointerMoved(start), pointer(start, PointerButton::Primary, true)], draw);
    app.run(vec![Event::PointerMoved(far)], draw);
    app.run(vec![], draw);
    app.run(vec![pointer(far, PointerButton::Primary, false)], draw);
    app.settle(draw);
    assert_eq!(frame::dock_offset(&app.ctx, key), vec2(0.0, 40.0));

    app.settle(|ui| {
        for rect in hostile_rects() {
            frame::drag_dock_named(ui, "spec:dock", rect, "spec", vec2(f32::NAN, 0.0), vec2(f32::INFINITY, 0.0));
        }
    });
}

// ---------------------------------------------------------------------------------------------
// Menu data and rows

#[test]
fn items_keep_their_data_and_serialise_it_for_agents() {
    let item = Item::action("cut", "Cut", "cut");
    assert!(item.enabled && !item.is_sep() && !item.is_heading());
    assert!(Item::sep().is_sep());
    assert_eq!((Item::sep().id.as_str(), Item::sep().label.as_str()), ("-", ""), "the identity and label menus are read by");
    assert!(Item::heading("View").is_heading());
    assert_eq!(Item::heading("View").label, "View");
    assert!(Item::heading("View").id.starts_with('#'));
    assert_eq!(item.icon, "cut");
    assert_eq!(
        serde_json::to_value(&item).unwrap(),
        serde_json::json!({"id": "cut", "label": "Cut", "shortcut": "", "enabled": true, "icon": "cut"})
    );
    let mut full = item.clone().with(serde_json::json!({"n": 2})).key("Ctrl+X").off_because(Some("Nothing selected".into()));
    full.children.push(Item::sep());
    full.swatch = Some([1, 2, 3]);
    let value = serde_json::to_value(&full).unwrap();
    assert_eq!(value["params"]["n"], 2);
    assert_eq!(value["swatch"], serde_json::json!([1, 2, 3]));
    assert_eq!(value["tip"], "Nothing selected");
    assert_eq!(value["children"].as_array().map(Vec::len), Some(1));
    assert!(!full.clone().on(true).enabled, "off for a reason stays off");
    assert!(item.clone().off_because(None).enabled);
    assert!(!item.clone().on(false).enabled);
    assert!(item.clone().on(false).on(true).enabled);

    let painted = menu::ItemIcon::paint(|_, _, _| {});
    assert_eq!(&*painted, "");
    assert_eq!(serde_json::to_value(&painted).unwrap(), "");
    assert_eq!(&*menu::ItemIcon::texture(egui::TextureId::Managed(0)), "");
    assert_eq!(menu::ItemIcon::from(String::from("delete")), "delete");
}

#[test]
fn a_row_answers_clicks_only_while_enabled() {
    let app = App::new();
    let t = Tokens::get();
    let height = Cell::new(0.0);
    let hits = Cell::new((0, 0));
    let draw = |ui: &mut egui::Ui| {
        Menu::show(ui, menu::LIST_W, |ui| {
            let on = menu::button(ui, "On", "cut");
            let off = menu::button_enabled(ui, "Off", "cut", false);
            height.set(on.rect.height());
            let (a, b) = hits.get();
            hits.set((a + u32::from(on.clicked()), b + u32::from(off.clicked())));
        });
    };
    app.click("menu:On", draw);
    app.click("menu:Off", draw);
    assert_eq!(hits.get(), (1, 0));
    assert_eq!(height.get(), t.control_height + 2.0);
    assert_eq!(menu::LIST_W, 250.0);
}

#[test]
fn a_row_shows_a_tick_or_its_shortcut_and_says_it_to_assistive_technology() {
    let mut item = Item::action("grid", "Grid", "grid").key("current");
    let row = MenuItem::from_item(&item, false);
    assert_eq!((row.checked, row.shortcut), (Some(true), ""));
    assert!(!row.danger && !row.submenu);
    item.shortcut = "G".into();
    item.children.push(Item::sep());
    let row = MenuItem::from_item(&item, true);
    assert_eq!((row.checked, row.shortcut, row.highlighted, row.submenu), (None, "G", true, true));
    let delete = Item::action("delete", "Delete", "delete");
    assert!(MenuItem::from_item(&delete, false).danger);
    assert_eq!(MenuItem::trailing_check_width("grid".into(), true), 24.0);
    assert_eq!(MenuItem::trailing_check_width("".into(), true), 0.0);
    assert_eq!(MenuItem::trailing_check_width("grid".into(), false), 0.0);

    let app = App::new();
    app.ctx.enable_accesskit();
    let id = Cell::new(Id::NULL);
    let out = app.settle(|ui| {
        let mut row = MenuItem::new("grid", "Grid", "grid");
        row.checked = Some(true);
        row.swatch = Some(Color32::RED);
        id.set(row.show(ui).id);
    });
    let node = node(&out, id.get());
    assert_eq!(node.role(), egui::accesskit::Role::Button);
    assert_eq!(node.label(), Some("Grid"));
}

#[test]
fn a_long_shortcut_is_cut_and_no_room_at_all_is_no_error() {
    let app = App::new();
    let long = "Control+Alternate+Shift+Function+Home";
    let out = app.settle(|ui| {
        Menu::show(ui, 140.0, |ui| {
            let mut row = MenuItem::new("go", "Go to the start of the history", "home");
            row.shortcut = long;
            row.show(ui);
        });
    });
    assert!(rect("menu:go").width() <= 140.0 + 1.0);
    assert!(text(&out).iter().any(|t| t == "Go to the start of the history" || t == long), "{:?}", text(&out));
    for width in [0.0, 1.0, 30.0, f32::NAN, -5.0, 1e30] {
        app.settle(|ui| {
            Menu::show(ui, width, |ui| {
                let mut row = MenuItem::new("go", long, "home");
                row.shortcut = long;
                row.checked = Some(false);
                row.submenu = true;
                row.show(ui);
                let response = ui.response();
                row.paint(ui, Rect::NOTHING, &response, f32::NAN);
                row.paint(ui, Rect::from_min_size(Pos2::ZERO, vec2(5.0, 5.0)), &response, 1e30);
            });
        });
    }
}

#[test]
fn a_list_draws_headings_and_lines_and_returns_the_picked_item() {
    let app = App::new();
    let items = [Item::heading("Spec"), Item::action("a", "Alpha", "cut"), Item::sep(), Item::action("b", "Beta", "").off_because(Some("no".into()))];
    let picked = std::cell::RefCell::new(Vec::new());
    let heights = std::cell::RefCell::new(Vec::new());
    let draw = |ui: &mut egui::Ui| {
        menu::menu_frame(ui, |ui| {
            heights.borrow_mut().clear();
            for item in &items {
                let top = ui.cursor().top();
                if let Some(item) = menu::list_row(ui, item) {
                    picked.borrow_mut().push(item.id);
                }
                heights.borrow_mut().push(ui.cursor().top() - top);
            }
        });
    };
    app.click("menu:a", draw);
    app.click("menu:b", draw);
    assert_eq!(*picked.borrow(), ["a"]);
    let t = Tokens::get();
    assert_eq!(heights.borrow()[0], t.space_24);
    assert_eq!(heights.borrow()[2], t.space_10 + 1.0);
}

#[test]
fn arrows_walk_the_enabled_rows_and_enter_picks() {
    let app = App::new();
    let enabled = [false, true, false, true];
    let selected = std::cell::RefCell::new(None);
    let step = |key: Key, rows: &[bool]| {
        let mut picked = false;
        app.key(key, |ui| picked = Menu::navigate(ui.ctx(), rows, &mut selected.borrow_mut()));
        (*selected.borrow(), picked)
    };
    assert_eq!(step(Key::ArrowDown, &enabled), (Some(1), false));
    assert_eq!(step(Key::ArrowDown, &enabled), (Some(3), false));
    assert_eq!(step(Key::ArrowDown, &enabled), (Some(1), false), "wraps");
    assert_eq!(step(Key::ArrowUp, &enabled), (Some(3), false));
    assert_eq!(step(Key::Enter, &enabled), (Some(3), true));
    assert_eq!(step(Key::ArrowUp, &[false, false]), (None, false));
    assert_eq!(step(Key::ArrowUp, &enabled), (Some(3), false), "up from nothing takes the last");
    *selected.borrow_mut() = Some(usize::MAX);
    assert_eq!(step(Key::Enter, &enabled), (Some(usize::MAX), false));
    assert_eq!(step(Key::ArrowDown, &enabled), (Some(1), false));
    assert_eq!(step(Key::Enter, &[]), (None, false));
}

#[test]
fn a_menu_button_opens_its_menu_and_a_submenu_beside_it() {
    let app = App::new();
    let picked = Cell::new(0);
    let draw = |ui: &mut egui::Ui| {
        let out = Menu::text(ui, "spec.open", |ui| {
            if menu::button(ui, "First", "").clicked() {
                picked.set(picked.get() + 1);
            }
            Menu::button(ui, "More", |ui| {
                menu::button(ui, "Deep", "");
            });
            Menu::item_button(ui, &MenuItem::new("further", "Further", ""), |ui| {
                menu::button(ui, "Deeper", "");
            });
        });
        registry::publish_target("spec:button", out.response.rect);
    };
    app.click("spec:button", draw);
    app.settle(draw);
    assert!(has("menu:First") && has("menu:More") && has("menu:further"), "{:?}", registry::handles(""));
    let parent = rect("menu:First");
    app.run(vec![Event::PointerMoved(at("menu:More"))], draw);
    app.settle(draw);
    assert!(rect("menu:Deep").left() > parent.right() - 8.0, "beside the menu");
    app.click("menu:First", draw);
    assert_eq!(picked.get(), 1);
}

/// A menu of submenu buttons stays as narrow as its words, so that on a narrow window the
/// submenu has room beside it instead of covering the button that opened it.
#[test]
fn a_menu_of_submenu_buttons_is_as_narrow_as_its_words() {
    let app = App::new();
    let draw = |ui: &mut egui::Ui| {
        let out = Menu::text(ui, "spec.open", |ui| {
            Menu::button(ui, "More", |ui| {
                menu::button(ui, "Deep", "");
            });
        });
        registry::publish_target("spec:button", out.response.rect);
    };
    app.click("spec:button", draw);
    app.settle(draw);
    let row = rect("menu:More");
    assert!(row.width() < 80.0 && row.height() < 26.0, "{row:?}");
}

/// Where a submenu has no room beside its menu and covers it, the menu's rows can still be
/// pressed.
#[test]
fn a_covering_submenu_leaves_the_menu_rows_pressable() {
    let app = App::new();
    let picked = Cell::new(0);
    let wide = "Very wide row ".repeat(200);
    let draw = |ui: &mut egui::Ui| {
        let out = Menu::text(ui, "spec.open", |ui| {
            Menu::button(ui, "More", |ui| {
                menu::button(ui, &wide, "");
                menu::button(ui, &wide, "");
                menu::button(ui, &wide, "");
            });
            // Under the submenu's button, where the submenu's own rows are.
            if menu::button(ui, "Last", "").clicked() {
                picked.set(picked.get() + 1);
            }
        });
        registry::publish_target("spec:button", out.response.rect);
    };
    app.click("spec:button", draw);
    app.settle(draw);
    app.run(vec![Event::PointerMoved(at("menu:More"))], draw);
    app.settle(draw);
    app.click("menu:Last", draw);
    assert_eq!(picked.get(), 1, "hovered: the menu is in front");
    // Pressing the submenu's button brings the submenu forward, over the row it covers.
    app.click("spec:button", draw);
    app.settle(draw);
    app.click("menu:More", draw);
    app.settle(draw);
    app.click("menu:Last", draw);
    assert_eq!(picked.get(), 1, "pressed: the submenu is in front");
}

#[test]
fn a_context_menu_shows_its_rows() {
    let app = App::new();
    let draw = |ui: &mut egui::Ui| {
        let response = ui.button("Target");
        registry::publish_target("spec:target", response.rect);
        Menu::context(&response, |ui| {
            menu::button(ui, "Rename", "");
        });
    };
    app.settle(draw);
    app.click_at(at("spec:target"), PointerButton::Secondary, draw);
    app.settle(draw);
    assert!(has("menu:Rename"));
}

#[test]
fn flyouts_go_where_there_is_room_and_level_their_first_row() {
    let screen = Rect::from_min_size(Pos2::ZERO, SCREEN);
    let margin = Menu::frame().total_margin();
    let size = vec2(260.0, 200.0);
    let row = Rect::from_min_size(pos2(200.0, 100.0), vec2(250.0, 28.0));
    let right = Menu::flyout_at(screen, row, size, false);
    assert_eq!(right, pos2(row.right() + margin.right, row.top() - margin.top));
    let roomy = row.translate(vec2(300.0, 0.0));
    let left = Menu::flyout_at(screen, roomy, size, true);
    assert_eq!(left, pos2(roomy.left() - margin.left - 260.0, roomy.top() - margin.top), "there is room on the left");
    let low = Rect::from_min_size(pos2(600.0, 690.0), vec2(250.0, 28.0));
    let flipped = Menu::flyout_at(screen, low, size, false);
    assert!(flipped.x + size.x <= low.left() && flipped.y + size.y <= screen.bottom(), "{flipped:?}");
    let near = Rect::from_min_size(pos2(5.0, 0.0), vec2(250.0, 28.0));
    let turned = Menu::flyout_at(screen, near, size, true);
    assert!(turned.x >= near.right() && turned.y >= 0.0, "{turned:?}");
    for screen in hostile_rects() {
        for size in [vec2(f32::NAN, f32::INFINITY), vec2(1e30, 1e30), vec2(-1.0, -1.0)] {
            let at = Menu::flyout_at(screen, row, size, false);
            assert!(!at.x.is_nan() && !at.y.is_nan(), "{screen:?} {size:?} {at:?}");
        }
    }
}

#[test]
fn a_flyout_opens_only_for_a_moving_pointer_and_closes_after_a_while() {
    let app = App::new();
    let area = Cell::new(Rect::NOTHING);
    let hover = Cell::new(false);
    let draw = |ui: &mut egui::Ui| {
        let response = menu::button(ui, "Row", "");
        area.set(response.rect);
        hover.set(Menu::flyout_hover(&response));
    };
    app.settle(draw);
    app.run(vec![Event::PointerMoved(area.get().center())], draw);
    app.run(vec![Event::PointerMoved(area.get().center() + vec2(2.0, 0.0))], draw);
    assert!(hover.get());
    app.run(vec![], draw);
    assert!(!hover.get(), "a still pointer opens nothing");

    let mut since = None;
    let mut ask = |seconds| {
        let mut close = false;
        app.after(seconds, vec![], |ui| close = Menu::flyout_leaving(ui.ctx(), &mut since));
        close
    };
    assert!(!ask(0.1));
    assert!(!ask(0.2));
    assert!(ask(0.11));
    assert_eq!(menu::SUBMENU_CLOSE_DELAY, 0.3);

    app.settle(|ui| {
        let row = Rect::from_min_size(pos2(10.0, 10.0), vec2(250.0, 28.0));
        let ctx = ui.ctx().clone();
        let shown = Menu::submenu(&ctx, Id::unique("fly"), row, 60.0, false, |ui| menu::button(ui, "Flown", "").rect);
        assert!(shown.response.rect.left() >= row.right());
        assert!((shown.inner.top() - row.top()).abs() < 1.5, "{:?} level with {row:?}", shown.inner);
        Menu::submenu(&ctx, Id::unique("odd"), Rect::NOTHING, f32::NAN, true, |_| {});
    });
}

#[test]
fn a_list_taller_than_its_room_scrolls_with_a_bar_at_each_end() {
    let app = App::new();
    let used = Cell::new(0.0);
    let count = Cell::new(3);
    let room = Cell::new(200.0);
    let draw = |ui: &mut egui::Ui| {
        Menu::show(ui, 200.0, |ui| {
            let top = ui.cursor().top();
            menu::scroll_rows(ui, Id::unique("list"), room.get(), count.get() as f32 * 30.0, |ui| {
                for k in 0..count.get() {
                    MenuItem::new(&format!("r{k}"), "Row", "").show(ui);
                }
            });
            used.set(ui.cursor().top() - top);
        });
    };
    app.settle(draw);
    assert!(!has("menu:scroll_up") && !has("menu:scroll_down"));
    count.set(40);
    app.settle(draw);
    assert!(has("menu:scroll_up") && has("menu:scroll_down"));
    assert!(used.get() <= 200.0 + 0.5, "{}", used.get());
    let first = rect("menu:r0").top();
    app.click("menu:scroll_down", draw);
    app.settle(draw);
    let down = app.run(vec![], draw);
    drop(down);
    assert!(registry::rect_of("menu:r0").is_none_or(|r| r.top() < first), "scrolled");
    app.click("menu:scroll_up", draw);
    app.click("menu:scroll_up", draw);
    app.settle(draw);
    assert_eq!(rect("menu:r0").top(), first);
    // Resting on a bar scrolls steadily.
    let bar = at("menu:scroll_down");
    app.run(vec![Event::PointerMoved(bar)], draw);
    app.run(vec![], draw);
    app.run(vec![], draw);
    assert!(registry::rect_of("menu:r0").is_none_or(|r| r.top() < first));
    for hostile in [0.0, -1.0, f32::NAN, 1.0, f32::INFINITY] {
        room.set(hostile);
        app.settle(draw);
    }
    room.set(200.0);
    count.set(5000);
    app.settle(draw);
    assert!(used.get() <= 200.0 + 0.5);
}

#[test]
fn renaming_takes_focus_once_and_ends_with_ok_enter_or_escape() {
    let app = App::new();
    let value = std::cell::RefCell::new(String::from("Body 1"));
    let focused = Cell::new(false);
    let answer = Cell::new(None);
    let draw = |ui: &mut egui::Ui| {
        let mut flag = focused.get();
        if let Some(a) = menu::rename_menu(ui, &mut value.borrow_mut(), &mut flag) {
            answer.set(Some(a));
        }
        focused.set(flag);
    };
    app.settle(draw);
    assert!(focused.get() && has("rename:name"));
    app.run(vec![Event::Text("Lid".into())], draw);
    assert_eq!(*value.borrow(), "Lid", "everything was selected");
    app.key(Key::Enter, draw);
    assert_eq!(answer.take(), Some(true));
    app.settle(draw);
    app.key(Key::Escape, draw);
    assert_eq!(answer.take(), Some(false));
    value.borrow_mut().clear();
    focused.set(false);
    app.settle(draw);
    app.key(Key::Enter, draw);
    assert_eq!(answer.take(), None, "a blank name is not accepted");
}

#[test]
fn workspaces_are_listed_with_their_state_and_only_usable_ones_are_picked() {
    let app = App::new();
    let mut design = Item::action("design", "Design", "cube").key("current");
    design.enabled = true;
    let items = [design, Item::action("form", "Form", "cube"), Item::action("cam", "Manufacture", "cube").on(false)];
    let style = |item: &Item| (item.id == "design").then_some(WorkspaceStyle { slug: "design", description: "spec.open", tabs: None, ramp: None });
    let picked = std::cell::RefCell::new(Vec::new());
    let height = Cell::new(600.0);
    let draw = |ui: &mut egui::Ui| {
        let menu = WorkspaceMenu { items: &items, style: &style, footer: "footer line" };
        if let Some(item) = menu::workspace_menu(ui, &menu, Some(1), height.get()) {
            picked.borrow_mut().push(item.id);
        }
    };
    let out = app.settle(draw);
    for label in ["Workspace", "Current", "Planned", "Open it", "footer line"] {
        assert!(text(&out).contains(&label.to_owned()), "{label}: {:?}", text(&out));
    }
    assert_eq!(rect("menu:design").width(), 450.0);
    assert_eq!(rect("menu:design").height(), 72.0);
    assert_eq!(rect("menu:cam").height(), 60.0);
    assert!(has("workspace:menu:design"));
    app.click("menu:cam", draw);
    app.click("menu:form", draw);
    assert_eq!(*picked.borrow(), ["form"]);
    height.set(150.0);
    app.settle(draw);
    assert!(has("menu:scroll_down"));
    height.set(f32::NAN);
    app.settle(draw);
}

// ---------------------------------------------------------------------------------------------
// Radial menu

fn wheel_items(n: usize) -> Vec<Item> {
    (0..n).map(|k| Item::action(&format!("i{k}"), &format!("Item {k}"), "cut").key("K")).collect()
}

#[test]
fn a_radial_menu_picks_the_hot_sector_by_its_real_shape() {
    let app = App::new();
    let mut items = wheel_items(12);
    items[2].enabled = false;
    let center = pos2(400.0, 350.0);
    let hot = Cell::new(Some(0));
    let picked = std::cell::RefCell::new(Vec::new());
    let draw = |ui: &mut egui::Ui| {
        if let Some(item) = radial_menu(ui, center, &items, hot.get()) {
            picked.borrow_mut().push(item.id);
        }
    };
    app.settle(draw);
    for k in 0..8 {
        assert!(has(&format!("radial:i{k}")), "{k}");
    }
    assert!(!has("radial:i8"), "eight sectors");
    // The first is at the top, then clockwise.
    assert!(at("radial:i0").y < center.y && (at("radial:i0").x - center.x).abs() < 1.0);
    assert!(at("radial:i2").x > center.x && (at("radial:i2").y - center.y).abs() < 1.0);
    let click = |to: Pos2| {
        app.click_at(to, PointerButton::Primary, draw);
    };
    assert_eq!(RADIAL_RADIUS, 150.0);
    click(center + vec2(0.0, -104.0));
    click(center + vec2(0.0, -148.0));
    assert_eq!(picked.borrow().len(), 2);
    picked.borrow_mut().clear();
    // The hub, outside the ring, the gap between sectors and another sector pick nothing.
    let gap = std::f32::consts::FRAC_PI_8;
    for miss in [vec2(0.0, -40.0), vec2(0.0, -153.0), 100.0 * vec2(gap.sin(), -gap.cos()), vec2(104.0, 0.0)] {
        click(center + miss);
    }
    assert!(picked.borrow().is_empty(), "{:?}", picked.borrow());
    hot.set(Some(2));
    click(center + vec2(104.0, 0.0));
    hot.set(Some(usize::MAX));
    click(center + vec2(0.0, -104.0));
    hot.set(None);
    click(center + vec2(0.0, -104.0));
    assert!(picked.borrow().is_empty(), "disabled or not hot");

    app.settle(|ui| {
        for center in [pos2(f32::NAN, 1.0), pos2(f32::INFINITY, 0.0)] {
            assert!(radial_menu(ui, center, &items, Some(0)).is_none());
        }
        radial_menu(ui, pos2(-1e30, 1e30), &items, Some(0));
        radial_menu(ui, center, &[], Some(0));
    });
}

// ---------------------------------------------------------------------------------------------
// Blur: settings and policy (drawing is tested on a device inside the crate)

#[test]
fn blur_radii_map_to_steps() {
    for bad in [-1.0, 60.5, f32::NAN, f32::INFINITY] {
        assert_eq!(blur::validate_radius(bad), Err("blur radius must be finite and between 0 and 60 physical pixels"));
        assert_eq!(blur::schedule(bad), None);
    }
    assert_eq!(blur::validate_radius(0.0), Ok(0.0));
    assert_eq!(blur::schedule(0.0), None);
    for (radius, levels) in [(0.5, 2), (8.0, 2), (8.1, 3), (18.0, 3), (19.0, 4), (30.0, 4), (31.0, 5), (60.0, 5)] {
        let (got, reach) = blur::schedule(radius).unwrap();
        assert_eq!(got, levels, "{radius}");
        let expected = radius / 2.0 / (35.0_f32 / 18.0 * (4.0_f32.powi(levels as i32) - 1.0)).sqrt();
        assert!((reach - expected).abs() < 1e-5, "{radius}: {reach} {expected}");
    }
    assert_eq!(blur::schedule_capped(60.0, 3).unwrap().0, 3);
    assert_eq!(blur::schedule_capped(60.0, 0).unwrap().0, 2);
    assert_eq!(blur::schedule_capped(60.0, usize::MAX).unwrap().0, 5);
    assert_eq!(blur::schedule_capped(4.0, 5).unwrap().0, 2);
}

#[test]
fn a_slow_gpu_is_asked_for_less_once_told_and_never_after_the_person_says_no() {
    let mut guard = blur::Guard::default();
    assert_eq!(guard.cap, 5);
    let slow = |guard: &mut blur::Guard, n: usize| (0..n).for_each(|_| guard.observe(40.0, 30.0, true));
    slow(&mut guard, 59);
    assert_eq!((guard.cap, guard.notice), (5, false));
    guard.observe(40.0, 16.0, true);
    slow(&mut guard, 59);
    assert_eq!(guard.cap, 5, "a fast frame starts the count again");
    slow(&mut guard, 1);
    assert_eq!((guard.cap, guard.notice), (4, true));
    guard.notice = false;
    slow(&mut guard, 60);
    assert_eq!((guard.cap, guard.notice), (3, false), "told once");
    slow(&mut guard, 600);
    assert_eq!(guard.cap, 2);
    guard.undo();
    assert_eq!((guard.cap, guard.notice, guard.opted_out), (5, false, true));
    slow(&mut guard, 600);
    assert_eq!(guard.cap, 5);
    // A radius that already takes the fewest steps is never lowered.
    let mut small = blur::Guard::default();
    (0..600).for_each(|_| small.observe(4.0, 30.0, true));
    assert_eq!(small.cap, 5);
    small.observe(f32::NAN, f64::NAN, true);
    small.reset();
}

#[test]
fn the_session_counts_only_new_consecutive_frames_while_something_moves() {
    let app = App::new();
    let mut session = blur::Session::default();
    let paint = |frame, continuous| Some(blur::PaintedFrame { frame, interval_ms: Some(40.0), continuous });
    let sample = |session: &mut blur::Session, painted, revision, moving: bool| {
        app.run(vec![], |ui| {
            if moving {
                ui.ctx().request_repaint();
            }
            session.sample(ui.ctx(), revision, 40.0, true, painted);
        });
    };
    for frame in 0..30 {
        sample(&mut session, paint(frame, true), 1, true);
    }
    assert_eq!(session.guard.streak, 30);
    sample(&mut session, paint(29, true), 1, true);
    assert_eq!(session.guard.streak, 30, "the same frame twice counts once");
    sample(&mut session, paint(31, true), 1, true);
    assert_eq!(session.guard.streak, 0, "a frame was missed");
    sample(&mut session, paint(32, true), 1, true);
    assert_eq!(session.guard.streak, 1);
    sample(&mut session, paint(33, true), 2, true);
    assert_eq!(session.guard.streak, 1, "a new setting starts again");
    sample(&mut session, None, 2, true);
    assert_eq!(session.guard.streak, 0);

    for key in 0..200 {
        session.dismiss(key);
        session.dismiss(key);
    }
    assert!(session.dismissed(199) && session.dismissed(136) && !session.dismissed(135));
}

#[test]
fn without_a_device_the_blur_is_off_and_costs_nothing() {
    let app = App::new();
    let mut state = blur::State::default();
    assert_eq!(state.capability(), blur::Capability::Unavailable("no GPU host"));
    assert_eq!(
        state.capability_for(egui::ViewportId::from_hash_of("pop-out")),
        blur::Capability::Unavailable("native pop-out source integration unavailable")
    );
    assert!(state.set_radius(61.0).is_err());
    state.set_radius(18.0).unwrap();
    assert_eq!(state.radius(), 18.0);
    state.set_surface_alpha(Some(100));
    state.set_tier_cap(usize::MAX);
    let fill = Color32::from_rgb(10, 20, 30);
    let out = app.settle(|ui| {
        let _scope = state.begin(ui.ctx(), true);
        assert!(!blur::enabled());
        assert_eq!(blur::panel_fill(fill), fill);
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(10.0, 10.0));
        let frame = Container::menu_frame().fill(Color32::TRANSPARENT);
        assert_eq!(blur::decorate(ui.painter(), frame, rect, Shape::Noop), Shape::Noop);
        Container::show_backing(ui, frame, |ui| ui.label("plain"));
    });
    assert!(!flat(&out).iter().any(|s| matches!(s, Shape::Callback(_))));
    assert_eq!(state.counters().textures_created, 0);
    assert!(state.painted_frame().is_none());
    assert_eq!(serde_json::to_value(state.capability()).unwrap(), serde_json::json!({"Unavailable": "no GPU host"}));
}

// ---------------------------------------------------------------------------------------------

#[test]
#[ignore = "benchmark"]
fn bench_menus() {
    let app = App::new();
    let items: Vec<Item> = (0..200).map(|k| Item::action(&format!("c{k}"), &format!("Command number {k}"), "cut").key("Ctrl+K")).collect();
    let radial = wheel_items(8);
    let time = |name: &str, draw: &mut dyn FnMut(&mut egui::Ui)| {
        app.settle(&mut *draw);
        let frames = 200;
        let started = std::time::Instant::now();
        for _ in 0..frames {
            let out = app.run(vec![], &mut *draw);
            std::hint::black_box(app.ctx.tessellate(out.shapes, out.pixels_per_point));
        }
        eprintln!("{name}: {:.3} ms per frame", started.elapsed().as_secs_f64() * 1000.0 / f64::from(frames));
    };
    time("menu of 200 rows, all drawn", &mut |ui| {
        Menu::show(ui, menu::LIST_W, |ui| {
            for item in &items {
                menu::list_row(ui, item);
            }
        });
    });
    time("menu of 200 rows in 600 points", &mut |ui| {
        Menu::show(ui, menu::LIST_W, |ui| {
            menu::scroll_rows(ui, Id::unique("bench"), 600.0, 6000.0, |ui| {
                for item in &items {
                    menu::list_row(ui, item);
                }
            });
        });
    });
    time("radial menu", &mut |ui| {
        radial_menu(ui, pos2(400.0, 350.0), &radial, Some(1));
    });
}
