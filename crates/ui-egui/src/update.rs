// SPDX-License-Identifier: MIT OR Apache-2.0
//! Updates (docs/book/src/guide/updates.md). The flow and its windows are the Nodalia suite's
//! own (`nodalia-update`), the same in every Nodalia app: one background check a day after the
//! start, Help ▸ Check for Updates… on request, and the engineering suite's window that offers the
//! new release and, where this copy can replace itself (AppImage, the `.app`, the Windows
//! installer), downloads it, checks its SHA-256 and installs it. Installs that something else
//! manages (a package, a distribution's repository, a development build), portable copies and
//! folders that cannot be written are pointed at the release page instead.
//!
//! The request is the only thing sent: no identifiers, no usage data. Nothing is installed without
//! a click, and never while a design has unsaved changes. Turning off Preferences ▸ General ▸
//! Check for updates automatically stops the automatic check; Check now still works. The browser
//! build never checks (it updates itself through its service worker).
//!
//! This module also keeps what restarting needs: the graphics restart of Preferences ▸ Graphics
//! asks the host to start Torno again as it quits ([`take_launch`]).

use std::path::PathBuf;

use crate::SolveApp;

/// Torno as the in-app updater knows it: updates come only from Torno's own releases, and on
/// macOS only replace `Torno.app`, the bundle its disk image carries.
#[cfg(not(target_arch = "wasm32"))]
pub const UPDATE_APP: nodalia_update::App =
    nodalia_update::App { name: "Torno", repo: "getnodalia/torno", bundle: "Torno.app", version: BUILD_VERSION, edition: None };

/// The version this binary reports to the updater: the release workflow's `TORNO_VERSION` when it
/// built the binary, else the crate version.
const BUILD_VERSION: &str = match option_env!("TORNO_VERSION") {
    Some(v) if !v.is_empty() => v,
    _ => env!("CARGO_PKG_VERSION"),
};

/// Torno's accent in the theme the window opens in, as the update window draws its main button.
#[cfg(not(target_arch = "wasm32"))]
fn accent(dark: bool) -> [u8; 3] {
    let a = torno_theme::ndl::palette(dark).accent_default;
    [a.r, a.g, a.b]
}

/// Where the releases' history is, for a build that is not a release.
const HISTORY: &str = "https://github.com/getnodalia/torno/releases";

/// Environment variable naming a file with a GitHub release answer, for tests and screenshots: the
/// check reads it instead of asking GitHub.
#[cfg(not(target_arch = "wasm32"))]
const FEED_ENV: &str = "TORNO_UPDATE_FEED";
/// `TORNO_UPDATE_CHECK=0` turns every check off.
#[cfg(not(target_arch = "wasm32"))]
const CHECK_ENV: &str = "TORNO_UPDATE_CHECK";

// ---- versions ---------------------------------------------------------------------------------

/// This build's version: the release workflow's `TORNO_VERSION` (with any suffix) when it built
/// this binary, else the crate version.
pub fn current_version() -> &'static str {
    BUILD_VERSION
}

/// The release workflow built this binary (`TORNO_VERSION` is set there). Anything else is a
/// development build, which never checks for updates by itself.
pub fn release_build() -> bool {
    option_env!("TORNO_VERSION").is_some_and(|v| !v.is_empty() && !is_test_version(v)) && !cfg!(debug_assertions)
}

/// A one-off test build (`0.43.0-test+abc1234`): it is not a release, so it is treated like a
/// development build.
pub fn is_test_version(v: &str) -> bool {
    let v = v.trim();
    let v = v.strip_prefix('v').unwrap_or(v);
    let v = v.split('+').next().unwrap_or(v);
    v.split_once('-').is_some_and(|(_, pre)| pre == "test")
}

/// Where the release notes of `version` are: its own release page for a release build, else,
/// for a development build or a string that is not a version, the release history.
pub fn release_notes_url(version: &str, release_build: bool) -> String {
    let core = version.split(['-', '+']).next().unwrap_or_default();
    let numbers = core.split('.').filter(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit())).count();
    let is_version =
        numbers == 3 && core.split('.').count() == 3 && version.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'));
    if release_build && is_version { format!("{HISTORY}/tag/v{version}") } else { HISTORY.to_string() }
}

// ---- the running state ------------------------------------------------------------------------

/// What the update check, its windows and a pending restart are doing between frames.
#[derive(Default)]
pub struct Updater {
    /// The shared flow, made at the first frame (desktop only).
    #[cfg(not(target_arch = "wasm32"))]
    flow: Option<nodalia_update::egui::Updater>,
    /// Help ▸ Check for Updates… was chosen; the next frame starts it with the context.
    pub(crate) check_requested: bool,
    /// `TORNO_UPDATE_CHECK=0`: no checks at all.
    pub(crate) off: bool,
    /// The one-time start-up work has run.
    started: bool,
    /// A program for the host to start as Torno exits (the graphics restart).
    launch: Option<(PathBuf, Vec<String>)>,
    /// The host should drop process-local graphics fallback overrides for this restart.
    graphics_restart: bool,
}

