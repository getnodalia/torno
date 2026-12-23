use super::*;

#[test]
fn interactive_preview_keeps_source_usage_and_replace_inside_the_card() {
    for dark in [false, true] {
        torno_theme::set_dark(dark);
        for width in [280.0, 305.0, 308.0, 356.0] {
            let ctx = crate::test_support::context();
            crate::test_support::raw_frame(&ctx, egui::RawInput::default(), |ui| {
                ui.set_width(width);
                super::super::scope(ui, |ui| {
                    sphere_preview_with_source(
                        ui,
                        "preview",
                        Sphere { color: Tokens::get().render_accent, kind: FinishKind::Metal, opacity: None },
                        "Brushed aluminium",
                        "Used by 4",
                        |ui| super::super::compact_dropdown_menu(ui, "source", "In Design", |_| {}),
                        |ui| super::super::searchable_icon_dropdown(ui, "spin", "Replace…", &mut String::new(), &[]),
                    );
                });
            });
            let card = torno_ui_registry::rect_of("dialog:list:preview").unwrap();
            assert!(card.width() <= width + 1.0, "{card:?}");
            for child in ["preview", "preview:replace", "preview:chip:0", "preview:chip:1"] {
                assert!(card.contains_rect(torno_ui_registry::rect_of(child).unwrap()), "{child}");
            }
        }
    }
}

#[test]
fn preview_keeps_sample_chips_and_replace_inside_the_shared_card() {
    for dark in [false, true] {
        torno_theme::set_dark(dark);
        for width in [280.0, 356.0] {
            let ctx = crate::test_support::context();
            crate::test_support::raw_frame(&ctx, egui::RawInput::default(), |ui| {
                ui.set_width(width);
                super::super::scope(ui, |ui| {
                    sphere_preview(
                        ui,
                        "preview",
                        Sphere { color: Tokens::get().render_accent, kind: FinishKind::Metal, opacity: None },
                        "A long appearance label that must fit the card",
                        ["Library", "Used by 1000"],
                        |ui| super::super::searchable_icon_dropdown(ui, "spin", "Replace…", &mut String::new(), &[]),
                    );
                });
            });
            let card = torno_ui_registry::rect_of("dialog:list:preview").unwrap();
            let sample = torno_ui_registry::rect_of("preview").unwrap();
            let replace = torno_ui_registry::rect_of("preview:replace").unwrap();
            assert!(card.width() <= width + 1.0, "{card:?}");
            assert!(card.contains_rect(sample) && card.contains_rect(replace));
            assert!(replace.left() > sample.right());
            for chip in ["preview:chip:0", "preview:chip:1"] {
                assert!(card.contains_rect(torno_ui_registry::rect_of(chip).unwrap()));
            }
        }
    }
}

