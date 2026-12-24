//! Raster checks for the real Parameters and Crash Reports cards at device scales.
#[path = "support/raster.rs"]
mod raster;

use egui::{ColorImage, Rect, TextureId, pos2};
use serde_json::json;
use std::collections::HashMap;
use torno_theme::Tokens;
use torno_ui_egui::scenario::{self, Harness};

fn setup(dark: bool, ppp: f32) -> Harness {
    let mut h = Harness::new();
    h.call("ui.resize", json!({"width":1100,"height":1500}));
    h.call("ui.set", json!({"dark":dark}));
    h.app.home.open = false;
    h.app.preferences.ui_scale = ppp;
    h
}

fn capture(h: &mut Harness, name: &str) -> (image::RgbaImage, egui::FullOutput) {
    // Control calls run layout frames. A fresh context ensures this renderer receives
    // the initial font atlas and every icon texture, including the white fill texel.
    h.ctx = egui::Context::default();
    h.ctx.set_pixels_per_point(h.app.preferences.ui_scale);
    torno_ui_egui::fonts::setup_fonts(&h.ctx);
    torno_theme::apply(&h.ctx);
    let mut textures: HashMap<TextureId, ColorImage> = HashMap::new();
    for _ in 0..8 {
        raster::paint(h, &mut textures, vec![]);
    }
    if name.starts_with("crash-") {
        // ScrollAreaOutput reports the viewport before auto-shrink; use the painted list bounds.
        let viewport =
            scenario::rect_of("dialog:list:reports:viewport").unwrap().intersect(scenario::rect_of("dialog:list:reports").unwrap().shrink(1.0));
        let at = if name.ends_with("true") { viewport.right_top() + egui::vec2(-1.0, 4.0) } else { viewport.right_bottom() - egui::vec2(4.0, 1.0) };
        for _ in 0..8 {
            raster::paint(h, &mut textures, vec![egui::Event::PointerMoved(at)]);
        }
    }
    let out = raster::paint(h, &mut textures, vec![]);
    let image = raster::raster(h, &textures, out.clone());
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/popup-regressions");
    std::fs::create_dir_all(&dir).unwrap();
    let card = scenario::rect_of("dialog:window")
        .unwrap_or_else(|| scenario::rect_of("dialog:header").unwrap().union(scenario::rect_of("dialog:footer").unwrap()));
    let ppp = h.ctx.pixels_per_point();
    crop(&image, card, ppp).save(dir.join(format!("{name}.png"))).unwrap();
    (image, out)
}

fn crop(image: &image::RgbaImage, rect: Rect, ppp: f32) -> image::RgbaImage {
    image::imageops::crop_imm(
        image,
        (rect.left() * ppp).max(0.0) as u32,
        (rect.top() * ppp).max(0.0) as u32,
        (rect.width() * ppp) as u32,
        (rect.height() * ppp) as u32,
    )
    .to_image()
}

#[test]
fn parameter_transfer_buttons_use_existing_distinct_tray_arrows_at_1x_and_2x() {
    for dark in [false, true] {
        for ppp in [1.0, 2.0] {
            let mut h = setup(dark, ppp);
            h.app.start("parameters.change");
            let (image, out) = capture(&mut h, &format!("parameters-{dark}-{ppp}x"));
            let meshes = h.ctx.tessellate(out.shapes, ppp);
            let t = Tokens::get();
            let mut drawn = Vec::new();
            for (label, id) in [("Import…", "import_tray"), ("Export CSV…", "export_tray"), ("Export JSON…", "export_tray")] {
                let button = scenario::rect_of(&format!("dialog:button::{label}")).unwrap();
                assert_ne!(torno_ui_egui::icon_svg::resolve(id).master, "placeholder");
                // The interface icons are Nodalia Design's vector art, drawn as plain geometry
                // beside the label rather than as a named texture: the geometry inside the icon's
                // square (clear of the button's own outline) is the icon.
                let icon = egui::Rect::from_min_size(
                    egui::pos2(button.left() + t.space_10, button.top() + 3.0),
                    egui::vec2(t.space_14, button.height() - 6.0),
                );
                let mut shape: Vec<(i32, i32)> = meshes
                    .iter()
                    .filter_map(|clipped| match &clipped.primitive {
                        egui::epaint::Primitive::Mesh(mesh) => Some(mesh),
                        _ => None,
                    })
                    .flat_map(|mesh| mesh.vertices.iter())
                    .filter(|v| icon.contains(v.pos))
                    .map(|v| (((v.pos.x - icon.left()) * 10.0).round() as i32, ((v.pos.y - icon.top()) * 10.0).round() as i32))
                    .collect();
                shape.sort_unstable();
                shape.dedup();
                assert!(!shape.is_empty(), "{label} must draw its {id} icon inside its own button");
                drawn.push((label, shape));
                let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/popup-regressions");
                crop(&image, button, ppp).save(dir.join(format!("{id}-{label}-{dark}-{ppp}x.png"))).unwrap();
            }
            assert_ne!(torno_ui_egui::icon_svg::resolve("import_tray").master, torno_ui_egui::icon_svg::resolve("export_tray").master);
            assert_ne!(drawn[0].1, drawn[1].1, "Import… and Export CSV… must not draw the same arrow");
        }
    }
}