impl Updater {
    /// A window of the update flow is on screen (the control channel reports it).
    pub fn is_open(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.flow.as_ref().is_some_and(nodalia_update::egui::Updater::is_open)
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }
}

/// Checks may run here: not in the browser, not when `TORNO_UPDATE_CHECK=0` and not when the
/// organization's policy turned them off.
pub fn available(app: &SolveApp) -> bool {
    cfg!(not(target_arch = "wasm32")) && !app.updater.off && app.policy.mandatory.check_for_updates != Some(false)
}

/// Per frame: the first frame of each launch starts the automatic check (unless it is switched
/// off), a requested check starts, and a finished one is collected.
pub fn tick(app: &mut SolveApp, ctx: &egui::Context) {
    // Quitting to restart was cancelled (a "save changes?" answered Cancel).
    if app.updater.launch.is_some() && app.docs.quitting.is_none() && !app.quit_requested {
        app.updater.launch = None;
        app.updater.graphics_restart = false;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if !app.updater.started {
            app.updater.started = true;
            app.updater.off = std::env::var(CHECK_ENV).is_ok_and(|v| v == "0");
            let mut flow = nodalia_update::egui::Updater::new(UPDATE_APP)
                .with_accent(accent(ctx.global_style().visuals.dark_mode))
                .with_style(nodalia_update::egui::Style::Engineering);
            if let Some(feed) = std::env::var_os(FEED_ENV).map(PathBuf::from) {
                flow = flow.with_stamp(None).with_startup_delay(std::time::Duration::ZERO).with_source(feed_source(feed));
            }
            app.updater.flow = Some(flow);
        }
        let checks = available(app);
        let automatic = checks && crate::policy::check_updates(app);
        let requested = std::mem::take(&mut app.updater.check_requested);
        let Some(flow) = app.updater.flow.as_mut() else { return };
        if requested && checks {
            flow.check_now(ctx);
        } else if automatic {
            flow.check_at_start(ctx);
        }
        let action = flow.poll();
        act(app, ctx, action);
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = ctx;
        app.updater.started = true;
        app.updater.check_requested = false;
    }
}

/// Check now (Help or Preferences): the window shows the progress and whatever the answer is.
pub fn check_now(app: &mut SolveApp, _ctx: &egui::Context) {
    if available(app) {
        app.updater.check_requested = true;
    }
}

/// Draw the update windows while there is one and act on what they ask for.
pub fn show(app: &mut SolveApp, ctx: &egui::Context) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        // An install waits until no design holds unsaved changes.
        let safe_to_close = !crate::documents::any_dirty(app);
        let language = nodalia_update::Language::from_code(torno_ui_text::language());
        let Some(flow) = app.updater.flow.as_mut() else { return };
        let action = flow.show(ctx, language, safe_to_close);
        act(app, ctx, action);
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (app, ctx);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn act(_app: &mut SolveApp, ctx: &egui::Context, action: nodalia_update::egui::Action) {
    use nodalia_update::egui::Action;
    match action {
        Action::OpenUrl(url) => ctx.open_url(egui::OpenUrl::new_tab(url)),
        Action::Exit => {
            // The new version is starting, or a helper waits for this process to end. The install
            // only ran once nothing was unsaved, so the close goes through; exit anyway if the
            // window has not closed soon.
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_secs(5));
                std::process::exit(0);
            });
        }
        Action::None => {}
    }
}

/// The release a feed file holds (`TORNO_UPDATE_FEED`), for tests and screenshots.
#[cfg(not(target_arch = "wasm32"))]
fn feed_source(path: PathBuf) -> nodalia_update::egui::Source {
    use std::io::Read;
    std::sync::Arc::new(move || {
        let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        let mut body = Vec::new();
        file.take(4 * 1024 * 1024).read_to_end(&mut body).map_err(|e| e.to_string())?;
        let release = nodalia_update::parse_release(&body, nodalia_update::preferred_assets()).map_err(|e| e.to_string())?;
        if nodalia_update::compare_versions(&release.version, UPDATE_APP.version) == std::cmp::Ordering::Greater {
            Ok(nodalia_update::Check::Available(release))
        } else {
            Ok(nodalia_update::Check::UpToDate)
        }
    })
}

// ---- Preferences ------------------------------------------------------------------------------

/// What kind of copy this is, as Preferences names it: how it updates tells in the note beside it.
#[cfg(not(target_arch = "wasm32"))]
fn kind_label() -> &'static str {
    use nodalia_update::InstallKind;
    match nodalia_update::install_kind(&UPDATE_APP) {
        InstallKind::AppImage(_) => "AppImage",
        InstallKind::MacBundle(_) => "macOS app",
        InstallKind::WindowsMsi { .. } => "Windows installer",
        InstallKind::Portable(_) => "portable copy",
        InstallKind::NotWritable(_) => "read-only copy",
        InstallKind::Managed => "package",
    }
}

