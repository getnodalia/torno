// SPDX-License-Identifier: MIT OR Apache-2.0
//! Which objects of a document become bodies, under which names, and what is said when something cannot be read.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{archive, box_shape, description, property};
use nodalia_fcstd::{Document, ReadError, detect, read};

fn label(text: &str) -> String {
    property("Label", &format!("<String value=\"{text}\"/>"))
}

fn shape(file: &str) -> String {
    property("Shape", &format!("<Part file=\"{file}\"/>"))
}

fn visible(yes: bool) -> String {
    property("Visibility", &format!("<Bool value=\"{yes}\"/>"))
}

fn group(members: &[&str]) -> String {
    let links: String = members.iter().map(|m| format!("<Link value=\"{m}\"/>")).collect();
    property("Group", &format!("<LinkList count=\"{}\">{links}</LinkList>", members.len()))
}

fn link_to(name: &str, file: &str) -> String {
    property("LinkedObject", &format!("<XLink file=\"{file}\" name=\"{name}\"/>"))
}

/// The document of these objects, each shape a box, with what the view settings say was shown.
fn made(objects: &[(&str, &str, String)], shown: &[(&str, bool)]) -> Vec<u8> {
    let xml = description(objects);
    let views: String =
        shown.iter().map(|(n, v)| format!("<ViewProvider name=\"{n}\"><Properties>{}</Properties></ViewProvider>", visible(*v))).collect();
    let gui = format!("<Document><ViewProviderData>{views}</ViewProviderData></Document>");
    let shape = box_shape();
    let mut entries = vec![("Document.xml", xml.into_bytes()), ("b.brp", shape), ("empty.brp", Vec::new())];
    if !shown.is_empty() {
        entries.push(("GuiDocument.xml", gui.into_bytes()));
    }
    archive(&entries)
}

fn listed(d: &Document) -> Vec<(&str, bool)> {
    d.bodies.iter().map(|b| (b.name.as_str(), b.hidden)).collect()
}

#[test]
fn names_are_labels_and_what_was_shown_is_what_the_view_says() {
    let objects =
        [("Part::Box", "A", label("Fr\u{e4}ser &amp; co") + &shape("b.brp") + &visible(true)), ("Part::Box", "B", shape("b.brp") + &visible(false))];
    let without = read(&made(&objects, &[])).unwrap();
    assert_eq!(listed(&without), [("Fr\u{e4}ser & co", false), ("B", true)]);
    let with = read(&made(&objects, &[("A", false), ("B", true)])).unwrap();
    assert_eq!(listed(&with), [("Fr\u{e4}ser & co", true), ("B", false)]);
}

#[test]
fn groups_do_not_duplicate_and_hidden_parts_hide() {
    let objects = [
        ("App::DocumentObjectGroup", "G", group(&["H", "A"]) + &visible(false)),
        ("App::DocumentObjectGroup", "H", group(&["B"])),
        ("Part::Box", "A", shape("b.brp")),
        ("Part::Box", "B", shape("b.brp")),
        ("Part::Box", "C", shape("b.brp")),
        // What a part gathers is not its own to show again.
        ("App::Part", "P", group(&["C"]) + &shape("b.brp")),
        ("App::Part", "Q", group(&["D"]) + &visible(false)),
        ("Part::Box", "D", shape("b.brp")),
    ];
    let d = read(&made(&objects, &[])).unwrap();
    // Hiding a plain group hides nothing: FreeCAD saves each child's own visibility. A part moves
    // and shows what it holds, so hiding it hides them.
    assert_eq!(listed(&d), [("A", false), ("B", false), ("C", false), ("D", true)]);
}