const REPORT: &str = "20261018-210412-bb60791ed6692f1d";

#[test]
fn crash_card_has_no_horizontal_bar_but_long_reports_still_scroll_vertically() {
    for dark in [false, true] {
        for ppp in [1.0, 2.0] {
            for long in [false, true] {
                let mut h = setup(dark, ppp);
                let folder = h.dir.join("crashes");
                for (id, message) in [
                    (REPORT, "The radius produced a degenerate face while rebuilding Fillet2.".to_owned()),
                    ("20261017-210412-bb60791ed6692f1d", "Long report line.\n".repeat(800)),
                ]
                .into_iter()
                .take(if long { 2 } else { 1 })
                {
                    std::fs::create_dir_all(folder.join(id)).unwrap();
                    std::fs::write(folder.join(id).join("report.json"), json!({"format":"solidcraft-crash/1", "id":id, "kind":"command_panic", "count":3,
                        "first_seen":"2026-10-18T21:04:12Z", "message":message,"command":{"command":"solid.fillet","params":{"radius":2}}, "backtrace":[], "app":{"version":"0.16.1"}, "system":{}}).to_string()).unwrap();
                }
                h.app.crashes.folder = Some(folder);
                h.call("ui.help", json!({"item":"crashes"}));
                let (image, _) = capture(&mut h, &format!("crash-{dark}-{ppp}x-long-{long}"));
                let viewport = scenario::rect_of("dialog:list:reports:viewport")
                    .unwrap()
                    .intersect(scenario::rect_of("dialog:list:reports").unwrap().shrink(1.0));
                // No horizontal bar: what the list holds is no wider than the list shows.
                let held = scenario::count_of("dialog:list:reports:content_width").unwrap();
                let shown = scenario::rect_of("dialog:list:reports:viewport").unwrap().width();
                assert!(held <= f64::from(shown) + 0.5, "content {held} in a list {shown} wide: long={long}, dark={dark}, ppp={ppp}");
                let divider = scenario::rect_of(&format!("dialog:divider:end:{REPORT}"));
                if long {
                    // A divider separates reports only; it is a full-width hairline.
                    let divider = divider.unwrap();
                    let frame = scenario::rect_of("dialog:list:reports").unwrap();
                    // The list has no outline, so the line reaches both its edges.
                    assert!((divider.left() - frame.left()).abs() <= 1.0 / ppp);
                    assert!((frame.right() - divider.right()).abs() <= 1.0 / ppp);
                    assert_eq!(divider.height(), 1.0);
                } else {
                    assert!(divider.is_none(), "no divider after the last report");
                }
                // The shared scroll bar is a translucent handle over the list, so it is told from the
                // list's ground rather than by one colour. The rows of the dividers are not counted.
                let inside = Rect::from_min_max(pos2(viewport.left() + 1.0, viewport.top() + 1.0), pos2(viewport.right(), viewport.bottom() - 1.0));
                let ground = *crop(&image, inside, ppp).get_pixel(0, 0);
                let marks = |area: Rect| {
                    let image = crop(&image, area, ppp);
                    let ruled = |y: u32| divider.is_some_and(|line| (area.top() + y as f32 / ppp - line.top()).abs() <= 1.0);
                    // The list's ground is a blurred glass, a shade or two uneven.
                    let stands_out = |p: &image::Rgba<u8>| p.0.iter().zip(ground.0).any(|(a, b)| a.abs_diff(b) > 8);
                    image.enumerate_pixels().filter(|(_, y, p)| !ruled(*y) && stands_out(p)).count()
                };
                let right = Rect::from_min_max(pos2(viewport.right() - 4.0, viewport.top() + 2.0), pos2(viewport.right(), viewport.bottom() - 2.0));
                let bar_pixels = marks(right);
                assert_eq!(bar_pixels > 0, long, "vertical scrollbar pixels: {bar_pixels}, long={long}, dark={dark}, ppp={ppp}");
            }
        }
    }
}
