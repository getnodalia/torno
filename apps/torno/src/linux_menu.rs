//! The Linux desktop's global menu: Torno's menus (`native_menu::menu_bar`, the same entries and
//! ids as the macOS menu bar) exported over D-Bus as a `com.canonical.dbusmenu` object and
//! registered with the desktop's `com.canonical.AppMenu.Registrar`, so a top bar that shows the
//! focused app's menus (Nodalix's) shows Torno's. The title bar's own File menu stays in the
//! window either way: the global menu only adds to it.
//!
//! A window on Wayland has no global id, so the registration names this process instead, and only
//! a registrar that pairs a menu with its window by process can show it: Nodalix's, whose process
//! also owns `space.unmade.GlobalMenu`. With any other registrar, or none, nothing is registered.
//!
//! The rows are rebuilt on the main thread when an entry turns on or off or the recent designs
//! change; the desktop is told with `LayoutUpdated`. A click is queued for the main thread, which
//! runs it as the macOS menu bar's entries run (`native_menu::run_chosen`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::Value as Json;
use torno_ui_egui::{SolveApp, ui_kit::Item, window_chrome::native_menu::MenuBar};
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedValue, StructureBuilder, Value};

use crate::native_menu::{self, RECENT_COUNT};

const REGISTRAR: &str = "com.canonical.AppMenu.Registrar";
const REGISTRAR_PATH: &str = "/com/canonical/AppMenu/Registrar";
const NODALIX_MENU: &str = "space.unmade.GlobalMenu";
const MENU_PATH: &str = "/com/getnodalia/GlobalMenu";
const DBUSMENU: &str = "com.canonical.dbusmenu";

/// What a chosen entry runs: the entry's id and parameters, as `native_menu::entry_of` reads them.
type Target = (String, Option<Json>);

/// One row of the exported menu.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    Item { label: String, enabled: bool, shortcut: Vec<String>, target: Target },
    Separator,
    Submenu { label: String, children: Vec<i32> },
}

/// The menus as the desktop reads them: rows by id (0 is the root, whose children are the
/// top-level menus), and the items chosen since the app last looked.
#[derive(Default)]
struct Shared {
    rows: HashMap<i32, Row>,
    root: Vec<i32>,
    chosen: Vec<Target>,
    /// Bumped with every rebuilt layout, the revision `LayoutUpdated` reports.
    revision: u32,
}

/// The menus of `bar` as top-level entries: the app's own menu (its entries, then Quit) first.
fn top_level(bar: &MenuBar) -> Vec<Item> {
    let mut app = Item::action("menu.app", &bar.title, "");
    app.children = bar.app.clone();
    app.children.push(Item::sep());
    app.children.push(bar.quit.clone());
    std::iter::once(app).chain(bar.menus.iter().cloned()).collect()
}

impl Shared {
    /// Number the rows of `menus` depth first, from 1. `enabled` says whether a leaf entry is on.
    fn of(menus: &[Item], enabled: &dyn Fn(&Item) -> bool) -> Shared {
        let (mut rows, mut next) = (HashMap::new(), 1i32);
        let root = menus.iter().map(|menu| Self::add(menu, enabled, &mut rows, &mut next)).collect();
        Shared { rows, root, chosen: Vec::new(), revision: 1 }
    }

    fn add(item: &Item, enabled: &dyn Fn(&Item) -> bool, rows: &mut HashMap<i32, Row>, next: &mut i32) -> i32 {
        let id = *next;
        *next = next.saturating_add(1);
        let row = if item.id == "-" {
            Row::Separator
        } else if item.children.is_empty() {
            Row::Item {
                label: item.label.clone(),
                enabled: enabled(item),
                shortcut: shortcut_keys(&item.shortcut),
                target: (item.id.clone(), item.params.clone()),
            }
        } else {
            let children = item.children.iter().map(|child| Self::add(child, enabled, rows, next)).collect();
            Row::Submenu { label: item.label.clone(), children }
        };
        rows.insert(id, row);
        id
    }

    fn children(&self, id: i32) -> &[i32] {
        match self.rows.get(&id) {
            _ if id == 0 => &self.root,
            Some(Row::Submenu { children, .. }) => children,
            _ => &[],
        }
    }

