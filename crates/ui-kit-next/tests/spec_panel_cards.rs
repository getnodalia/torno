// SPDX-License-Identifier: MIT OR Apache-2.0
//! Clean-room behavioural specifications for `Panel`, `Window`, `Card` controls, `HostMarker`,
//! and the specimen `gallery`.

use egui::{Id, Pos2, RawInput, Rect, Shape, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_kit_next::container::FeatureWindow;
use torno_ui_kit_next::frame::Side;
use torno_ui_kit_next::gallery::{ELEMENTS, check_elements};
use torno_ui_kit_next::test_support::{HostMarker, checkbox_shapes, context, each_shape, host_marker, raw_frame};
use torno_ui_kit_next::{Card, Container, LayoutMode, Panel, Part, Surface, Window, checkbox, picture_card, preset_card, toggle_tile};

#[test]
fn gallery_specimens_pass_bounds_and_geometry_in_both_themes() {
    check_elements(ELEMENTS, context);
}

#[test]
fn cards_render_enabled_disabled_and_selected_states() {
    let ctx = context();
    let out = raw_frame(&ctx, RawInput::default(), |ui| {
        ui.set_width(300.0);
        let draw_fig = |p: &egui::Painter, r: Rect| {
            p.rect_filled(r, 0.0, Tokens::get().panel);
        };
        let draw_preset_icon = |p: &egui::Painter, r: Rect, c: egui::Color32| {
            p.rect_filled(r, 0.0, c);
        };
        let active = Card { label: "Steel", sub: Some("Brushed"), selected: true, enabled: true, aspect: 1.5, figure: &draw_fig };
        let disabled = Card { label: "Glass", sub: None, selected: false, enabled: false, aspect: 1.5, figure: &draw_fig };
        let r1 = picture_card(ui, &active, 120.0);
        let r2 = toggle_tile(ui, &disabled, 120.0);
        let r3 = preset_card(ui, "Studio", "Soft", true, true, &draw_preset_icon, 120.0);
        assert!(r1.rect.is_positive() && r2.rect.is_positive() && r3.rect.is_positive());
    });
    assert!(!out.shapes.is_empty());
}

#[test]
fn panel_window_and_feature_host_marker_record_geometry() {
    let ctx = context();
    let mut open = true;
    let id = Id::unique("spec_feature_window");
    let viewport = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
    let mut final_out = None;
    for _ in 0..2 {
        final_out = Some(raw_frame(&ctx, RawInput { screen_rect: Some(viewport), focused: true, ..Default::default() }, |ui| {
            let panel_frame = Panel::feature_frame(ui.ctx(), LayoutMode::Floating, Side::Right);
            let panel = Panel::new("Extrude", Id::unique("spec_panel"), pos2(480.0, 40.0), viewport, Side::Right, panel_frame);
            panel.palette(ui, 0.0, 0.0, |ui, part| {
                if matches!(part, Part::Body) {
                    let mut checked = true;
                    let _ = checkbox(ui, "Symmetric", &mut checked);
                }
            });

            let _ = Window::new(Id::unique("spec_window"), "", "Settings").show(ui.ctx(), true, |ui| {
                ui.label("Window body");
            });

            let stock = egui::Window::new("Host Feature");
            let backing = Container::new(ui.ctx(), Surface::Window).frame(ui.ctx(), Tokens::get().dialog_body, Side::Right);
            let _ = FeatureWindow::new(stock, id, backing).open(&mut open).show_background(ui.ctx(), Some(host_marker), |ui| {
                ui.label("Feature content");
            });
        }));
    }
    let out = final_out.expect("frame output");

    let mut found_marker = false;
    for clipped in &out.shapes {
        each_shape(&clipped.shape, &mut |shape| {
            if let Shape::Callback(cb) = shape
                && let Some(marker) = cb.callback.downcast_ref::<HostMarker>()
                && marker.rect.is_positive()
            {
                found_marker = true;
            }
        });
    }
    assert!(found_marker, "host_marker callback must be emitted by FeatureWindow::show_background");

    let boxes = checkbox_shapes(&out);
    assert!(!boxes.is_empty(), "checkbox_shapes must extract rendered checkbox squares");
    assert!(boxes[0].1.len() >= 2, "checked checkbox must include both box and tick shape");
}
