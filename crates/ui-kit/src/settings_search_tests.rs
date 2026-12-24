use super::keys::outline;
use super::*;

/// Two pages of a host's settings window.
const PAGE_LAYOUT: usize = 2;
const PAGE_GRAPHICS: usize = 3;

/// A renamed setting is still found by its old label in the user's language, not only in English.
#[test]
fn search_finds_a_renamed_setting_by_its_old_localized_label() {
    // The kit's own test catalog holds the setting's current and former labels.
    crate::test_support::install_catalog();
    let _language = torno_ui_text::scope("de");
    let label = torno_ui_text::tr("prefs.sketch.state_icons");
    assert!(matches_text("Skizzensymbole", &[label]), "{label} is the former Skizzensymbole in der Farbe ihres Zustands");
    assert!(!matches_text("Qqqq", &[label]));
}

/// The search field and its empty result name the window they search (#8318): "Search
/// settings" under a "Preferences" title read as two names for one window.
#[test]
fn shared_standalone_cards_and_chips_filter_index_and_reveal_their_bounds() {
    use crate::Card;
    for kind in 0..4 {
        let ctx = crate::test_support::context();
        let mut target = Rect::NOTHING;
        let mut miss = Rect::NOTHING;
        let mut draw = |filter: &str| {
            crate::test_support::raw_frame(&ctx, Default::default(), |ui| {
                let _search = begin(ui, filter, "prefs");
                begin_page(ui, PAGE_LAYOUT, "Layout");
                for label in ["Performance", "Quality"] {
                    let card = Card { label, sub: None, selected: false, enabled: false, aspect: 1.0, figure: &|_, _| {} };
                    let response = match kind {
                        0 => crate::picture_card(ui, &card, 100.0),
                        1 => crate::toggle_tile(ui, &card, 100.0),
                        2 => crate::preset_card(ui, label, "", false, false, &|_, _, _| {}, 100.0),
                        _ => crate::settings_chip(ui, label, Default::default()),
                    };
                    assert!(!response.clicked());
                    if label == "Quality" {
                        target = response.rect;
                    } else {
                        miss = response.rect;
                    }
                }
                store_nav(ui);
            });
        };
        draw("Quality");
        assert!(!miss.is_positive(), "non-matching control {kind} has no layout");
        assert!(target.is_positive());
        let (_, _, hits) = nav(&ctx);
        assert_eq!(hits.len(), 1, "control {kind} owns one real keyboard target");
        assert_eq!((hits[0].page, hits[0].label.as_str()), (PAGE_LAYOUT, "Quality"));
        set_reveal(&ctx, Some(Reveal { page: PAGE_LAYOUT, label: "Quality".into(), until: f64::MAX, prefix: "prefs".into() }));
        torno_ui_registry::clear_handles();
        // The search is cleared before the selected setting is revealed.
        crate::test_support::raw_frame(&ctx, Default::default(), |ui| {
            let _search = begin(ui, "", "prefs");
            begin_page(ui, PAGE_LAYOUT, "Layout");
            let card = Card { label: "Quality", sub: None, selected: false, enabled: false, aspect: 1.0, figure: &|_, _| {} };
            let response = match kind {
                0 => crate::picture_card(ui, &card, 100.0),
                1 => crate::toggle_tile(ui, &card, 100.0),
                2 => crate::preset_card(ui, "Quality", "", false, false, &|_, _, _| {}, 100.0),
                _ => crate::settings_chip(ui, "Quality", Default::default()),
            };
            assert_eq!(torno_ui_registry::handle_at("prefs:revealed"), Some(response.rect.center()));
        });
    }
}

/// A help icon belongs to the control before it: when the search hides the setting, its icon
/// goes too, and with no search both stay (#16115). The checkbox is drawn straight in the row
/// (layout 0) or inside a child layout of the row, as the General page does (layout 1), and
/// the matching row comes first or last, so an icon after a shown control stays.
#[test]
fn a_help_icon_goes_with_the_setting_the_search_hides() {
    for layout in 0..2 {
        for order in [["Quality", "Performance"], ["Performance", "Quality"]] {
            for filter in ["Quality", ""] {
                let ctx = crate::test_support::context();
                let mut icons = Vec::new();
                for _ in 0..3 {
                    icons.clear();
                    crate::test_support::raw_frame(&ctx, Default::default(), |ui| {
                        let _search = begin(ui, filter, "prefs");
                        begin_page(ui, PAGE_LAYOUT, "Layout");
                        for label in order {
                            ui.horizontal(|ui| {
                                let mut on = false;
                                if layout == 0 {
                                    crate::checkbox(ui, label, &mut on);
                                } else {
                                    let size = vec2(200.0, 20.0);
                                    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                        crate::checkbox(ui, label, &mut on);
                                    });
                                }
                                icons.push(crate::help_icon(ui, "Help").rect);
                            });
                        }
                        store_nav(ui);
                    });
                }
                let shown: Vec<bool> = order.iter().map(|label| filter.is_empty() || *label == "Quality").collect();
                let drawn: Vec<bool> = icons.iter().map(|rect| rect.is_positive()).collect();
                assert_eq!(drawn, shown, "layout {layout}, order {order:?}, filter {filter:?}");
            }
        }
    }
}

/// The outline around a result leaves room on every side of the setting (#16115).
#[test]
fn a_result_outline_leaves_room_around_the_whole_setting() {
    let rect = Rect::from_min_size(egui::pos2(10.0, 10.0), vec2(100.0, 20.0));
    let around = outline(rect);
    assert!(around.left() < rect.left() && around.right() > rect.right(), "{around:?} around {rect:?}");
    assert!(around.top() < rect.top() && around.bottom() > rect.bottom(), "{around:?} around {rect:?}");
}

#[test]
fn shared_picture_choices_index_the_row_or_option_once_and_learn_aliases() {
    use crate::PictureChoice;
    let choices =
        [PictureChoice { key: "on", label: "Anti-aliasing", figure: |_, _| {} }, PictureChoice { key: "off", label: "Off", figure: |_, _| {} }];
    for (query, expected) in [("Sampling", "Sampling"), ("Anti-aliasing", "Anti-aliasing"), ("msaa", "Anti-aliasing")] {
        let ctx = crate::test_support::context();
        for _ in 0..4 {
            crate::test_support::raw_frame(&ctx, Default::default(), |ui| {
                let _search = begin(ui, query, "prefs");
                begin_page(ui, PAGE_GRAPHICS, "Graphics");
                assert_eq!(crate::settings_picture_choices(ui, "shared", "Sampling", &choices, 0, true), None);
                store_nav(ui);
            });
        }
        let (_, _, hits) = nav(&ctx);
        assert_eq!(hits.len(), 1, "{query} has one target");
        assert_eq!(hits[0].label, expected);
        assert_eq!(hits[0].page, PAGE_GRAPHICS);
        set_reveal(&ctx, Some(Reveal { page: PAGE_GRAPHICS, label: expected.into(), until: f64::MAX, prefix: "prefs".into() }));
        crate::test_support::raw_frame(&ctx, Default::default(), |ui| {
            let _search = begin(ui, "", "prefs");
            begin_page(ui, PAGE_GRAPHICS, "Graphics");
            crate::settings_picture_choices(ui, "shared", "Sampling", &choices, 0, true);
            let rect = torno_ui_registry::rect_of(if expected == "Sampling" { "dialog:row:Sampling" } else { "prefs:shared:on" }).unwrap();
            assert_eq!(torno_ui_registry::handle_at("prefs:revealed"), Some(rect.center()));
        });
    }
}
