//! The application bar as components: the bar ([`show`]) and its document tabs ([`tabs`]). The bar: the app's mark and name, Home, the File button, the file
//! actions (Save, Undo, Redo…), room for the app's quick-access buttons, and at the right Help,
//! Settings, Report a bug, the command search's place and the version. The app describes the bar
//! as plain data ([`AppBar`]); [`show`] draws it inside the title bar's content rect and returns
//! what was chosen ([`BarAction`]) with the places it leaves to the app ([`BarOut`]): its quick
//! access buttons, an offer pill, the document tabs, the assistant and the search field. Its parts
//! are published in the widget registry under the names the app gives ([`Handles`]).

use egui::{Painter, Rect, pos2, vec2};
use torno_theme::Tokens;

/// The bar's height: the window's title bar on desktop builds.
pub const HEIGHT: f32 = 34.0;
/// Room for the version between Report a bug and the caption buttons, at the least.
pub const RIGHT_GROUP: f32 = 60.0;
/// The right-hand cluster's buttons (Assistant, Settings, Help) before Report a bug.
pub const CLUSTER_BUTTONS: f32 = 108.0;
/// The least room the document tabs keep when a long version takes its extra width: one tab and
/// its + button.
const TABS_KEPT: f32 = 124.0;
/// The least width of a document tab before the tabs scroll behind the » list.
const MIN_TAB: f32 = 90.0;
/// Where the Report a bug text starts, from the button's left edge.
pub const REPORT_TEXT_X: f32 = 29.0;
/// The fills of the bar's pills. They are the services' own colours (Ko-fi coral, Discord
/// blurple), the same in every theme; both take white ink.
pub mod brand {
    use egui::Color32;
    pub const KOFI: Color32 = Color32::from_rgb(0xFF, 0x5E, 0x5B);
    pub const DISCORD: Color32 = Color32::from_rgb(0x58, 0x65, 0xF2);
}
/// A bar narrower than this shows no product name, no Undo and Redo, and narrower file actions.
const COMPACT: f32 = 640.0;
/// Space the File menu keeps below its rows for its frame and a gap above the window's bottom.
/// The least height the File menu's rows get, about three rows, however short the window.

/// A link pill before Report a bug: a flat coloured capsule with a mark, a label while the bar is
/// wide and a small × on its right that asks to hide it.
#[derive(Clone, Copy, Debug)]
pub struct Pill<'a> {
    /// Its name in handles and in the actions it returns.
    pub id: &'a str,
    pub icon: &'a str,
    /// Shown beside the mark on a wide bar (`labelled`); empty for an icon-only pill.
    pub label: &'a str,
    pub labelled: bool,
    pub tip: &'a str,
    pub hide_tip: &'a str,
    /// The accessible names of the pill and of its ×.
    pub name: &'a str,
    pub hide_name: &'a str,
    pub fill: egui::Color32,
    pub ink: egui::Color32,
}

/// The room right of Report a bug for the version (`version_width`, measured), or None where the
/// bar shows none. The version sits 12 points from the caption buttons with a gap before the
/// button, so a longer one moves the button left instead of covering it. Its width over
/// [`RIGHT_GROUP`] comes only from the document tabs' spare room: where it would leave them less
/// than [`TABS_KEPT`], the version is hidden, as it is on a narrow bar.
pub fn version_room(bar: Rect, captions: f32, tabs_start: f32, version_width: f32) -> Option<f32> {
    if bar.width() < COMPACT {
        return None;
    }
    let need = 12.0 + version_width + 8.0;
    let room = RIGHT_GROUP.max(need);
    // The tabs end 8 points before the cluster, with Report a bug as an icon at the least.
    let tabs = bar.right() - captions - room - 28.0 - CLUSTER_BUTTONS - 8.0 - tabs_start;
    (need <= RIGHT_GROUP || tabs >= TABS_KEPT).then_some(room)
}

/// The centre of Help, between Settings and Report a bug.
pub fn help_x(report: Rect) -> f32 {
    report.left() - 18.0
}

/// The Report a bug button: labelled unless `icon_only`, when there is room for its text
/// (`label_width`, measured), otherwise just the icon. An icon-only button is a square the size of
/// Settings and Help. `version_width`: the measured version, when the bar shows it.
pub fn report_rect(bar: Rect, captions: f32, tabs_start: f32, label_width: f32, version_width: Option<f32>, icon_only: bool) -> (Rect, bool) {
    let room = version_width.and_then(|width| version_room(bar, captions, tabs_start, width));
    let right = bar.right() - captions - room.unwrap_or(8.0);
    if icon_only {
        return (Rect::from_min_size(pos2(right - 32.0, bar.center().y - 16.0), vec2(32.0, 32.0)), false);
    }
    // Icon, text and a margin that mirrors the icon side.
    let full = REPORT_TEXT_X + label_width + 11.0;
    let labeled = right - CLUSTER_BUTTONS - tabs_start >= 216.0 + full;
    let width = if labeled { full } else { 28.0 };
    (Rect::from_min_size(pos2(right - width, bar.center().y - 13.0), vec2(width, 26.0)), labeled)
}

