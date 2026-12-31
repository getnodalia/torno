// SPDX-License-Identifier: MIT OR Apache-2.0
//! The other Engineering apps on Home: the installed ones in the rail, and the files they opened
//! last. What each app opened is a list on this computer that the apps share (`nodalia-suite`).
//! The disk is read on a thread, once each time Home opens.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use nodalia_app_icon::{AppIcon, Style, apps};
use nodalia_suite::{App, ENGINEERING, recent};

/// This app in the shared list.
const OWN: &str = "torno";
/// Files of the other apps shown.
const MOST_FILES: usize = 6;

/// A file another installed app opened.
pub(super) struct File {
    /// Its app: an index of [`Suite::apps`].
    app: usize,
    pub path: PathBuf,
    pub at: u64,
}

#[derive(Default)]
pub(super) struct Found {
    pub apps: Vec<(App, PathBuf)>,
    pub files: Vec<File>,
}

#[derive(Default)]
pub(super) struct Suite {
    found: Found,
    asked: bool,
    rx: Option<Receiver<Found>>,
}

impl std::ops::Deref for Suite {
    type Target = Found;

    fn deref(&self) -> &Found {
        &self.found
    }
}

impl Suite {
    /// Home opened: look again.
    pub fn ask_again(&mut self) {
        self.asked = false;
    }

    /// Asks once and takes the answer when it comes.
    pub fn poll(&mut self, ctx: &egui::Context) {
        // Tests see the apps they put there, not those of the person who runs them.
        if !self.asked && !cfg!(test) {
            self.asked = true;
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            let look = move || {
                let _ = tx.send(look(recent::place().as_deref()));
                ctx.request_repaint();
            };
            if std::thread::Builder::new().name("suite-apps".into()).spawn(look).is_ok() {
                self.rx = Some(rx);
            }
        }
        match self.rx.as_ref().map(Receiver::try_recv) {
            Some(Ok(found)) => {
                self.found = found;
                self.rx = None;
            }
            Some(Err(TryRecvError::Disconnected)) => self.rx = None,
            Some(Err(TryRecvError::Empty)) | None => {}
        }
    }

    #[cfg(test)]
    pub fn put(&mut self, found: Found) {
        self.found = found;
    }
}

impl Found {
    /// The app `file` belongs to.
    pub fn app_of(&self, file: &File) -> Option<App> {
        self.apps.get(file.app).map(|(app, _)| *app)
    }

    /// Opens the app at `index`, with nothing.
    pub fn open(&self, index: usize) -> Result<(), String> {
        let Some((app, at)) = self.apps.get(index) else { return Ok(()) };
        app.open(at, None).map_err(|error| format!("{}: {error}", app.name))
    }

    /// Opens the file at `index` in its app.
    pub fn open_file(&self, index: usize) -> Result<(), String> {
        let Some(file) = self.files.get(index) else { return Ok(()) };
        let Some((app, at)) = self.apps.get(file.app) else { return Ok(()) };
        app.open(at, Some(&file.path)).map_err(|error| format!("{}: {error}", app.name))
    }
}

fn look(list: Option<&Path>) -> Found {
    let apps = ENGINEERING.into_iter().filter(|app| app.id != OWN).filter_map(|app| app.find().map(|at| (app, at))).collect();
    with_files(apps, list)
}

/// The files of `list` that are there and whose app is one of `apps`.
fn with_files(apps: Vec<(App, PathBuf)>, list: Option<&Path>) -> Found {
    let files = list
        .map(recent::load)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|opened| {
            let app = apps.iter().position(|(app, _)| app.id == opened.app)?;
            opened.path.exists().then_some(File { app, path: opened.path, at: opened.at })
        })
        .take(MOST_FILES)
        .collect();
    Found { apps, files }
}

/// The app's icon at `points`.
pub(super) fn icon(ctx: &egui::Context, app: App, points: f32) -> Option<egui::TextureId> {
    let art: &AppIcon = match app.id {
        "forja" => &apps::FORJA,
        "vortia" => &apps::VORTIA,
        "abaco" => &apps::ABACO,
        "circuito" => &apps::CIRCUITO,
        "codigo" => &apps::CODIGO,
        _ => return None,
    };
    nodalia_app_icon::texture(ctx, art, Style::Face, points).map(|icon| icon.id())
}

/// Tells the other apps that `path` was opened or saved here. A list that cannot be written is no
/// reason to trouble anyone: the file itself is open.
pub(super) fn note(path: &str, at: u64) {
    if cfg!(test) {
        return;
    }
    let path = PathBuf::from(path);
    let _ = std::thread::Builder::new().name("suite-recent".into()).spawn(move || {
        if let (Some(place), true) = (recent::place(), path.is_absolute()) {
            let _ = recent::note(&place, recent::Opened { app: OWN.into(), path, at });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_that_are_there_of_apps_that_are_installed_are_listed() {
        let dir = std::env::temp_dir().join(format!("torno-suite-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let list = dir.join("recent.json");
        let (there, gone) = (dir.join("nozzle.vortia"), dir.join("gone.vortia"));
        std::fs::write(&there, "x").unwrap();
        for (app, path) in [("vortia", &there), ("vortia", &gone), ("abaco", &there), (OWN, &there)] {
            recent::note(&list, recent::Opened { app: app.into(), path: path.clone(), at: 5 }).unwrap();
        }
        recent::note(&list, recent::Opened { app: "vortia".into(), path: there.clone(), at: 6 }).unwrap();
        let vortia = App::engineering("vortia").unwrap();
        let found = with_files(vec![(vortia, PathBuf::from("/opt/vortia"))], Some(&list));
        let shown: Vec<_> = found.files.iter().map(|file| (found.app_of(file), file.path.clone())).collect();
        assert_eq!(shown, [(Some(vortia), there)]);
        assert!(with_files(Vec::new(), None).files.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_other_app_of_the_suite_has_its_icon() {
        let ctx = egui::Context::default();
        for app in ENGINEERING.into_iter().filter(|app| app.id != OWN) {
            assert!(icon(&ctx, app, 19.0).is_some(), "{}", app.name);
        }
    }
}
