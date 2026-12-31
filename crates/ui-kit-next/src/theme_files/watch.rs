// SPDX-License-Identifier: MIT OR Apache-2.0
//! Live polling of a user-authored theme file on disk for hot reload during theme development.

#[cfg(not(target_arch = "wasm32"))]
use std::time::SystemTime;

use super::MAX_FOLLOW_PATH;
#[cfg(not(target_arch = "wasm32"))]
use super::parser::parse;
use super::schema::ThemeFile;
#[cfg(not(target_arch = "wasm32"))]
use super::{FOLLOW_INTERVAL, MAX_BYTES};

/// Outcome of one [`Follow::poll`] check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FollowChange {
    None,
    Loaded(String),
    Failed(String),
}

/// Validates and trims a path intended for live theme watching.
///
/// An empty string is accepted and means live following is disabled.
pub fn follow_path(path: &str) -> Result<String, String> {
    let trimmed = path.trim();
    if trimmed.len() > MAX_FOLLOW_PATH {
        return Err(format!("theme path exceeds {MAX_FOLLOW_PATH} bytes"));
    }
    if trimmed.chars().any(char::is_control) {
        return Err("theme path contains control characters".to_owned());
    }
    Ok(trimmed.to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

/// State machine that tracks and reloads a single theme file on disk.
#[derive(Clone, Debug, Default)]
pub struct Follow {
    pub launch: Option<String>,
    pub focused: bool,
    watched_path: String,
    theme: Option<ThemeFile>,
    error: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    last_checked: Option<f64>,
    #[cfg(not(target_arch = "wasm32"))]
    stamp: Option<FileStamp>,
}

impl Follow {
    /// Returns the launch override path if non-empty, otherwise `preference`.
    pub fn path<'a>(&'a self, preference: &'a str) -> &'a str {
        match self.launch.as_deref() {
            Some(p) if !p.is_empty() => p,
            _ => preference,
        }
    }

    /// Last successfully loaded theme while following the active path.
    pub fn theme(&self) -> Option<&ThemeFile> {
        self.theme.as_ref()
    }

    /// Most recent error encountered while reading or validating the watched file.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Polls `path` at timestamp `now` (seconds), optionally bypassing the interval/stamp cache when `force` is `true`.
    pub fn poll(&mut self, path: &str, now: f64, force: bool) -> FollowChange {
        if path.is_empty() {
            self.watched_path.clear();
            self.theme = None;
            self.error = None;
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.last_checked = None;
                self.stamp = None;
            }
            return FollowChange::None;
        }

        #[cfg(target_arch = "wasm32")]
        {
            let _ = (now, force);
            FollowChange::None
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            self.poll_native(path, now, force)
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn record_failure(&mut self, message: String) -> FollowChange {
        if self.error.as_deref() == Some(message.as_str()) {
            FollowChange::None
        } else {
            self.error = Some(message.clone());
            FollowChange::Failed(message)
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn poll_native(&mut self, path: &str, now: f64, force: bool) -> FollowChange {
        let path_changed = self.watched_path != path;
        if path_changed {
            self.watched_path = path.to_owned();
            self.last_checked = None;
            self.stamp = None;
        }

        if !force
            && !path_changed
            && let Some(prev) = self.last_checked
            && now.is_finite()
            && prev.is_finite()
            && (now - prev) < FOLLOW_INTERVAL
        {
            return FollowChange::None;
        }
        self.last_checked = now.is_finite().then_some(now);

        let meta = match std::fs::metadata(path) {
            Ok(meta) => meta,
            Err(err) => return self.record_failure(format!("can't read theme file: {err}")),
        };
        if !meta.is_file() {
            return self.record_failure("watched path is not a file".to_owned());
        }
        if meta.len() > MAX_BYTES as u64 {
            return self.record_failure(format!("theme file exceeds {} KiB limit", MAX_BYTES / 1024));
        }

        let current_stamp = FileStamp { modified: meta.modified().ok(), len: meta.len() };
        if !force && !path_changed && self.stamp.as_ref() == Some(&current_stamp) && self.theme.is_some() && self.error.is_none() {
            return FollowChange::None;
        }

        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) => return self.record_failure(format!("can't read theme file: {err}")),
        };

        match parse(&text) {
            Ok(mut parsed) => {
                parsed.id = format!("file-{}", parsed.id);
                let display_name = parsed.name.clone();
                self.theme = Some(parsed);
                self.stamp = Some(current_stamp);
                self.error = None;
                FollowChange::Loaded(display_name)
            }
            Err(err) => self.record_failure(err),
        }
    }
}