    /// `id`'s dbusmenu properties.
    fn properties(&self, id: i32) -> HashMap<String, OwnedValue> {
        let mut p = HashMap::new();
        let mut put = |k: &str, v: Value<'_>| {
            if let Ok(v) = v.try_to_owned() {
                p.insert(k.to_string(), v);
            }
        };
        match self.rows.get(&id) {
            None if id == 0 => put("children-display", Value::from("submenu")),
            None => {}
            Some(Row::Separator) => put("type", Value::from("separator")),
            Some(Row::Submenu { label, .. }) => {
                put("label", Value::from(mnemonic_free(label)));
                put("children-display", Value::from("submenu"));
            }
            Some(Row::Item { label, enabled, shortcut, .. }) => {
                put("label", Value::from(mnemonic_free(label)));
                put("enabled", Value::from(*enabled));
                if !shortcut.is_empty() {
                    put("shortcut", Value::from(vec![shortcut.clone()]));
                }
            }
        }
        p
    }

    /// `id` and `depth` levels of its children (`-1`: all), the reply to `GetLayout`.
    fn layout_item(&self, id: i32, depth: i32) -> LayoutItem {
        let children = if depth == 0 {
            Vec::new()
        } else {
            self.children(id).iter().filter_map(|&c| self.layout(c, depth.saturating_sub(1)).try_to_owned().ok()).collect()
        };
        LayoutItem { id, properties: self.properties(id), children }
    }

    /// [`Shared::layout_item`] as a variant's value: how dbusmenu nests the children.
    fn layout(&self, id: i32, depth: i32) -> Value<'static> {
        let children: Vec<Value<'static>> =
            if depth == 0 { Vec::new() } else { self.children(id).iter().map(|&c| self.layout(c, depth.saturating_sub(1))).collect() };
        let children = zbus::zvariant::Array::from(children);
        let built = StructureBuilder::new().add_field(id).add_field(self.properties(id)).append_field(Value::Array(children)).build();
        built.map(Value::Structure).unwrap_or_else(|_| Value::from(0))
    }

    /// The rows without their numbers' history: what changes when the menu needs a new layout.
    fn same_menu(&self, other: &Shared) -> bool {
        self.root == other.root && self.rows == other.rows
    }
}

/// A label with its underscores doubled: dbusmenu reads a single one as a mnemonic.
fn mnemonic_free(label: &str) -> String {
    label.replace('_', "__")
}

/// The keys of a macOS-style accelerator (`Cmd+Shift+S`) as dbusmenu names them
/// (`["Control", "Shift", "S"]`); empty for none.
fn shortcut_keys(shortcut: &str) -> Vec<String> {
    if shortcut.is_empty() {
        return Vec::new();
    }
    shortcut
        .split('+')
        .map(|part| match part {
            "Cmd" => "Control".to_string(),
            other => other.to_string(),
        })
        .collect()
}

/// One item of the menu tree as dbusmenu sends it: `(ia{sv}av)`, each child a variant holding the
/// same structure.
#[derive(Debug, serde::Serialize, zbus::zvariant::Type)]
struct LayoutItem {
    id: i32,
    properties: HashMap<String, OwnedValue>,
    children: Vec<OwnedValue>,
}

/// The `com.canonical.dbusmenu` object.
struct MenuObject {
    shared: Arc<Mutex<Shared>>,
    ctx: egui::Context,
}

impl MenuObject {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn chosen(&self, id: i32, kind: &str) {
        if kind != "clicked" {
            return;
        }
        let mut s = self.lock();
        let target = match s.rows.get(&id) {
            Some(Row::Item { enabled: true, target, .. }) => target.clone(),
            _ => return,
        };
        s.chosen.push(target);
        drop(s);
        self.ctx.request_repaint();
    }
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl MenuObject {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }
    #[zbus(property)]
    fn text_direction(&self) -> String {
        "ltr".into()
    }
    #[zbus(property)]
    fn status(&self) -> String {
        "normal".into()
    }
    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }

    fn get_layout(&self, parent_id: i32, recursion_depth: i32, _property_names: Vec<String>) -> (u32, LayoutItem) {
        let s = self.lock();
        (s.revision, s.layout_item(parent_id, recursion_depth))
    }

    fn get_group_properties(&self, ids: Vec<i32>, _property_names: Vec<String>) -> Vec<(i32, HashMap<String, OwnedValue>)> {
        let s = self.lock();
        // An empty list asks for every item (the dbusmenu contract).
        let ids = if ids.is_empty() { s.rows.keys().copied().collect() } else { ids };
        ids.into_iter().filter(|id| s.rows.contains_key(id)).map(|id| (id, s.properties(id))).collect()
    }

    fn get_property(&self, id: i32, name: String) -> OwnedValue {
        self.lock().properties(id).remove(&name).unwrap_or_else(|| OwnedValue::from(0i32))
    }

    fn event(&self, id: i32, event_id: String, _data: OwnedValue, _timestamp: u32) {
        self.chosen(id, &event_id);
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
        for (id, kind, _, _) in events {
            self.chosen(id, &kind);
        }
        Vec::new()
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn about_to_show_group(&self, ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        let s = self.lock();
        let unknown = ids.into_iter().filter(|id| *id != 0 && !s.rows.contains_key(id)).collect();
        (Vec::new(), unknown)
    }
}

