//! A dropdown with a search over its list.
use super::dropdown::{drop_box, keep_escape};
use crate::{container, dimension, form, icons, label, settings_search};
use egui::{ComboBox, IdSalt, PopupCloseBehavior, Rect, Role, ScrollArea, TextEdit, Ui};
use torno_theme::Tokens;
use torno_ui_registry::publish_handle;
use torno_ui_text::tr_label;

/// A choice: what it is, what it says and the handle tests and scripts know it by.
pub struct SearchOption<'a> {
    pub value: &'a str,
    pub label: &'a str,
    pub handle: Option<&'a str>,
}

/// What a searchable list has besides its choices.
#[derive(Default)]
struct Extras<'a> {
    /// The only entry, which takes the text typed as the value.
    custom: Option<&'a str>,
    /// Under the choices while more are on their way.
    pending: Option<&'a str>,
}

/// A dropdown with a search. With `custom` it has that entry alone, which takes what was typed;
/// `pending` says that more choices are on their way. Returns the value chosen.
pub fn searchable_dropdown(
    ui: &mut Ui,
    id: &str,
    current: &str,
    filter: &mut String,
    options: &[SearchOption<'_>],
    custom: Option<&str>,
    pending: Option<&str>,
) -> Option<String> {
    let width = dimension(ui.available_width());
    let combo = drop_box(ComboBox::from_id_salt(id), width).selected_text(current);
    show(ui, id, combo, current, filter, options, &Extras { custom, pending })
}

/// [`searchable_dropdown`] behind an icon alone.
pub fn searchable_icon_dropdown(ui: &mut Ui, icon: &'static str, label: &str, filter: &mut String, options: &[SearchOption<'_>]) -> Option<String> {
    let id = "icon_search_menu";
    let t = Tokens::get();
    let paint = move |ui: &Ui, rect: Rect, _: &egui::style::WidgetVisuals, _: bool| {
        icons::paint_ink(ui.painter(), rect.shrink(t.space_2), icon, t.form_dim);
    };
    let combo = drop_box(ComboBox::from_id_salt(id), t.control_height).icon(paint).selected_text("");
    show(ui, id, combo, label, filter, options, &Extras::default())
}

fn show(
    ui: &mut Ui,
    id: &str,
    combo: ComboBox,
    current: &str,
    filter: &mut String,
    options: &[SearchOption<'_>],
    extras: &Extras<'_>,
) -> Option<String> {
    settings_search::note_current(ui, current);
    let row = label(ui).to_owned();
    let mut chosen = None;
    let list = |ui: &mut Ui| {
        search(ui, id, &row, filter);
        chosen = match extras.custom {
            Some(custom) => {
                let entry = ui.selectable_label(false, custom);
                publish_handle(&format!("dialog:{row} file"), entry.rect.center());
                entry.clicked().then(|| filter.trim().to_owned())
            }
            None => matches(ui, id, current, filter, options, extras.pending),
        };
        if chosen.is_some() {
            ui.close();
        }
    };
    let widget = ui.make_persistent_id(IdSalt::new(id));
    let shown = container::show_combo(ui, widget, combo.close_behavior(PopupCloseBehavior::CloseOnClickOutside), list);
    if shown.inner.is_some() {
        keep_escape(ui, &shown.response);
    }
    form::publish(ui, &shown.response, Role::ComboBox);
    chosen
}

fn search(ui: &mut Ui, id: &str, row: &str, filter: &mut String) {
    let field = super::text_input(TextEdit::singleline(filter)).id_salt(format!("{id}_search"));
    let field = ui.add(field.hint_text(tr_label("Search")).desired_width(f32::INFINITY));
    // Or the search of the preferences would take what is typed.
    if field.has_focus() {
        settings_search::note_key_sink(ui.ctx());
    }
    publish_handle(&format!("dialog:{row} search"), field.rect.center());
}

/// The choices with the text of `filter` in them. Returns the value of the one clicked.
fn matches(ui: &mut Ui, id: &str, current: &str, filter: &str, options: &[SearchOption<'_>], pending: Option<&str>) -> Option<String> {
    // Always as high, or the list would move away from the pointer as it is typed in.
    let height = Tokens::get().space_24 * 10.0;
    let sought = filter.to_lowercase();
    let area = ScrollArea::vertical().id_salt(format!("{id}_list")).auto_shrink([false, false]);
    let entries = |ui: &mut Ui| {
        let mut chosen = None;
        for option in options.iter().filter(|option| option.label.to_lowercase().contains(&sought)) {
            let entry = ui.selectable_label(option.label == current, option.label);
            if let Some(handle) = option.handle {
                publish_handle(handle, entry.rect.center());
            }
            if entry.clicked() {
                chosen = Some(option.value.to_owned());
            }
        }
        if let Some(pending) = pending {
            ui.label(pending);
        }
        chosen
    };
    area.min_scrolled_height(height).max_height(height).show(ui, entries).inner
}
