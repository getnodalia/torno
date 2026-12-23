//! A theme file that another program writes, and the desktop app reads again when it changes.

use super::MAX_BYTES;
use super::model::ThemeFile;
use super::read::{parse, too_big};
use std::io::Read;
use std::time::SystemTime;

/// The seconds between two looks at the file.
pub const FOLLOW_INTERVAL: f64 = 1.0;
/// The most bytes its path can have.
pub const MAX_FOLLOW_PATH: usize = 4096;

/// The path a person or an agent gave for a file to follow.
pub fn follow_path(path: &str) -> Result<String, String> {
    let path = path.trim();
    if path.len() <= MAX_FOLLOW_PATH && !path.contains(char::is_control) {
        Ok(path.to_owned())
    } else {
        Err(format!("a followed theme file's path is at most {MAX_FOLLOW_PATH} bytes without control characters"))
    }
}

/// When a file was written and its size, which tell whether it has changed.
type Stamp = (Option<SystemTime>, u64);

/// The file that is followed. While it is missing, half written or wrong, the last theme it had
/// stays on.
#[derive(Clone, Debug, Default)]
pub struct Follow {
    /// The file the app was started with, which comes before the one in the preferences and is
    /// not saved.
    pub launch: Option<String>,
    /// Whether the window was in use in the last frame. Coming back to it looks at the file.
    pub focused: bool,
    /// What is known of the file.
    seen: Seen,
}

#[derive(Clone, Debug, Default)]
struct Seen {
    path: String,
    looked: Option<f64>,
    stamp: Option<Stamp>,
    theme: Option<ThemeFile>,
    error: Option<String>,
}

/// What a look at the file found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FollowChange {
    None,
    /// A theme, with this name.
    Loaded(String),
    /// Something wrong that was not wrong the last time.
    Failed(String),
}

impl Follow {
    /// The file to follow, given the one in the preferences. Empty: none.
    pub fn path<'a>(&'a self, preference: &'a str) -> &'a str {
        let launch = self.launch.as_deref().unwrap_or_default().trim();
        if launch.is_empty() { preference.trim() } else { launch }
    }

    /// The last theme the file had.
    pub fn theme(&self) -> Option<&ThemeFile> {
        self.seen.theme.as_ref()
    }

    /// What is wrong with the file now.
    pub fn error(&self) -> Option<&str> {
        self.seen.error.as_deref()
    }

    /// Looks at the file at `path`, at the time `now` in seconds. It is only read if it has
    /// changed. `force`: read it whatever the time, and even if it has not.
    pub fn poll(&mut self, path: &str, now: f64, force: bool) -> FollowChange {
        if self.seen.path != path {
            self.seen = Seen { path: path.to_owned(), ..Seen::default() };
        }
        // A clock that went back is not waited for.
        let early = self.seen.looked.is_some_and(|looked| (0.0..FOLLOW_INTERVAL).contains(&(now - looked)));
        if path.is_empty() || (early && !force) {
            return FollowChange::None;
        }
        self.seen.looked = Some(now);
        self.seen.look(force)
    }
}

impl Seen {
    fn look(&mut self, force: bool) -> FollowChange {
        match self.read(force) {
            Ok(None) => FollowChange::None,
            Ok(Some(theme)) => {
                let name = theme.name.clone();
                (self.theme, self.error) = (Some(theme), None);
                FollowChange::Loaded(name)
            }
            Err(error) => {
                let known = self.error.replace(error.clone());
                if known.as_ref() == Some(&error) { FollowChange::None } else { FollowChange::Failed(error) }
            }
        }
    }

    /// The theme in the file, or `None` if it is as it was.
    fn read(&mut self, force: bool) -> Result<Option<ThemeFile>, String> {
        let unreadable = |error: std::io::Error| format!("can't read {}: {error}", self.path);
        let about = std::fs::metadata(&self.path).map_err(unreadable)?;
        if !about.is_file() {
            return Err(format!("{} is not a file", self.path));
        }
        if about.len() > MAX_BYTES as u64 {
            return Err(too_big());
        }
        let stamp = (about.modified().ok(), about.len());
        if self.stamp == Some(stamp) && !force {
            return Ok(None);
        }
        // It may have grown since. One byte more than it can have is enough to refuse it.
        let mut text = String::new();
        let file = std::fs::File::open(&self.path).map_err(unreadable)?;
        file.take(MAX_BYTES as u64 + 1).read_to_string(&mut text).map_err(unreadable)?;
        self.stamp = Some(stamp);
        let theme = parse(&text)?;
        Ok(Some(ThemeFile { id: format!("file-{}", theme.id), ..theme }))
    }
}