/// The exported menu, kept alive with its connection.
pub struct GlobalMenu {
    conn: Connection,
    shared: Arc<Mutex<Shared>>,
}

impl GlobalMenu {
    /// The entries chosen in the desktop's top bar since the last call.
    pub fn take(&self) -> Vec<Target> {
        std::mem::take(&mut self.shared.lock().unwrap_or_else(PoisonError::into_inner).chosen)
    }

    /// Rebuild the rows from the app's state, and tell the desktop when they differ: an entry
    /// turned on or off, or the recent designs changed. Cheap enough to run every frame.
    pub fn refresh(&mut self, app: &SolveApp, ctx: &egui::Context) {
        let recent: Vec<String> = app.home.recent.iter().take(RECENT_COUNT).cloned().collect();
        let focus = ctx.egui_wants_keyboard_input();
        let menus = top_level(&native_menu::menu_bar(app, &recent));
        let fresh = Shared::of(&menus, &|item| native_menu::entry_enabled(app, focus, &item.id, item.params.as_ref()));
        let mut s = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        if s.same_menu(&fresh) {
            return;
        }
        let revision = s.revision.saturating_add(1);
        s.rows = fresh.rows;
        s.root = fresh.root;
        s.revision = revision;
        drop(s);
        let path = zbus::zvariant::ObjectPath::from_static_str_unchecked(MENU_PATH);
        if let Err(error) = self.conn.emit_signal(None::<&str>, path, DBUSMENU, "LayoutUpdated", &(revision, 0i32)) {
            log::warn!("global menu: couldn't announce the new layout ({error})");
        }
    }
}

/// Whether the registrar on the bus is Nodalix's, the one registrar that finds a Wayland
/// window's menu by its process.
fn nodalix_registrar(conn: &Connection) -> bool {
    let Ok(dbus) = zbus::blocking::fdo::DBusProxy::new(conn) else {
        return false;
    };
    let owner = |name: &str| zbus::names::BusName::try_from(name).ok().and_then(|n| dbus.get_name_owner(n).ok()).map(|o| o.to_string());
    matches!((owner(REGISTRAR), owner(NODALIX_MENU)), (Some(r), Some(n)) if r == n)
}

/// Hand the menu to the registrar, when it is Nodalix's.
fn register(conn: &Connection) {
    let path = zbus::zvariant::ObjectPath::from_static_str_unchecked(MENU_PATH);
    let accepted = nodalix_registrar(conn)
        && conn.call_method(Some(REGISTRAR), REGISTRAR_PATH, Some(REGISTRAR), "RegisterWindow", &(std::process::id(), path)).is_ok();
    log::info!("global menu: {}", if accepted { "shown in the desktop's top bar" } else { "no Nodalix top bar to show it" });
}

