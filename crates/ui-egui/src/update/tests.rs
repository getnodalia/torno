// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;
use serde_json::json;

#[test]
fn test_builds_are_recognised() {
    assert!(is_test_version("0.43.0-test+abc1234"));
    assert!(is_test_version("0.43.0-test"));
    assert!(!is_test_version("0.43.0"));
    assert!(!is_test_version("0.43.0-rc.1"));
    assert!(!is_test_version("0.43.0-nightly.20261115.7.1"));
    assert!(!is_test_version("not a version"));
}

#[test]
fn the_version_links_to_its_release_notes() {
    // A release build opens the page of its own release; stable, candidate and nightly tags all exist.
    for v in ["0.17.0", "0.21.0-rc.2", "0.20.0-nightly.20261023.69.1"] {
        assert_eq!(release_notes_url(v, true), format!("https://github.com/getnodalia/torno/releases/tag/v{v}"));
    }
    // A development build has no release of its own: the release history.
    assert_eq!(release_notes_url("0.17.0", false), "https://github.com/getnodalia/torno/releases");
    // Anything that is not a version never ends up in a URL.
    assert_eq!(release_notes_url("0.1/../../x", true), "https://github.com/getnodalia/torno/releases");
    assert_eq!(release_notes_url("1.2", true), "https://github.com/getnodalia/torno/releases");
    assert_eq!(release_notes_url("a.b.c", true), "https://github.com/getnodalia/torno/releases");
}

#[test]
fn the_snap_package_is_told_from_a_terminal_inside_another_snap() {
    let env =
        |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(name, _)| *name == k).map(|(_, v)| (*v).to_string());
    assert!(is_snap(&env(&[("SNAP", "/snap/torno/1"), ("SNAP_NAME", "torno")])));
    assert!(is_snap(&env(&[("SNAP", "/snap/torno/1")])));
    assert!(!is_snap(&env(&[("SNAP", "/snap/code/1"), ("SNAP_NAME", "code")])));
    assert!(!is_snap(&env(&[])));
}

#[test]
fn the_updater_knows_only_torno_s_own_releases() {
    assert_eq!(UPDATE_APP.name, "Torno");
    assert_eq!(UPDATE_APP.repo, "getnodalia/torno");
    assert_eq!(UPDATE_APP.bundle, "Torno.app");
    assert_eq!(UPDATE_APP.version, current_version());
}

/// A release answer GitHub would send for `tag`, with the package of the system running the test.
fn release_answer(tag: &str) -> String {
    let base = format!("https://github.com/getnodalia/torno/releases/download/{tag}");
    let assets: Vec<_> = nodalia_update::preferred_assets()
        .iter()
        .map(|ending| format!("torno-{tag}-{ending}"))
        .map(|name| json!({"name": name, "browser_download_url": format!("{base}/{name}"), "digest": format!("sha256:{}", "0".repeat(64)), "size": 10}))
        .collect();
    json!({"tag_name": tag, "html_url": format!("https://github.com/getnodalia/torno/releases/tag/{tag}"), "body": "Notes", "assets": assets})
        .to_string()
}

fn feed(tag: &str) -> (std::path::PathBuf, nodalia_update::egui::Source) {
    let path = std::env::temp_dir().join(format!("torno-feed-{}-{tag}.json", std::process::id()));
    std::fs::write(&path, release_answer(tag)).unwrap();
    let source = feed_source(path.clone());
    (path, source)
}

#[test]
fn a_feed_file_stands_in_for_github() {
    let (path, newer) = feed("v999.0.0");
    match newer().unwrap() {
        nodalia_update::Check::Available(release) => assert_eq!(release.version, "999.0.0"),
        other => panic!("{other:?}"),
    }
    let (other, older) = feed("v0.0.1");
    assert_eq!(older().unwrap(), nodalia_update::Check::UpToDate);
    let _ = (std::fs::remove_file(path), std::fs::remove_file(other));
    let missing = feed_source(std::env::temp_dir().join("torno-feed-that-does-not-exist.json"));
    assert!(missing().is_err());
}

#[test]
fn a_feed_that_is_not_a_release_is_an_error_not_a_panic() {
    let path = std::env::temp_dir().join(format!("torno-feed-garbage-{}.json", std::process::id()));
    for body in ["", "{", "[]", "null", "{\"tag_name\": 7}"] {
        std::fs::write(&path, body).unwrap();
        assert!(feed_source(path.clone())().is_err(), "{body}");
    }
    let _ = std::fs::remove_file(path);
}

#[test]
fn checks_are_off_when_the_policy_says_so() {
    let mut h = crate::scenario::Harness::new();
    assert!(available(&h.app));
    h.app.policy.mandatory.check_for_updates = Some(false);
    assert!(!available(&h.app));
    check_now(&mut h.app, &h.ctx);
    assert!(!h.app.updater.check_requested, "a policy that forbids checks forbids Check now too");
    assert!(!h.app.updater.is_open());
}

#[test]
fn graphics_restart_asks_to_save_and_cancel_preserves_the_design() {
    let mut h = crate::scenario::Harness::new();
    h.app.updater.started = true;
    h.app.preferences.save_prompt_one_at_a_time = true;
    let program = std::env::current_exe().unwrap();
    h.app.services.graphics_restart = Some((program, Vec::new()));
    h.app.run("solid.box", json!({"length":10,"width":10,"height":10})).unwrap();
    restart_graphics(&mut h.app);
    assert!(!h.app.quit_requested);
    assert!(h.app.docs.quitting.is_some());
    assert!(h.app.session.is_dirty());
    crate::documents::control(&mut h.app, &json!({"answer":"cancel"}));
    tick(&mut h.app, &h.ctx);
    assert!(!h.app.quit_requested && h.app.docs.quitting.is_none());
    assert!(h.app.session.is_dirty());
    assert!(!take_graphics_restart(&mut h.app));
    assert!(take_launch(&mut h.app).is_none());
}

#[test]
fn graphics_restart_uses_normal_quit_and_keeps_the_saved_tab_paths() {
    let mut h = crate::scenario::Harness::new();
    let program = std::env::current_exe().unwrap();
    h.app.services.graphics_restart = Some((program.clone(), Vec::new()));
    h.app.session.path = Some("/saved/design.sc".into());
    h.app.session.mark_saved();
    restart_graphics(&mut h.app);
    assert!(h.app.quit_requested);
    assert_eq!(h.app.preferences.open_designs, ["/saved/design.sc"]);
    assert!(take_graphics_restart(&mut h.app));
    assert_eq!(take_launch(&mut h.app), Some((program, Vec::new())));
    assert!(!take_graphics_restart(&mut h.app));
}

#[test]
fn graphics_restart_without_a_native_host_never_closes_the_app() {
    let mut h = crate::scenario::Harness::new();
    restart_graphics(&mut h.app);
    assert!(!h.app.quit_requested && h.app.docs.quitting.is_none());
    assert!(take_launch(&mut h.app).is_none());
    assert!(!take_graphics_restart(&mut h.app));
}
