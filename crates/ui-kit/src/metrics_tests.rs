use crate::metrics::dimension;
use crate::test_support::*;
use crate::*;
use torno_theme::Tokens;

use torno_ui_registry as registry;

#[test]
fn non_finite_and_tiny_row_widths_are_sanitized() {
    assert_eq!(dimension(f32::NAN), 0.0);
    assert_eq!(dimension(f32::INFINITY), 0.0);
    assert_eq!(dimension(-10.0), 0.0);
    let ctx = crate::test_support::context();
    for width in [0.0, 1.0, 12.0] {
        frame(&ctx, vec![], |ui| {
            ui.set_width(width);
            row(ui, "Tiny", |ui| {
                let mut value = String::new();
                field(ui, &mut value);
            });
        });
        assert!(registry::rect_of("dialog:row:Tiny").unwrap().is_finite());
    }
}

#[test]
fn a_growing_form_widens_past_the_cap_and_publishes_the_card_extra() {
    // #10620: inside `grow_form` the label column takes the width the widest label needs,
    // past the 1.6x cap an ordinary form clamps to, and the card's owner is told by how much
    // the card must widen so the control column keeps its room.
    let ctx = crate::test_support::context();
    let t = Tokens::get();
    let key = egui::Id::unique("grow-test");
    let long = "Anpassung an Leitkurve";
    let mut label = None;
    for _ in 0..3 {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(300.0);
            scope_grow(ui, key, |ui| {
                let mut value = String::new();
                row(ui, long, |ui| field(ui, &mut value));
            });
        });
        output.textures_delta.clear();
        label = registry::rect_of(&format!("dialog:label:{long}"));
    }
    let label = label.unwrap();
    let measured = ctx.fonts_mut(|f| f.layout_no_wrap(long.to_owned(), egui::FontId::proportional(t.font_label), t.dialog_label)).size().x;
    assert!(label.width() > t.form_label_width * 1.6, "past the ordinary cap: {label:?}");
    assert!(label.width() >= measured, "the label fits its column: {label:?} vs {measured}");
    let extra = ctx.data(|d| d.get_temp::<f32>(key)).unwrap();
    assert!((extra - (label.width() - t.form_label_width * 1.6)).abs() < 0.01, "the card grows only past the cap: {extra}");
}