/// Export the menus and register them with the desktop's registrar, now and whenever a registrar
/// appears. `None` off Wayland, or without a session bus.
pub fn install(app: &SolveApp, ctx: &egui::Context, wayland: bool) -> Option<GlobalMenu> {
    if !wayland {
        return None;
    }
    let recent: Vec<String> = app.home.recent.iter().take(RECENT_COUNT).cloned().collect();
    let focus = ctx.egui_wants_keyboard_input();
    let menus = top_level(&native_menu::menu_bar(app, &recent));
    let shared = Arc::new(Mutex::new(Shared::of(&menus, &|item| native_menu::entry_enabled(app, focus, &item.id, item.params.as_ref()))));
    let object = MenuObject { shared: shared.clone(), ctx: ctx.clone() };
    let conn = match zbus::blocking::connection::Builder::session().and_then(|b| b.serve_at(MENU_PATH, object)).and_then(|b| b.build()) {
        Ok(conn) => conn,
        Err(error) => {
            log::info!("global menu: no session bus ({error})");
            return None;
        }
    };
    register(&conn);
    // The registrar may start after Torno, or restart with the shell: register whenever it appears.
    let watch = conn.clone();
    let spawned = std::thread::Builder::new().name("global-menu".into()).spawn(move || {
        let Ok(dbus) = zbus::blocking::fdo::DBusProxy::new(&watch) else {
            return;
        };
        let Ok(changes) = dbus.receive_name_owner_changed() else {
            return;
        };
        for change in changes {
            let Ok(args) = change.args() else { continue };
            if (args.name().as_str() == REGISTRAR || args.name().as_str() == NODALIX_MENU) && args.new_owner().is_some() {
                register(&watch);
            }
        }
    });
    if let Err(error) = spawned {
        log::warn!("global menu: couldn't watch the registrar ({error})");
    }
    Some(GlobalMenu { conn, shared })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn bar() -> MenuBar {
        let save = Item::action("ui.file.save", "Save", "").key("Cmd+S");
        let mut open = Item::action("ui.file.open", "Open", "");
        open.enabled = true;
        let mut file = Item::action("menu.file", "File", "");
        file.children = vec![open, Item::sep(), save, {
            let mut recent = Item::action("menu.file.recent", "Open Recent", "");
            recent.children = vec![Item::action("ui.file.open_recent", "/a/b.sc", "").with(json!({ "path": "/a/b.sc" }))];
            recent
        }];
        MenuBar {
            title: "Torno".into(),
            version: "0".into(),
            app: vec![Item::action("ui.prefs", "Preferences\u{2026}", "").with(json!({ "open": "General" }))],
            quit: Item::action("app.quit", "Quit Torno", "").key("Cmd+Q"),
            menus: vec![file],
        }
    }

    fn shared(on: impl Fn(&Item) -> bool) -> Shared {
        Shared::of(&top_level(&bar()), &on)
    }

    fn text(p: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
        p.get(key).and_then(|v| <&str>::try_from(v).ok()).map(str::to_string)
    }

    #[test]
    fn rows_are_numbered_depth_first_with_the_app_menu_first() {
        let s = shared(|_| true);
        assert_eq!(s.root.len(), 2, "the app menu and File");
        let app = s.root[0];
        assert!(matches!(s.rows.get(&app), Some(Row::Submenu { label, .. }) if label == "Torno"));
        assert_eq!(s.children(app).len(), 3, "Preferences, a separator, Quit");
        assert_eq!(text(&s.properties(s.children(app)[1]), "type").as_deref(), Some("separator"));
        assert_eq!(text(&s.properties(s.children(app)[0]), "label").as_deref(), Some("Preferences\u{2026}"));
        // Open Recent is a submenu whose entry carries its path.
        let file = s.root[1];
        let recent = s.children(file)[3];
        assert!(matches!(s.rows.get(&recent), Some(Row::Submenu { .. })));
        assert!(matches!(
            s.rows.get(&s.children(recent)[0]),
            Some(Row::Item { target, .. }) if target.1 == Some(json!({ "path": "/a/b.sc" }))
        ));
        use zbus::zvariant::Type as _;
        assert_eq!(LayoutItem::SIGNATURE.to_string(), "(ia{sv}av)");
        assert_eq!(s.layout_item(0, -1).children.len(), s.root.len());
        assert!(s.layout_item(0, 0).children.is_empty());
        assert_eq!(mnemonic_free("A_B"), "A__B");
    }

    #[test]
    fn shortcuts_name_control_for_command() {
        assert_eq!(shortcut_keys("Cmd+Shift+S"), ["Control", "Shift", "S"]);
        assert_eq!(shortcut_keys("Cmd+,"), ["Control", ","]);
        assert!(shortcut_keys("").is_empty());
        let s = shared(|_| true);
        let quit = *s.children(s.root[0]).last().unwrap_or(&0);
        assert!(s.properties(quit).contains_key("shortcut"));
    }

    #[test]
    fn a_click_queues_its_entry_and_other_events_nothing() {
        let shared = Arc::new(Mutex::new(shared(|item| item.id != "ui.file.save")));
        let object = MenuObject { shared: shared.clone(), ctx: egui::Context::default() };
        let (prefs, save, file) = {
            let s = shared.lock().unwrap_or_else(PoisonError::into_inner);
            (s.children(s.root[0])[0], s.children(s.root[1])[2], s.root[1])
        };
        object.chosen(prefs, "clicked");
        object.chosen(prefs, "hovered");
        object.chosen(file, "clicked");
        object.chosen(save, "clicked");
        let taken = std::mem::take(&mut shared.lock().unwrap_or_else(PoisonError::into_inner).chosen);
        assert_eq!(taken, vec![("ui.prefs".to_string(), Some(json!({ "open": "General" })))], "only Preferences, once; Save is off");
    }

    #[test]
    fn a_change_of_state_is_a_different_menu() {
        let on = shared(|_| true);
        assert!(on.same_menu(&shared(|_| true)));
        assert!(!on.same_menu(&shared(|item| item.id != "ui.file.save")));
    }
}