/// A row of a tab's menu (Close, Close Other Tabs…), with its label and the key shown when the
/// menu is the selected tab's.
#[derive(Clone, Copy, Debug)]
pub struct TabMenuRow<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub key_on_selected: &'a str,
    /// Offered only while there are other tabs.
    pub needs_others: bool,
    /// A view glyph drawn before the label ([`paint_view_glyph`]); empty for none.
    pub icon: &'a str,
    /// The glyph's colour; none draws it in the menu's dim ink.
    pub accent: Option<egui::Color32>,
    /// A muted, non-clickable header (its `label` is the text) instead of a row.
    pub heading: bool,
    /// A separator line is drawn above this row.
    pub separator_before: bool,
}

impl<'a> TabMenuRow<'a> {
    /// A plain row with no icon, always on, with no separator above it.
    pub const fn new(id: &'a str, label: &'a str, key_on_selected: &'a str) -> Self {
        Self { id, label, key_on_selected, needs_others: false, icon: "", accent: None, heading: false, separator_before: false }
    }

    /// A muted header over the rows that follow; it is never chosen.
    pub const fn heading(label: &'a str) -> Self {
        Self { heading: true, ..Self::new(label, label, "") }
    }

    /// This row offered only while there are other tabs.
    pub const fn needing_others(mut self) -> Self {
        self.needs_others = true;
        self
    }

    /// This row with a separator line above it.
    pub const fn separated(mut self) -> Self {
        self.separator_before = true;
        self
    }

    /// This row with the view glyph `icon` in `accent` (the menu's dim ink for none).
    pub const fn with_icon(mut self, icon: &'a str, accent: Option<egui::Color32>) -> Self {
        self.icon = icon;
        self.accent = accent;
        self
    }
}

/// What the user chose on the tab strip this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum TabAction {
    Select(usize),
    Close(usize),
    /// A row of tab `tab`'s menu.
    Menu {
        tab: usize,
        id: String,
    },
    /// A tab dragged from one place to another.
    Reorder {
        from: usize,
        to: usize,
    },
    /// Rename tab `tab` in place (its rect, where a menu would open).
    StartRename {
        tab: usize,
        rect: Rect,
    },
    /// The name typed was kept, or the edit given up.
    RenameDone,
    RenameCancelled,
    Maximize,
    New,
    /// The selected design's view at this place was chosen, or its close button was.
    SelectView(usize),
    CloseView(usize),
    /// The + was clicked and the strip has no menu for it.
    NewView,
    /// The name typed into view `view` of the selected design was kept, or the edit given up.
    ViewRenameDone {
        view: usize,
    },
    ViewRenameCancelled,
    /// A view dragged to a new place within its design.
    ReorderView {
        from: usize,
        to: usize,
    },
    /// A row of a view's right-click menu, of the + menu, of the view switcher's footer.
    ViewMenu {
        view: usize,
        id: String,
    },
    PlusMenu {
        id: String,
    },
    SwitcherMenu {
        id: String,
    },
    /// The design tab at this place was released well below the bar: it goes to a window of its own.
    TearOff(usize),
}

/// Which tabs the strip shows in `room` points: (first, how many, tab width). Tabs shrink to
/// `MIN_TAB`; past that a window of tabs around `selected` is shown and the rest go in the »
/// list.
pub fn tab_layout(n: usize, selected: usize, room: f32) -> (usize, usize, f32) {
    let n = n.max(1);
    let avail = (room - 34.0).max(MIN_TAB);
    if avail / n as f32 >= MIN_TAB {
        return (0, n, (avail / n as f32).min(220.0));
    }
    // Leave room for the » button.
    let fit = (((avail - 26.0) / MIN_TAB).floor() as usize).max(1);
    let first = selected.saturating_sub(fit - 1).min(n - fit);
    (first, fit, MIN_TAB)
}

/// The place among the shown tabs (`first..`, `widths` wide in strip order from `x0`) for tab
/// `from` whose left edge is dragged to `left`: the slot whose place for it is nearest.
pub fn drop_slot(left: f32, x0: f32, widths: &[f32], first: usize, from: usize) -> usize {
    let mut best = (0, f32::INFINITY);
    let mut at = x0;
    let others = widths.iter().enumerate().filter(|(k, _)| first + k != from).map(|(_, w)| *w);
    for (k, w) in others.map(Some).chain([None]).enumerate() {
        if (left - at).abs() < best.1 {
            best = (k, (left - at).abs());
        }
        at += w.unwrap_or(0.0);
    }
    first + best.0
}

/// Tabs are rounded chips on the bar; the selected one has the stronger fill.
pub fn tab_shape(painter: &Painter, t: &Tokens, r: Rect, active: bool, hovered: bool) {
    let fill = if active {
        t.app_bar_tab_active
    } else if hovered {
        t.app_bar_hover
    } else {
        egui::Color32::TRANSPARENT
    };
    painter.rect_filled(r, t.radius_md, fill);
}

