// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pure title-bar layout geometry and tab-strip action/menu data structures.

use egui::{Color32, Rect, pos2, vec2};

/// Standard title-bar height in logical points.
pub const HEIGHT: f32 = 34.0;
/// Minimum space reserved to the right of the bug-report button for version text.
pub const RIGHT_GROUP: f32 = 60.0;
/// Space reserved for the right-hand chrome cluster (Assistant, Settings, Help).
pub const CLUSTER_BUTTONS: f32 = 108.0;
/// Horizontal offset from the left edge of the bug-report button to its text label.
pub const REPORT_TEXT_X: f32 = 29.0;

const COMPACT_BAR_WIDTH: f32 = 640.0;
const VERSION_RIGHT_PAD: f32 = 12.0;
const VERSION_LEFT_GAP: f32 = 8.0;
const NO_VERSION_MARGIN: f32 = 8.0;
const CLUSTER_GAP: f32 = 8.0;
const REPORT_ICON_ONLY_SIZE: f32 = 32.0;
const REPORT_COMPACT_WIDTH: f32 = 28.0;
const REPORT_HEIGHT: f32 = 26.0;
const REPORT_TEXT_TRAILING_PAD: f32 = 11.0;
const MIN_TABS_FOR_VERSION: f32 = 124.0;
const MIN_TABS_FOR_LABELED_REPORT: f32 = 216.0;
const HELP_CENTER_OFFSET: f32 = 18.0;

const TAB_MIN_WIDTH: f32 = 90.0;
const TAB_MAX_WIDTH: f32 = 220.0;
const PLUS_BUTTON_RESERVE: f32 = 34.0;
const OVERFLOW_BUTTON_RESERVE: f32 = 26.0;

/// Declarative menu row descriptor for document-tab and view-tab context menus.
#[derive(Clone, Copy, Debug)]
pub struct TabMenuRow<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub key_on_selected: &'a str,
    pub needs_others: bool,
    pub icon: &'a str,
    pub accent: Option<Color32>,
    pub heading: bool,
    pub separator_before: bool,
}

impl<'a> TabMenuRow<'a> {
    /// Creates an actionable tab menu entry.
    pub const fn new(id: &'a str, label: &'a str, key_on_selected: &'a str) -> Self {
        Self { id, label, key_on_selected, needs_others: false, icon: "", accent: None, heading: false, separator_before: false }
    }

    /// Creates a non-interactive section heading row.
    pub const fn heading(label: &'a str) -> Self {
        Self { id: label, label, key_on_selected: "", needs_others: false, icon: "", accent: None, heading: true, separator_before: false }
    }

    /// Marks this entry as requiring at least one sibling tab to be enabled.
    pub const fn needing_others(mut self) -> Self {
        self.needs_others = true;
        self
    }

    /// Inserts a visual separator immediately before this row.
    pub const fn separated(mut self) -> Self {
        self.separator_before = true;
        self
    }

    /// Attaches an icon identifier and optional accent color to this row.
    pub const fn with_icon(mut self, icon: &'a str, accent: Option<Color32>) -> Self {
        self.icon = icon;
        self.accent = accent;
        self
    }
}

/// User interaction emitted by the document-tab and design-view strips.
#[derive(Clone, Debug, PartialEq)]
pub enum TabAction {
    Select(usize),
    Close(usize),
    Menu { tab: usize, id: String },
    Reorder { from: usize, to: usize },
    StartRename { tab: usize, rect: Rect },
    RenameDone,
    RenameCancelled,
    Maximize,
    New,
    SelectView(usize),
    CloseView(usize),
    NewView,
    ViewRenameDone { view: usize },
    ViewRenameCancelled,
    ReorderView { from: usize, to: usize },
    ViewMenu { view: usize, id: String },
    PlusMenu { id: String },
    SwitcherMenu { id: String },
    TearOff(usize),
}

/// Computes the width reserved for the version string right of the bug-report button,
/// or `None` when the bar is too narrow to show a version label alongside tabs.
pub fn version_room(bar: Rect, captions: f32, tabs_start: f32, version_width: f32) -> Option<f32> {
    if bar.width() < COMPACT_BAR_WIDTH {
        return None;
    }
    let required = VERSION_RIGHT_PAD + version_width + VERSION_LEFT_GAP;
    let reserved = RIGHT_GROUP.max(required);
    let remaining_tabs = bar.right() - captions - reserved - REPORT_COMPACT_WIDTH - CLUSTER_BUTTONS - CLUSTER_GAP - tabs_start;
    if required <= RIGHT_GROUP || remaining_tabs >= MIN_TABS_FOR_VERSION { Some(reserved) } else { None }
}

/// Horizontal center of the Help button positioned immediately left of `report`.
pub fn help_x(report: Rect) -> f32 {
    report.left() - HELP_CENTER_OFFSET
}

