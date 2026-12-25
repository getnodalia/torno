//! The search of commands: a field that grows out of the bar and a sheet of results that unfolds
//! under it. What is found and what it does are the owner's.
use crate::text::paint_text;
use crate::type_face::{bold, semibold};
use crate::{BackingTooltipExt as _, Container, Menu, MenuItem, Text, icons};
use egui::text::LayoutJob;
use egui::{
    Align2, Color32, CursorIcon, FontId, Frame, Margin, Painter, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, TextEdit, TextFormat, Ui,
    UiBuilder, WidgetInfo, lerp, pos2, vec2,
};
use std::ops::Range;
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};
use torno_ui_text::{tr, tr_label};

/// The field's text, for who has to give it the keyboard or take it away.
pub const SEARCH_TEXT_ID: &str = "torno_command_search_text";
/// Its names for the tests and for the guides that point at it.
const FIELD_TARGETS: [&str; 3] = ["ribbon:search", "shortcut:search", "palette:search"];
const SHEET_TARGETS: [&str; 2] = ["ribbon:search_popup", "palette:outer"];

fn hint() -> &'static str {
    tr_label("Search commands")
}

/// What goes on both sides of the text. All of it opens with the field.
struct Spacing {
    /// From an end to the icon or to the key.
    edge: f32,
    /// From them to the text.
    gap: f32,
    /// Inside the cap of the key, on both sides together.
    cap: f32,
}

impl Spacing {
    fn at(progress: f32) -> Self {
        let t = Tokens::get();
        let opens = |to: f32| lerp(t.space_4..=to, progress);
        Self { edge: opens(t.space_12), gap: opens(t.space_12), cap: opens(t.space_10) }
    }
}

/// The field, from closed in the bar, with `progress` 0, to open over the view, with 1.
pub struct SearchField<'a> {
    pub height: f32,
    pub progress: f32,
    pub open: bool,
    /// Whether it takes the keyboard now.
    pub focus: bool,
    /// Whether what it says is a command that cannot be read.
    pub invalid: bool,
    /// Whether the bar it is in is an island.
    pub floating: bool,
    /// The keys that open it, if any do.
    pub key: Option<&'a str>,
    /// The most characters it takes.
    pub limit: usize,
}

impl SearchField<'_> {
    fn radius(&self) -> f32 {
        let t = Tokens::get();
        let closed = if self.floating { t.radius_sm } else { t.radius_md };
        lerp(f32::from(closed)..=f32::from(t.radius_xl), self.progress)
    }

    pub fn show(&self, ui: &mut Ui, value: &mut String) -> Response {
        let t = Tokens::get();
        let id = egui::Id::unique(SEARCH_TEXT_ID);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), self.height), Sense::hover());
        for target in FIELD_TARGETS {
            publish_target(target, rect);
        }
        let active = self.open && (self.focus || ui.memory(|memory| memory.has_focus(id)));
        let edge = match (self.invalid, active) {
            (true, _) => Stroke::new(t.space_2, t.form_error),
            (false, true) => Stroke::new(t.space_2, t.form_primary),
            (false, false) => Stroke::NONE,
        };
        ui.painter().rect(rect, self.radius(), t.input_fill(), edge, StrokeKind::Inside);
        if let Some(bevel) = t.borders.bevel {
            bevel.paint(ui.painter(), rect.shrink(edge.width), self.radius(), true, ui.is_enabled());
        }
        let icon = |ui: &Ui, x: f32| {
            icons::paint_icon(ui.painter(), Rect::from_center_size(pos2(x, rect.center().y), vec2(t.space_16, t.space_16)), "ndl:search", 1.0)
        };
        // In a narrow bar there is only the icon.
        if !self.open && self.progress == 0.0 && rect.width() + 0.5 < CommandSearch::closed_width(ui.ctx(), self.key) {
            icon(ui, rect.center().x);
            return ui.interact(rect, id.with("icon"), Sense::click()).backing_on_hover_text(hint());
        }
        let space = Spacing::at(self.progress);
        icon(ui, rect.left() + (space.edge + t.space_8).min(rect.width() / 2.0));
        let mut end = rect.right() - space.edge;
        if let Some(key) = if self.open { Some("Esc") } else { self.key } {
            end = paint_key(ui.painter(), pos2(end, rect.center().y), key, space.cap) - space.gap;
        }
        let start = (rect.left() + space.edge + t.space_16 + space.gap).min(rect.right());
        let place = rect.with_min_x(start).with_max_x(end.max(start));
        let mut child = ui.new_child(UiBuilder::new().max_rect(place));
        child.set_clip_rect(ui.clip_rect().intersect(place));
        // egui makes an editor at least as tall as a control, which would put the text off the
        // middle of a lower field.
        child.spacing_mut().interact_size.y = self.height;
        // What takes values is written as code.
        let font = if value.contains('{') { FontId::monospace(t.font_label) } else { FontId::proportional(t.font_button) };
        let editor = crate::fields::text_input(TextEdit::singleline(value))
            .id(id)
            .char_limit(self.limit)
            .interactive(self.open)
            .hint_text(hint())
            .font(font)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .min_size(vec2(0.0, self.height));
        let response = child.add_sized(place.size(), editor);
        if self.focus {
            response.request_focus();
        }
        if ui.rect_contains_pointer(rect) {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        response
    }
}