#[test]
fn a_body_stands_for_its_features() {
    let objects = [
        ("PartDesign::Body", "Body", group(&["Pad", "Binder"]) + &shape("b.brp")),
        ("PartDesign::Pad", "Pad", shape("b.brp")),
        ("PartDesign::ShapeBinder", "Binder", shape("b.brp")),
        ("PartDesign::SubShapeBinder", "Free", shape("b.brp")),
        ("Sketcher::SketchObject", "Sketch", shape("empty.brp")),
    ];
    assert_eq!(listed(&read(&made(&objects, &[])).unwrap()), [("Body", false)]);
}

#[test]
fn what_cannot_be_read_is_named_and_the_rest_comes_in() {
    let objects = [
        ("Part::Box", "Good", shape("b.brp")),
        ("Part::Box", "Gone", shape("missing.brp")),
        ("Part::Box", "Binary", shape("bin.brp")),
        ("Part::Box", "Broken", shape("broken.brp")),
        ("App::Link", "Far", link_to("Box", "other.FCStd")),
        ("App::Link", "Nowhere", link_to("Nothing", "")),
        ("App::Link", "Itself", link_to("Itself", "")),
    ];
    let shape = box_shape();
    let entries = [
        ("Document.xml", description(&objects).into_bytes()),
        ("b.brp", shape.clone()),
        ("bin.brp", b"something else".to_vec()),
        ("broken.brp", shape[..shape.len() / 2].to_vec()),
    ];
    let d = read(&archive(&entries)).unwrap();
    assert_eq!(listed(&d), [("Good", false)]);
    for name in ["Gone", "Binary", "Broken", "Far", "Nowhere", "Itself"] {
        assert!(d.warnings.iter().any(|w| w.starts_with(name)), "nothing said about {name}: {:?}", d.warnings);
    }
    assert!(d.warnings.iter().any(|w| w.contains("other.FCStd")));
}

#[test]
fn files_that_are_not_readable_say_why() {
    let objects = [("Part::Box", "A", shape("b.brp"))];
    let good = made(&objects, &[]);
    assert!(detect(&good));
    assert_eq!(read(b"solid cube").unwrap_err(), ReadError::NotFcstd);
    assert!(!detect(b"solid cube"));
    let other = archive(&[("word/document.xml", "<document/>")]);
    assert!(!detect(&other));
    assert_eq!(read(&other).unwrap_err(), ReadError::NotFcstd);
    let not_one = archive(&[("Document.xml", "<something/>")]);
    assert!(!detect(&not_one));
    assert_eq!(read(&not_one).unwrap_err(), ReadError::NotFcstd);
    assert!(matches!(read(&good[..good.len() / 2]), Err(ReadError::Damaged(_))));
    let cut = archive(&[("Document.xml", "<Document SchemaVersion=\"4\"><Objects>")]);
    assert!(matches!(read(&cut), Err(ReadError::Damaged(_))));
    let empty = [("Sketcher::SketchObject", "S", String::new())];
    assert!(matches!(read(&made(&empty, &[])), Err(ReadError::Nothing(_))));
    for e in [ReadError::NotFcstd, ReadError::TooLarge, ReadError::Damaged("x".to_owned()), ReadError::Nothing(Vec::new())] {
        assert!(e.to_string().ends_with('.'), "{e}");
    }
}

#[test]
fn links_that_multiply_stop() {
    // Forty groups, each holding two links to the next, and nothing at the end.
    let mut objects = Vec::new();
    let names: Vec<[String; 3]> = (0..40).map(|i| [format!("G{i}"), format!("L{i}"), format!("R{i}")]).collect();
    for (i, [g, l, r]) in names.iter().enumerate() {
        objects.push(("App::DocumentObjectGroup", g.as_str(), group(&[l, r])));
        let next = format!("G{}", i + 1);
        objects.push(("App::Link", l.as_str(), link_to(&next, "")));
        objects.push(("App::Link", r.as_str(), link_to(&next, "")));
    }
    objects.push(("Part::Box", "Box", shape("b.brp")));
    let d = read(&made(&objects, &[])).unwrap();
    assert_eq!(listed(&d), [("Box", false)]);
}
