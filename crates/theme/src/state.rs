// SPDX-License-Identifier: MIT OR Apache-2.0
//! The theme state of the UI thread, and the guards that override it for a while.

use std::cell::{Cell, RefCell};
use std::marker::PhantomData;

use crate::palette::accent_logo;
use crate::{ColorVision, Tokens};

/// A user theme's palette, used for the darkness it says it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Custom {
    pub dark: bool,
    pub tokens: Tokens,
}

/// The palette of the current ribbon tab, computed by the host once a frame.
#[derive(Clone, Copy)]
pub struct PublishedTab {
    /// The state the frame was computed for; it is ignored once that changes.
    pub environment: Environment,
    pub tokens: Tokens,
    pub view: Tokens,
    pub tab_surfaces: bool,
}

thread_local! {
    static DARK: Cell<bool> = const { Cell::new(true) };
    static VISION: Cell<ColorVision> = const { Cell::new(ColorVision::Off) };
    static CUSTOM: RefCell<Option<Custom>> = const { RefCell::new(None) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    static LOGO: Cell<bool> = const { Cell::new(false) };
    static VIEWPORT_DARK: Cell<Option<bool>> = const { Cell::new(None) };
    static BACKGROUND: Cell<Option<[u8; 3]>> = const { Cell::new(None) };
    static PUBLISHED: RefCell<Option<PublishedTab>> = const { RefCell::new(None) };
    static PANEL: RefCell<Option<Tokens>> = const { RefCell::new(None) };
}

pub fn set_dark(dark: bool) {
    DARK.set(dark);
}

pub fn is_dark() -> bool {
    DARK.get()
}

pub fn vision() -> ColorVision {
    VISION.get()
}

pub fn set_vision(mode: ColorVision) {
    VISION.set(mode);
}

/// Draws the viewport in the other darkness than the panels; `None` follows them.
pub fn set_viewport_dark(dark: Option<bool>) {
    VIEWPORT_DARK.set(dark);
}

pub fn viewport_dark() -> bool {
    VIEWPORT_DARK.get().unwrap_or_else(is_dark)
}

/// The opaque viewport colour the user chose, if any.
pub fn set_viewport_background(rgb: Option<[u8; 3]>) {
    BACKGROUND.set(rgb);
}

pub(crate) fn background() -> Option<[u8; 3]> {
    BACKGROUND.get()
}

/// Draws the logo in the palette's accent; true if that changed.
pub fn set_logo_accent(on: bool) -> bool {
    LOGO.replace(on) != on
}

/// Installs or removes a user palette; true if that changed.
pub fn set_custom(custom: Option<Custom>) -> bool {
    let changed = CUSTOM.with_borrow(|current| *current != custom);
    if changed {
        CUSTOM.set(custom);
        GENERATION.set(GENERATION.get().wrapping_add(1));
    }
    changed
}

pub fn custom() -> Option<Custom> {
    CUSTOM.with_borrow(|custom| *custom)
}

/// The custom palette, if there is one for this darkness.
pub(crate) fn custom_tokens(dark: bool) -> Option<Tokens> {
    CUSTOM.with_borrow(|custom| custom.as_ref().filter(|custom| custom.dark == dark).map(|custom| custom.tokens))
}

pub fn set_published(frame: Option<PublishedTab>) {
    PUBLISHED.set(frame);
}

/// Reads the published frame, if it still matches the state it was computed for.
pub(crate) fn published<R>(read: impl FnOnce(&PublishedTab) -> R) -> Option<R> {
    let now = Environment::current();
    PUBLISHED.with_borrow(|frame| frame.as_ref().filter(|frame| frame.environment == now).map(read))
}

pub fn tab_surfaces_enabled() -> bool {
    published(|frame| frame.tab_surfaces).unwrap_or(false)
}

pub(crate) fn panel_override() -> Option<Tokens> {
    PANEL.with_borrow(|panel| *panel)
}

/// Restores what was installed before, on the thread that installed it.
struct Restore<F: FnMut()> {
    restore: F,
    _not_send: PhantomData<*const ()>,
}

impl<F: FnMut()> Drop for Restore<F> {
    fn drop(&mut self) {
        (self.restore)();
    }
}

/// Uses `tokens` as the custom palette of the current darkness until the guard is dropped.
pub fn scoped_tokens(tokens: Tokens) -> impl Drop {
    let previous = custom();
    set_custom(Some(Custom { dark: is_dark(), tokens }));
    Restore {
        restore: move || {
            set_custom(previous);
        },
        _not_send: PhantomData,
    }
}

/// Makes [`Tokens::get`] return exactly `tokens` while one panel is painted.
pub fn scoped_panel_tokens(tokens: Tokens) -> impl Drop {
    let previous = PANEL.replace(Some(tokens));
    Restore { restore: move || PANEL.set(previous), _not_send: PhantomData }
}

/// A snapshot of the state that shapes a palette.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Environment {
    pub dark: bool,
    pub vision: ColorVision,
    pub custom_generation: u64,
    pub logo: bool,
    /// The viewport override, not the darkness in effect.
    pub viewport: Option<bool>,
    pub background: Option<[u8; 3]>,
}

impl Environment {
    pub fn current() -> Self {
        Self {
            dark: is_dark(),
            vision: vision(),
            custom_generation: GENERATION.get(),
            logo: LOGO.get(),
            viewport: VIEWPORT_DARK.get(),
            background: background(),
        }
    }

    /// Adapts an authored palette to this snapshot.
    pub fn window(self, mut tokens: Tokens) -> Tokens {
        if self.logo {
            tokens.logo = accent_logo(tokens.accent);
        }
        tokens.with_vision(self.dark, self.vision)
    }
}

pub(crate) fn logo_accent() -> bool {
    LOGO.get()
}