/// Draws a key on its cap, which ends at `right`. Returns where it starts.
pub(crate) fn paint_key(painter: &Painter, right: egui::Pos2, key: &str, padding: f32) -> f32 {
    let t = Tokens::get();
    let text = painter.layout_no_wrap(key.to_owned(), FontId::monospace(t.font_small), t.form_dim);
    let size = text.size() + vec2(padding, t.space_4);
    let cap = Align2::RIGHT_CENTER.anchor_size(right, size);
    painter.rect_filled(cap, t.radius_sm, t.dialog_footer);
    painter.galley(cap.center() - text.size() / 2.0, text, t.form_dim);
    cap.left()
}

/// What a result says at its end in place of a key.
#[derive(Clone, Copy)]
pub enum SearchBadge {
    /// What it is.
    Kind,
    /// Whether the command that was written can run.
    Valid,
    Invalid,
}

impl SearchBadge {
    fn colors(self) -> (Color32, Color32) {
        let t = Tokens::get();
        match self {
            Self::Kind => (t.dialog_footer, t.form_dim),
            Self::Valid => (t.form_success_fill, t.form_success),
            Self::Invalid => (t.form_error_fill, t.form_error),
        }
    }

    /// Draws it, to end at `right`. Returns where it starts.
    fn paint(self, painter: &Painter, right: egui::Pos2, text: &str) -> f32 {
        let t = Tokens::get();
        let (fill, ink) = self.colors();
        let text = painter.layout_no_wrap(text.to_owned(), semibold(t.font_small), ink);
        let rect = Align2::RIGHT_CENTER.anchor_size(right, text.size() + vec2(t.space_16, t.space_4));
        painter.rect_filled(rect, t.radius_sm, fill);
        painter.galley(rect.center() - text.size() / 2.0, text, ink);
        rect.left()
    }
}

pub struct CommandSearch;

impl CommandSearch {
    /// How wide it is when it is open.
    pub fn width() -> f32 {
        let t = Tokens::get();
        2.0 * t.form_card_width - t.space_8
    }

    /// How wide it is in the bar to show its hint and `key`, the keys that open it.
    pub fn closed_width(ctx: &egui::Context, key: Option<&str>) -> f32 {
        let t = Tokens::get();
        let space = Spacing::at(0.0);
        let wide = |text: &str, font: FontId| ctx.fonts_mut(|fonts| fonts.layout_no_wrap(text.to_owned(), font, t.form_dim).size().x);
        let key = key.map_or(0.0, |key| space.gap + space.cap + wide(key, FontId::monospace(t.font_small)));
        // The last two points are for the caret and for what rounding takes.
        (2.0 * space.edge + t.space_16 + space.gap + wide(hint(), FontId::proportional(t.font_button)) + key + t.space_2).ceil()
    }

    /// The name of a group of results and how many there are.
    pub fn heading(ui: &mut Ui, label: &str, count: usize) {
        Menu::heading(ui, &format!("{}  {count}", tr(label)));
    }

    /// The command as it will run.
    pub fn detail(ui: &mut Ui, text: &str) {
        let t = Tokens::get();
        let frame = Frame::NONE.fill(t.control_fill).corner_radius(t.control_radius).inner_margin(t.space_8);
        Container::show_backing(ui, frame, |ui| crate::text(ui, text, Text::MonoNote("command_parameters")));
    }