/// Preferences ▸ General: the automatic check and Check now.
pub fn prefs_rows(app: &mut SolveApp, ui: &mut egui::Ui) {
    use crate::ui_kit;
    let can = available(app);
    let policy = app.policy.mandatory.check_for_updates;
    let note = if cfg!(target_arch = "wasm32") {
        torno_ui_text::tr("update.prefs_web").to_string()
    } else if policy == Some(false) {
        torno_ui_text::tr("policy.updates_off").to_string()
    } else if !release_build() {
        torno_ui_text::format("update.prefs_dev", &[("version", current_version())])
    } else {
        #[cfg(not(target_arch = "wasm32"))]
        let kind = kind_label();
        #[cfg(target_arch = "wasm32")]
        let kind = "";
        torno_ui_text::format("update.prefs_note", &[("version", current_version()), ("kind", kind)])
    };
    let status = status_line(app);
    ui.horizontal_wrapped(|ui| {
        if can {
            if let Some((text, warning)) = &status {
                ui_kit::settings_badge(ui, text, *warning);
            }
        } else {
            let why = if policy == Some(false) { "policy.updates_off" } else { "update.check_unavailable" };
            ui_kit::settings_inline_note(ui, torno_ui_text::tr(why));
        }
        let r = ui_kit::button(ui, torno_ui_text::tr("update.check_now"), ui_kit::Button::Enabled(can && !checking(app)));
        crate::scenario::publish_target("prefs:check_now", r.rect);
        if can && r.clicked() {
            let ctx = ui.ctx().clone();
            check_now(app, &ctx);
        }
        let help = ui_kit::help_icon(ui, &note);
        crate::scenario::publish_target("prefs:updates_help", help.rect);
    });
    match policy {
        // The organization's answer shows in place of the person's, which is kept for when the policy goes.
        Some(mut set) => {
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(false, |ui| {
                    let check = ui_kit::checkbox(ui, torno_ui_text::tr("update.check_automatically"), &mut set);
                    crate::scenario::publish_target("prefs:check_updates", check.rect);
                });
                ui_kit::settings_inline_note(ui, torno_ui_text::tr("policy.set_by_organization"));
            });
        }
        None => {
            ui.add_enabled_ui(can, |ui| {
                let check = ui_kit::checkbox(ui, torno_ui_text::tr("update.check_automatically"), &mut app.preferences.check_updates);
                crate::scenario::publish_target("prefs:check_updates", check.rect);
            });
        }
    }
}

/// A check is running or about to run.
fn checking(app: &SolveApp) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use nodalia_update::egui::Status;
        app.updater.check_requested || app.updater.flow.as_ref().is_some_and(|f| matches!(f.status(), Status::Checking { .. }))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = app;
        false
    }
}

/// What the last check found, in a line, and whether it is a warning.
fn status_line(app: &SolveApp) -> Option<(String, bool)> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use nodalia_update::egui::Status;
        match app.updater.flow.as_ref()?.status() {
            Status::Checking { .. } => Some((torno_ui_text::tr("update.checking").to_string(), false)),
            Status::CheckFailed(error) => Some((torno_ui_text::format("update.failed", &[("error", error)]), true)),
            Status::Offer(release) | Status::Downloading { release, .. } | Status::Ready { release, .. } | Status::Installing(release) => {
                Some((torno_ui_text::format("update.available", &[("version", &release.version)]), false))
            }
            Status::UpToDate => Some((torno_ui_text::tr("update.up_to_date").to_string(), false)),
            Status::Idle | Status::InstallFailed(_) | Status::LastFailed(_) => None,
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = app;
        None
    }
}

// ---- restarting -------------------------------------------------------------------------------

/// Apply a saved graphics choice through the ordinary quit/save flow. Cancellation
/// leaves the app open and tick clears the scheduled relaunch.
pub fn restart_graphics(app: &mut SolveApp) {
    if let Some(launch) = app.services.graphics_restart.clone() {
        app.updater.launch = Some(launch);
        app.updater.graphics_restart = true;
        crate::documents::request_quit(app);
    }
}

/// Whether the pending launch applies graphics settings, consumed by the native host.
pub fn take_graphics_restart(app: &mut SolveApp) -> bool {
    std::mem::take(&mut app.updater.graphics_restart) && app.updater.launch.is_some()
}

/// For the host, as Torno exits: the program to start again.
pub fn take_launch(app: &mut SolveApp) -> Option<(PathBuf, Vec<String>)> {
    app.updater.launch.take()
}

/// The Torno Snap is running: `SNAP` is set and `SNAP_NAME`, when set, is ours. Torno started from
/// a terminal inside another snap (a confined editor) sees that snap's variables.
pub(crate) fn is_snap(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env("SNAP").is_some() && env("SNAP_NAME").is_none_or(|n| n.starts_with("torno"))
}

#[cfg(test)]
mod tests;