#[test]
fn tiles_keep_three_columns_cell_sphere_badge_and_selection_in_both_themes() {
    for dark in [false, true] {
        torno_theme::set_dark(dark);
        let ctx = crate::test_support::context();
        let t = Tokens::get();
        let output = crate::test_support::raw_frame(
            &ctx,
            egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(320.0, 400.0))), ..Default::default() },
            |ui| {
                ui.set_width(240.0);
                super::super::scope(ui, |ui| {
                    let tiles = [
                        ("a", "Aluminum - Anodized"),
                        ("b", "Stainless Steel - Polished"),
                        ("c", "Neutral product studio with a very long descriptive label"),
                    ]
                    .map(|(id, name)| SphereTile {
                        id,
                        name,
                        sphere: Sphere { color: t.render_accent, kind: FinishKind::Satin, opacity: None },
                        selected: id == "b",
                        users: usize::from(id == "a"),
                        tip: "Hover details",
                        badge: Some("native"),
                    });
                    assert!(sphere_grid(ui, &tiles).is_none());
                });
            },
        );
        assert!(
            !output.shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::Text(text) if text.galley.job.text.contains("Hover details"))),
            "hover cards must stay closed without a pointer"
        );
        let a = torno_ui_registry::rect_of("a").unwrap();
        let b = torno_ui_registry::rect_of("b").unwrap();
        let c = torno_ui_registry::rect_of("c").unwrap();
        assert_eq!(a.top(), b.top());
        assert_eq!(b.top(), c.top());
        assert!(a.right() < b.left() && b.right() < c.left());
        fn meshes(shape: &egui::Shape) -> usize {
            match shape {
                egui::Shape::Mesh(_) => 1,
                egui::Shape::Vec(shapes) => shapes.iter().map(meshes).sum(),
                _ => 0,
            }
        }
        assert_eq!(output.shapes.iter().map(|shape| meshes(&shape.shape)).sum::<usize>(), 3);
        let ground = |at: Rect, color| {
            output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(r) if r.rect == at && r.fill == color && r.stroke.is_empty()))
        };
        assert!(ground(b, t.selected_bg) && ground(a, t.control_fill) && ground(c, t.control_fill), "the one in use is told by its ground");
        for id in ["a", "b", "c"] {
            let tile = torno_ui_registry::rect_of(id).unwrap();
            let label = torno_ui_registry::rect_of(&format!("{id}:label")).unwrap();
            let galley = torno_ui_registry::rect_of(&format!("{id}:galley")).unwrap();
            assert!(tile.contains_rect(label) && label.expand(0.1).contains_rect(galley), "{id}: tile {tile:?}, label {label:?}, galley {galley:?}");
        }
        let long_caption = crate::test_support::text_shapes(&output).find(|text| text.galley.job.text.starts_with("Neutral product")).unwrap();
        assert_eq!(long_caption.galley.rows.len(), 2);
        assert!(long_caption.galley.elided);
        assert_eq!(long_caption.galley.job.wrap.overflow_character, Some('…'));
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::Text(text) if text.galley.job.text=="native")));
    }
}

#[test]
fn drawn_balls_are_used_again_and_only_so_many_are_kept() {
    let mut drawn = Drawn::default();
    let first = Sphere { color: Color32::GOLD, kind: FinishKind::Satin, opacity: None }.look(32.0);
    let mesh = drawn.mesh(first);
    assert!(Arc::ptr_eq(&mesh, &drawn.mesh(first)));
    for index in 0..1000_u16 {
        let [high, low] = index.to_be_bytes();
        let look = Sphere { color: Color32::from_rgb(low, high, 100), kind: FinishKind::Gloss, opacity: Some(0.8) }.look(f32::from(index));
        let ball = Rect::from_min_size(Pos2::ZERO, Vec2::splat(f32::from(look.width))).expand(0.01);
        let mesh = drawn.mesh(look);
        assert!(drawn.0.len() <= KEPT && look.width <= WIDEST);
        assert!(mesh.vertices.len() <= 22 * 48 && mesh.is_valid());
        assert!(mesh.vertices.iter().all(|vertex| ball.contains(vertex.pos)), "{index}");
    }
    assert_eq!(drawn.0.len(), KEPT);
    assert!(!Arc::ptr_eq(&mesh, &drawn.mesh(first)), "the oldest one is gone");
}

#[test]
fn a_ball_has_a_size_and_an_opacity_whatever_is_asked_for() {
    let glass = Sphere { color: Color32::GOLD, kind: FinishKind::Glass, opacity: Some(f32::NAN) };
    for size in [f32::NAN, f32::INFINITY, -2.0, 0.0, f32::MAX] {
        let look = glass.look(size);
        assert!((1..=WIDEST).contains(&look.width));
        assert_eq!(look.opacity, 89, "what is usual for glass");
    }
}

#[test]
fn each_finish_looks_different_and_is_lit_from_above() {
    let mut seen: Vec<Vec<Color32>> = Vec::new();
    for kind in [FinishKind::Matte, FinishKind::Satin, FinishKind::Gloss, FinishKind::Metal, FinishKind::Glass] {
        let look = Sphere { color: Color32::from_rgb(90, 140, 200), kind, opacity: Some(1.0) }.look(32.0);
        let bright = |x, y, z| look.shade(x, y, z).intensity();
        assert!(bright(-0.46, -0.6, 0.65) > bright(0.46, 0.6, 0.65), "{kind:?}");
        let colors: Vec<_> = look.mesh().vertices.iter().map(|vertex| vertex.color).collect();
        assert!(!seen.contains(&colors), "{kind:?}");
        seen.push(colors);
    }
}
