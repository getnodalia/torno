// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the shell's layout counts on from the theme.

use egui::{Color32, Rect, Sense, Shape, pos2, vec2};
use nodalia_theme::engineering::layout;
use torno_theme::{Bevel, Borders, Tokens};

/// How far under the top of a control the highest line of the bevel `draw` puts on it is.
fn bevel_tops(draw: impl Fn(&Tokens, &egui::Ui, &egui::Response)) -> f32 {
    let marker = Color32::from_rgb(1, 2, 3);
    let bevel = Bevel { width: 1.0, highlight: marker, light: marker, shadow: marker, dark_shadow: marker };
    let tokens = Tokens { borders: Borders { bevel: Some(bevel), ..Borders::default() }, ..Tokens::light() };
    let ctx = egui::Context::default();
    let mut rect = Rect::NOTHING;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let (_, response) = ui.allocate_exact_size(vec2(80.0, 28.0), Sense::click());
        rect = response.rect;
        draw(&tokens, ui, &response);
    });
    output.textures_delta.clear();
    output
        .shapes
        .iter()
        .filter_map(|shape| match shape.shape {
            Shape::LineSegment { points: [a, b], stroke } if stroke.color == marker && a.y == b.y => Some(a.y - rect.top()),
            _ => None,
        })
        .fold(f32::INFINITY, f32::min)
}

/// A button's bevel is its own edge; an input's is a hairline inside its frame.
#[test]
fn a_button_bevel_is_on_its_edge_and_an_input_bevel_inside_it() {
    assert_eq!(bevel_tops(|t, ui, r| t.button_bevel(ui, r, false)), 0.5);
    assert_eq!(bevel_tops(|t, ui, r| t.input_bevel(ui, r)), 1.5);
}

/// A small round button in a strip is inset by its radius and a half step; its shadow stays in
/// the strip.
#[test]
fn the_shell_shadow_of_a_small_floating_button_stays_beside_it() {
    for t in [Tokens::light(), Tokens::dark()] {
        let button = Rect::from_center_size(pos2(100.0, 100.0), vec2(2.0 * t.space_14, 2.0 * t.space_14));
        let painted = t.shell_shadow().as_shape(button, t.space_14).visual_bounding_rect();
        assert!(painted.right() - button.right() <= t.space_6 + 1.0, "{painted:?}");
        assert!(painted.bottom() > button.bottom(), "it still falls below: {painted:?}");
    }
}

/// The measures the shell's forms, headers and search are laid out with.
#[test]
fn form_measures_fit_the_shell() {
    for t in [Tokens::light(), Tokens::dark()] {
        assert_eq!(t.control_height, layout::PROPERTY_ROW);
        assert_eq!(t.form_header_height, layout::TITLE_BAR);
        // Even a column widened for a long label leaves half of a form card to its values.
        assert!(t.form_label_width * 1.6 <= t.form_card_width / 2.0);
        // The open command search, two cards wide less a gap.
        assert_eq!(2.0 * t.form_card_width - t.space_8, 520.0);
        // A compound setting's label lines up with the caption beside it.
        assert_eq!(t.form_gap_y, t.space_6);
    }
}
