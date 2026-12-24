//! Menus and lists that open from a widget.
use super::{Container, Ground};
use egui::{
    ComboBox, Frame, Id, InnerResponse, LayerId, Order, Popup, PopupAnchor, PopupCloseBehavior, Pos2, RectAlign, Response, SetOpenCommand, Ui,
    UiKind, Vec2,
};

/// An egui popup, with blur behind it.
pub struct BackingPopup<'a>(Popup<'a>);

/// Settings that go to egui's popup as they are.
macro_rules! settings {
    ($($name:ident($($value:ident: $type:ty)?);)*) => {
        $(pub fn $name(self $(, $value: $type)?) -> Self {
            Self(self.0.$name($($value)?))
        })*
    };
}

impl<'a> BackingPopup<'a> {
    settings! {
        open(open: bool);
        open_bool(open: &'a mut bool);
        open_memory(change: impl Into<Option<SetOpenCommand>>);
        close_behavior(when: PopupCloseBehavior);
        at_position(at: Pos2);
        at_pointer_fixed();
        anchor(anchor: impl Into<PopupAnchor>);
        align(align: RectAlign);
        align_alternatives(others: &'a [RectAlign]);
        gap(gap: f32);
        width(width: f32);
        frame(frame: Frame);
    }

    pub fn get_id(&self) -> Id {
        self.0.get_id()
    }

    pub fn is_open(&self) -> bool {
        self.0.is_open()
    }

    pub fn get_expected_size(&self) -> Option<Vec2> {
        self.0.get_expected_size()
    }

    pub fn show<R>(self, body: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
        if !self.is_open() {
            // egui still has to be told, to close it.
            return self.0.show(body);
        }
        let ground = Ground::on_layer(self.0.ctx(), LayerId::new(Order::Foreground, self.get_id()));
        self.0.show(|ui| ground.under(ui, body))
    }
}

impl Container {
    /// The menu a click on `response` opens.
    pub fn menu<'a>(self, response: &Response) -> BackingPopup<'a> {
        BackingPopup(Popup::menu(response))
    }

    /// The menu a right click on `response` opens.
    pub fn context_menu<'a>(self, response: &Response) -> BackingPopup<'a> {
        BackingPopup(Popup::context_menu(response))
    }

    /// The rows of a submenu, already open in the popup `id`.
    pub(crate) fn submenu_rows<R>(ctx: &egui::Context, id: Id, rows: impl FnOnce(&mut Ui) -> R) -> impl FnOnce(&mut Ui) -> R {
        let ground = Ground::on_layer(ctx, LayerId::new(Order::Foreground, id));
        move |ui| ground.under(ui, rows)
    }
}

/// egui's combo box as it is, `widget` being its id, with blur behind its list.
pub(crate) fn show_combo<R>(ui: &mut Ui, widget: Id, combo: ComboBox, body: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
    let list = widget.with("popup");
    let ground = ComboBox::is_open(ui.ctx(), widget).then(|| Ground::on_layer(ui.ctx(), LayerId::new(Order::Foreground, list)));
    let Some(ground) = ground.filter(Ground::is_kept) else { return combo.show_ui(ui, body) };
    let mut surface = None;
    let shown = combo.show_ui(ui, |ui| {
        // The rows are in a scroll area, and the surface is what that is in.
        let scroll = ui.stack().iter().find(|node| node.kind() == Some(UiKind::ScrollArea));
        if let Some(popup) = scroll.and_then(|node| node.parent.as_ref()) {
            let mut whole = ui.painter().clone();
            whole.set_clip_rect(ui.ctx().content_rect());
            surface = Some((whole, *popup.frame()));
        }
        body(ui)
    });
    if let (Some((painter, frame)), Some(popup)) = (surface, ui.ctx().read_response(list)) {
        ground.fill(&painter, frame, popup.rect - frame.total_margin());
    }
    shown
}