    /// The sheet of results. All of it is laid out, and as much is seen as `progress` says.
    /// `command` tells whether a command with its values was written, which uses other keys.
    pub fn sheet(ui: &mut Ui, width: f32, progress: f32, command: bool, add: impl FnOnce(&mut Ui)) -> Rect {
        let t = Tokens::get();
        let key = ui.scope_id().with("search_sheet_height");
        let origin = ui.next_widget_position();
        let part = |height: f32| Rect::from_min_size(origin, vec2(width, height * progress));
        // How tall it is comes from the last frame, since what is under it is drawn first.
        let known = ui.data(|data| data.get_temp::<f32>(key)).unwrap_or_default();
        let ground = ui.painter().add(Shape::Noop);
        let room = Rect::from_min_size(origin, vec2(width, ui.available_height()));
        let mut child = ui.new_child(UiBuilder::new().id_salt("search_sheet").max_rect(room));
        child.set_clip_rect(ui.clip_rect().intersect(part(known)));
        child.spacing_mut().item_spacing.y = 0.0;
        let results = Frame::NONE.inner_margin(Margin { top: t.space_6 as i8, ..Margin::symmetric(t.space_6 as i8, 0) });
        results.show(&mut child, |ui| {
            ui.set_width((width - 2.0 * t.space_6).max(0.0));
            add(ui);
        });
        let foot = child.min_rect().bottom();
        let keys = Frame::NONE.inner_margin(Margin::symmetric(t.space_14 as i8, t.space_6 as i8));
        keys.show(&mut child, |ui| {
            ui.set_width((width - 2.0 * t.space_14).max(0.0));
            crate::text(ui, tr(if command { "search.command_keys" } else { "search.keys" }), Text::Note("search_keys"));
        });
        let all = child.min_rect();
        publish_rect("ribbon:search_footer", Rect::from_min_max(pos2(origin.x, foot), pos2(origin.x + width, all.bottom())));
        let height = all.height();
        if (known - height).abs() > 0.5 {
            ui.ctx().request_discard("the results of the search changed");
        }
        ui.data_mut(|data| data.insert_temp(key, height));

        let sheet = part(height);
        let frame = Menu::frame().inner_margin(0);
        Container::set_backing(ui.painter(), ground, frame, sheet.shrink(frame.stroke.width));
        Container::paint_inset(ui.painter(), sheet, frame);
        ui.allocate_rect(sheet, Sense::hover());
        for target in SHEET_TARGETS {
            publish_target(target, sheet);
        }
        sheet
    }
}

/// Where `label` says `query`, in bytes, whatever the case of either.
fn found(label: &str, query: &str) -> Option<Range<usize>> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return None;
    }
    label.char_indices().find_map(|(start, _)| {
        let mut left = query.as_str();
        // Letter by letter: one can take more or fewer bytes in the other case.
        for (at, letter) in label.get(start..)?.char_indices() {
            for lower in letter.to_lowercase() {
                left = left.strip_prefix(lower)?;
            }
            if left.is_empty() {
                return Some(start..start + at + letter.len_utf8());
            }
        }
        None
    })
}

/// `label` in one line, with what was looked for in bold.
fn marked(label: &str, query: &str, ink: Color32, width: f32) -> LayoutJob {
    let t = Tokens::get();
    let plain = TextFormat::simple(FontId::proportional(t.font_label), ink);
    let mark = TextFormat::simple(bold(t.font_label), t.selected_ink);
    let hit = found(label, query).unwrap_or(0..0);
    let mut job = LayoutJob::default();
    for (part, format) in [(0..hit.start, plain.clone()), (hit.clone(), mark), (hit.end..label.len(), plain)] {
        job.append(label.get(part).unwrap_or_default(), 0.0, format);
    }
    (job.wrap.max_width, job.wrap.max_rows) = (width.max(0.0), 1);
    job
}

impl MenuItem<'_> {
    /// The item as a result: its icon, its name over where it is and, at the end, its keys or a
    /// badge with them.
    pub fn search_row(&self, ui: &mut Ui, query: &str, path: &str, badge: Option<SearchBadge>) -> Response {
        let t = Tokens::get();
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), t.control_height + t.space_10), sense);
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
        if self.enabled && (self.highlighted || response.hovered()) {
            painter.rect_filled(rect, t.control_radius, if self.highlighted { t.selected_bg } else { t.hover });
        }
        let icon = Rect::from_center_size(pos2(rect.left() + t.space_10 + t.space_8, rect.center().y), vec2(t.space_16, t.space_16));
        self.icon.paint_plain(&painter, icon, if self.enabled { 1.0 } else { 0.4 });
        let mut end = pos2(rect.right() - t.space_8, rect.center().y);
        if !self.shortcut.is_empty() {
            end.x = match badge {
                Some(badge) => badge.paint(&painter, end, self.shortcut),
                None => paint_key(&painter, end, self.shortcut, t.space_10),
            } - t.space_10;
        }
        let words = rect.shrink2(vec2(0.0, t.space_3)).with_min_x(icon.right() + t.space_10);
        let words = words.with_max_x(end.x.max(words.left()));
        let ink = if self.enabled { t.form_ink } else { t.form_dim };
        painter.galley(words.min, painter.layout_job(marked(self.label, query, ink, words.width())), ink);
        paint_path(ui, words.with_min_y(rect.center().y + 1.0), path);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, self.enabled, self.label));
        publish_target(&format!("menu:{}", self.id), rect);
        response
    }
}

