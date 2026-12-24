use super::*;

#[test]
fn assistant_bubble_stays_right_aligned_at_narrow_and_wide_widths() {
    for width in [220.0, 280.0, 440.0, 740.0] {
        let ctx = crate::test_support::context();
        for _ in 0..2 {
            crate::test_support::frame(&ctx, vec![], |ui| {
                ui.set_width(width);
                let left = ui.cursor().left();
                let available = ui.available_width();
                let bubble = assistant_bubble(ui, |ui| {
                    ui.label("A message that wraps within its bubble.");
                });
                assert!((bubble.response.rect.right() - (left + available)).abs() < 1.0);
                assert!(bubble.response.rect.width() <= available * 0.86 + 1.0);
            });
        }
    }
}

#[test]
fn assistant_bubble_stacks_message_and_file_summary_without_squeezing_either() {
    for width in [280.0, 440.0, 740.0] {
        let ctx = crate::test_support::context();
        for _ in 0..2 {
            crate::test_support::frame(&ctx, vec![], |ui| {
                ui.set_width(width);
                let bubble = assistant_bubble(ui, |ui| {
                    let message = ui.label("Make the plate thicker.").rect;
                    let files = ui.label("Files: plate-dimensions.txt").rect;
                    (message, files)
                });
                let (message, files) = bubble.inner;
                assert!(files.top() >= message.bottom(), "file summary must follow message vertically");
                assert!((message.left() - files.left()).abs() < 1.0, "both lines share the content inset");
                assert!(files.width() > Tokens::get().control_height * 3.0, "file summary must retain readable width");
                assert!(bubble.response.rect.height() < Tokens::get().control_height * 4.0, "two short lines remain compact");
            });
        }
    }
}

#[test]
fn assistant_send_only_activates_when_enabled() {
    for enabled in [false, true] {
        let ctx = crate::test_support::context();
        let mut position = egui::Pos2::ZERO;
        let mut clicked = false;
        crate::test_support::frame(&ctx, vec![], |ui| {
            position = assistant_send(ui, enabled, false, "Send").rect.center();
        });
        crate::test_support::frame(&ctx, crate::test_support::pointer(position, true), |ui| {
            clicked |= assistant_send(ui, enabled, false, "Send").clicked();
        });
        crate::test_support::frame(&ctx, crate::test_support::pointer(position, false), |ui| {
            clicked |= assistant_send(ui, enabled, false, "Send").clicked();
        });
        assert_eq!(clicked, enabled);
    }
}

#[test]
fn assistant_header_and_badge_share_reference_control_heights() {
    let ctx = crate::test_support::context();
    crate::test_support::frame(&ctx, vec![], |ui| {
        let t = Tokens::get();
        let header = assistant_header(ui, |ui| {
            ui.allocate_exact_size(vec2(t.space_24, t.form_close_size), egui::Sense::hover());
        });
        assert!((header.response.rect.height() - t.form_header_height).abs() < 1.0);
        let badge = assistant_badge(ui, "Ready", AssistantTone::Success);
        assert!((badge.rect.height() - (t.form_close_size - t.space_4)).abs() < 1.0);
    });
}