/// Places the bug-report button inside `bar` and indicates whether its text label fits.
pub fn report_rect(bar: Rect, captions: f32, tabs_start: f32, label_width: f32, version_width: Option<f32>, icon_only: bool) -> (Rect, bool) {
    let version_reserve = version_width.and_then(|width| version_room(bar, captions, tabs_start, width));
    let right_edge = bar.right() - captions - version_reserve.unwrap_or(NO_VERSION_MARGIN);

    if icon_only {
        let rect = Rect::from_center_size(
            pos2(right_edge - REPORT_ICON_ONLY_SIZE / 2.0, bar.center().y),
            vec2(REPORT_ICON_ONLY_SIZE, REPORT_ICON_ONLY_SIZE),
        );
        return (rect, false);
    }

    let full_width = REPORT_TEXT_X + label_width + REPORT_TEXT_TRAILING_PAD;
    let show_label = (right_edge - CLUSTER_BUTTONS - tabs_start) >= MIN_TABS_FOR_LABELED_REPORT + full_width;
    let width = if show_label { full_width } else { REPORT_COMPACT_WIDTH };
    let half_h = REPORT_HEIGHT / 2.0;
    let rect = Rect::from_min_max(pos2(right_edge - width, bar.center().y - half_h), pos2(right_edge, bar.center().y + half_h));
    (rect, show_label)
}

/// Computes `(first_visible, visible_count, tab_width)` for a strip of `n` tabs within `room` points.
pub fn tab_layout(n: usize, selected: usize, room: f32) -> (usize, usize, f32) {
    let total = n.max(1);
    let usable = (room - PLUS_BUTTON_RESERVE).max(TAB_MIN_WIDTH);
    let even = usable / total as f32;
    if even >= TAB_MIN_WIDTH {
        return (0, total, even.min(TAB_MAX_WIDTH));
    }
    let visible = (((usable - OVERFLOW_BUTTON_RESERVE) / TAB_MIN_WIDTH).floor() as usize).max(1);
    let start = selected.saturating_sub(visible - 1).min(total - visible);
    (start, visible, TAB_MIN_WIDTH)
}

/// Resolves the destination index for a dragged tab (`from`) whose leading edge sits at `left`,
/// choosing the nearest slot boundary among the remaining visible tabs (earlier slot wins ties).
pub fn drop_slot(left: f32, x0: f32, widths: &[f32], first: usize, from: usize) -> usize {
    let mut cursor = x0;
    let mut best_offset = 0usize;
    let mut best_distance = (left - cursor).abs();
    let mut slot = 0usize;

    for (offset, &width) in widths.iter().enumerate() {
        if first + offset == from {
            continue;
        }
        cursor += width;
        slot += 1;
        let distance = (left - cursor).abs();
        if distance < best_distance {
            best_distance = distance;
            best_offset = slot;
        }
    }

    first + best_offset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_room_respects_compact_cutoff_and_long_labels() {
        let narrow = Rect::from_min_size(pos2(0.0, 0.0), vec2(639.0, HEIGHT));
        assert_eq!(version_room(narrow, 0.0, 100.0, 30.0), None);

        let edge = Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, HEIGHT));
        assert_eq!(version_room(edge, 0.0, 400.0, 30.0), Some(RIGHT_GROUP));

        let wide = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, HEIGHT));
        assert_eq!(version_room(wide, 100.0, 100.0, 80.0), Some(100.0));
        assert_eq!(version_room(edge, 138.0, 260.0, 80.0), None);
    }

    #[test]
    fn report_rect_switches_between_labeled_compact_and_icon_only() {
        let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, HEIGHT));
        let (labeled_rect, labeled) = report_rect(bar, 0.0, 100.0, 72.0, Some(36.0), false);
        assert!(labeled);
        assert_eq!(labeled_rect.right(), bar.right() - RIGHT_GROUP);
        assert_eq!(labeled_rect.width(), REPORT_TEXT_X + 72.0 + 11.0);
        assert_eq!(labeled_rect.height(), 26.0);
        assert!(help_x(labeled_rect) + 16.0 < labeled_rect.left());

        let (icon_rect, icon_labeled) = report_rect(bar, 138.0, 100.0, 72.0, None, true);
        assert!(!icon_labeled);
        assert_eq!(icon_rect.size(), vec2(32.0, 32.0));
        assert_eq!(icon_rect.right(), bar.right() - 138.0 - 8.0);
    }

    #[test]
    fn tab_layout_and_drop_slot_keep_selected_visible_and_pick_nearest_slot() {
        assert_eq!(tab_layout(0, 0, 500.0), (0, 1, 220.0));
        assert_eq!(tab_layout(3, 1, 500.0), (0, 3, (500.0 - 34.0) / 3.0));
        let (first, count, width) = tab_layout(10, 8, 420.0);
        assert_eq!(width, 90.0);
        assert!(count >= 1);
        assert!(first <= 8 && 8 < first + count);
        assert!((count as f32) * width + 26.0 + 34.0 <= 420.0);

        let widths = [100.0, 100.0, 100.0];
        assert_eq!(drop_slot(0.0, 10.0, &widths, 2, 2), 2);
        assert_eq!(drop_slot(60.0, 10.0, &widths, 2, 2), 2); // tie prefers earlier
        assert_eq!(drop_slot(61.0, 10.0, &widths, 2, 2), 3);
        assert_eq!(drop_slot(500.0, 10.0, &widths, 2, 2), 4);
    }
}