/// Where a command is: its tab and, after a mark, its group.
fn paint_path(ui: &Ui, mut rect: Rect, path: &str) {
    let t = Tokens::get();
    let font = FontId::proportional(t.font_small);
    let mut group = path;
    if let Some((tab, rest)) = path.split_once('›') {
        let tab = tab.trim();
        paint_text(ui, rect, tab, font.clone(), t.form_dim, false);
        let mark = rect.left() + ui.painter().layout_no_wrap(tab.to_owned(), font.clone(), t.form_dim).size().x + t.space_6;
        icons::glyphs::breadcrumb(&ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())), pos2(mark, rect.center().y), t.form_dim);
        rect.min.x = (mark + t.space_6).min(rect.right());
        group = rest.trim();
    }
    paint_text(ui, rect, group, font, t.form_dim, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ground of the field at some point of its way.
    fn ground(progress: f32, floating: bool, focus: bool, invalid: bool) -> egui::epaint::RectShape {
        let ctx = crate::test_support::context();
        let field = SearchField { height: 40.0, progress, open: true, focus, invalid, floating, key: Some("S"), limit: 4096 };
        let output = crate::test_support::raw_frame(&ctx, egui::RawInput::default(), |ui| {
            field.show(ui, &mut String::new());
        });
        let fill = Tokens::get().input_fill();
        let shapes = output.shapes.into_iter().map(|shape| shape.shape);
        let mut grounds = shapes.filter_map(|shape| if let Shape::Rect(rect) = shape { (rect.fill == fill).then_some(rect) } else { None });
        grounds.next().expect("the ground of the field")
    }

    #[test]
    fn the_corners_of_the_field_open_with_it() {
        let t = Tokens::get();
        for (floating, closed) in [(true, t.radius_sm), (false, t.radius_md)] {
            for progress in [0.0, 0.5, 1.0] {
                let radius = lerp(f32::from(closed)..=f32::from(t.radius_xl), progress).round() as u8;
                assert_eq!(ground(progress, floating, true, false).corner_radius, egui::CornerRadius::same(radius));
            }
        }
    }

    #[test]
    fn the_field_has_an_edge_only_with_the_keyboard_or_an_error() {
        let t = Tokens::get();
        assert!(ground(1.0, false, false, false).stroke.is_empty());
        assert_eq!(ground(1.0, false, true, false).stroke.color, t.form_primary);
        assert_eq!(ground(1.0, false, false, true).stroke.color, t.form_error);
    }

    #[test]
    fn a_theme_with_square_corners_keeps_the_field_square() {
        let square = Tokens { radius_sm: 0, radius_md: 0, radius_lg: 0, radius_xl: 0, control_radius: 0, sketch_mode_radius: 0, ..Tokens::dark() };
        let _theme = torno_theme::scoped_tokens(square);
        for progress in [0.0, 0.5, 1.0] {
            assert_eq!(ground(progress, true, true, false).corner_radius, egui::CornerRadius::ZERO);
        }
    }

    #[test]
    fn a_match_is_found_in_any_case_and_in_letters_that_change_size() {
        assert_eq!(found("Extrude Cut", " CUT "), Some(8..11));
        assert_eq!(found("Extrude", "x"), Some(1..2));
        assert_eq!(found("ffflat", "fl"), Some(2..4));
        assert_eq!(found("ÉTIRER", "étir"), Some(0..5));
        // This one is two letters in lower case, and three bytes against two.
        assert_eq!(found("İzgi", "i̇z"), Some(0..3));
        assert_eq!(found("Extrude", ""), None);
        assert_eq!(found("Extrude", "extruded"), None);
        assert_eq!(found("", "a"), None);
    }
}
