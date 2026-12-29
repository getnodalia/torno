// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cross-platform native menu-bar layout table and macOS `muda` menu bridge.

use std::collections::HashMap;

use serde_json::Value;
use torno_ui_kit::Item;

/// Canonical menu ID of the top-level Window menu.
pub const WINDOW: &str = "menu.window";
/// Canonical menu ID of the top-level application menu.
pub const APP: &str = "menu.app";

/// Application-owned menu-bar description consumed by macOS and Linux desktop hosts.
#[derive(Clone, Debug)]
pub struct MenuBar {
    pub title: String,
    pub version: String,
    pub app: Vec<Item>,
    pub quit: Item,
    pub menus: Vec<Item>,
}

/// Platform-predefined system menu item.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum System {
    About,
    Services,
    Hide,
    HideOthers,
    ShowAll,
    Minimize,
    Zoom,
    FullScreen,
    BringAllToFront,
}

/// Flattened menu-bar node emitted by [`MenuTable`].
#[derive(Debug)]
pub enum Row<'a> {
    Separator,
    Heading(&'a str),
    Entry { key: String, item: &'a Item },
    Submenu { item: &'a Item, rows: Vec<Row<'a>> },
    System(System),
}

/// Top-level menu emitted by [`MenuTable::layout`].
#[derive(Debug)]
pub struct Menu<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub enabled: bool,
    pub rows: Vec<Row<'a>>,
}

#[derive(Debug)]
struct EntryMeta {
    id: String,
    params: Option<Value>,
    within: Vec<String>,
}

/// Stateful key-allocation and submenu-ancestry table for native menu bars.
#[derive(Debug, Default)]
pub struct MenuTable {
    next_key: u64,
    entries: HashMap<String, EntryMeta>,
    submenus: HashMap<String, Vec<String>>,
}

impl MenuTable {
    fn alloc_key(&mut self) -> String {
        self.next_key += 1;
        format!("menu-{}", self.next_key)
    }

    fn build_rows<'a>(&mut self, items: &'a [Item], within: &[String]) -> Vec<Row<'a>> {
        let mut rows = Vec::with_capacity(items.len());
        for item in items {
            if item.is_sep() {
                rows.push(Row::Separator);
            } else if item.is_heading() {
                rows.push(Row::Heading(&item.label));
            } else if !item.children.is_empty() || item.id.starts_with("menu.") {
                self.submenus.insert(item.id.clone(), within.to_vec());
                let mut child_within = within.to_vec();
                child_within.push(item.id.clone());
                let child_rows = self.build_rows(&item.children, &child_within);
                rows.push(Row::Submenu { item, rows: child_rows });
            } else {
                let key = self.alloc_key();
                self.entries.insert(key.clone(), EntryMeta { id: item.id.clone(), params: item.params.clone(), within: within.to_vec() });
                rows.push(Row::Entry { key, item });
            }
        }
        rows
    }

    /// Lays out the full menu bar (system app menu followed by host menus) and registers all entries.
    pub fn layout<'a>(&mut self, bar: &'a MenuBar) -> Vec<Menu<'a>> {
        let app_scope = vec![APP.to_owned()];
        let mut app_rows = vec![Row::System(System::About), Row::Separator];
        app_rows.extend(self.build_rows(&bar.app, &app_scope));
        app_rows.extend([
            Row::Separator,
            Row::System(System::Services),
            Row::Separator,
            Row::System(System::Hide),
            Row::System(System::HideOthers),
            Row::System(System::ShowAll),
            Row::Separator,
        ]);
        app_rows.extend(self.build_rows(std::slice::from_ref(&bar.quit), &app_scope));

        let mut menus = Vec::with_capacity(bar.menus.len() + 1);
        menus.push(Menu { id: APP, label: &bar.title, enabled: true, rows: app_rows });

        for top in &bar.menus {
            let scope = vec![top.id.clone()];
            let mut rows = self.build_rows(&top.children, &scope);
            if top.id == WINDOW {
                rows.extend([
                    Row::Separator,
                    Row::System(System::Minimize),
                    Row::System(System::Zoom),
                    Row::System(System::FullScreen),
                    Row::Separator,
                    Row::System(System::BringAllToFront),
                ]);
            }
            menus.push(Menu { id: &top.id, label: &top.label, enabled: top.enabled, rows });
        }

        menus
    }

    /// Replaces all items inside nested submenu `id`, pruning stale descendant keys and submenus.
    pub fn replace<'a>(&mut self, id: &str, children: &'a [Item]) -> Result<Vec<Row<'a>>, String> {
        let Some(outer) = self.submenus.get(id).cloned() else {
            return Err(format!("no submenu `{id}` in the menu bar"));
        };
        self.entries.retain(|_, meta| !meta.within.iter().any(|ancestor| ancestor == id));
        self.submenus.retain(|_, ancestors| !ancestors.iter().any(|ancestor| ancestor == id));

        let mut scope = outer;
        scope.push(id.to_owned());
        Ok(self.build_rows(children, &scope))
    }

    /// Resolves a generated menu entry key back to `(command_id, params)`.
    pub fn find(&self, key: &str) -> Option<(&str, Option<&Value>)> {
        self.entries.get(key).map(|meta| (meta.id.as_str(), meta.params.as_ref()))
    }

    /// Iterates all currently registered leaf entries as `(key, command_id, params)`.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str, Option<&Value>)> {
        self.entries.iter().map(|(key, meta)| (key.as_str(), meta.id.as_str(), meta.params.as_ref()))
    }

    /// Returns the ancestor menu ID chain of nested submenu `id`, outermost first.
    pub fn within(&self, id: &str) -> Option<&[String]> {
        self.submenus.get(id).map(Vec::as_slice)
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::collections::HashMap;
    use std::sync::mpsc::{Receiver, sync_channel};

    use egui::Context;
    use muda::accelerator::Accelerator;
    use muda::{AboutMetadata, Menu as MudaMenu, MenuEvent, MenuItem as MudaItem, PredefinedMenuItem, Submenu as MudaSubmenu};
    use serde_json::Value;
    use torno_ui_kit::Item;

    use super::{MenuBar, MenuTable, Row, System};

    const EVENT_CAPACITY: usize = 64;

    /// macOS NSApp native menu bar backed by `muda`.
    pub struct NativeMenu {
        menu: MudaMenu,
        table: MenuTable,
        items: HashMap<String, MudaItem>,
        submenus: HashMap<String, MudaSubmenu>,
        title: String,
        version: String,
        receiver: Receiver<MenuEvent>,
    }

    impl NativeMenu {
        /// Builds and installs the application menu bar on NSApp.
        pub fn new(bar: &MenuBar, ctx: &Context) -> Result<Self, String> {
            let mut table = MenuTable::default();
            let layout = table.layout(bar);
            let menu = MudaMenu::new();
            let mut items = HashMap::new();
            let mut submenus = HashMap::new();

            for top in &layout {
                let native = MudaSubmenu::new(top.label, top.enabled);
                append_rows(&native, &top.rows, &bar.title, &bar.version, &mut items, &mut submenus)?;
                menu.append(&native).map_err(|e| e.to_string())?;
            }

            let (sender, receiver) = sync_channel(EVENT_CAPACITY);
            let wakeup = ctx.clone();
            MenuEvent::set_event_handler(Some(move |event| {
                let _ = sender.try_send(event);
                wakeup.request_repaint();
            }));
            menu.init_for_nsapp();

            Ok(Self { menu, table, items, submenus, title: bar.title.clone(), version: bar.version.clone(), receiver })
        }

        /// Drains up to 64 queued menu activations and resolves them via the live table.
        pub fn events(&mut self) -> Vec<(String, Option<Value>)> {
            self.receiver
                .try_iter()
                .take(EVENT_CAPACITY)
                .filter_map(|event| {
                    let (id, params) = self.table.find(event.id.as_ref())?;
                    Some((id.to_owned(), params.cloned()))
                })
                .collect()
        }

        /// Synchronizes enabled state of every registered native item against `enabled`.
        pub fn update(&self, enabled: impl Fn(&str, Option<&Value>) -> bool) {
            for (key, id, params) in self.table.entries() {
                if let Some(item) = self.items.get(key) {
                    let wanted = enabled(id, params);
                    if item.is_enabled() != wanted {
                        item.set_enabled(wanted);
                    }
                }
            }
        }

        /// Replaces the live native contents of nested submenu `id`.
        pub fn replace(&mut self, id: &str, children: &[Item]) -> Result<(), String> {
            let Some(submenu) = self.submenus.get(id).cloned() else {
                return Err(format!("no submenu `{id}` in the menu bar"));
            };
            let rows = self.table.replace(id, children)?;
            self.items.retain(|key, _| self.table.find(key).is_some());
            self.submenus.retain(|sid, _| sid == id || self.table.within(sid).is_some());

            while submenu.remove_at(0).is_some() {}
            append_rows(&submenu, &rows, &self.title, &self.version, &mut self.items, &mut self.submenus)
        }
    }

    impl Drop for NativeMenu {
        fn drop(&mut self) {
            MenuEvent::set_event_handler(None::<fn(MenuEvent)>);
            self.menu.remove_for_nsapp();
        }
    }

    fn append_rows(
        parent: &MudaSubmenu,
        rows: &[Row<'_>],
        title: &str,
        version: &str,
        items: &mut HashMap<String, MudaItem>,
        submenus: &mut HashMap<String, MudaSubmenu>,
    ) -> Result<(), String> {
        for row in rows {
            match row {
                Row::Separator => {
                    parent.append(&PredefinedMenuItem::separator()).map_err(|e| e.to_string())?;
                }
                Row::Heading(label) => {
                    let heading = MudaItem::new(label, false, None);
                    parent.append(&heading).map_err(|e| e.to_string())?;
                }
                Row::System(sys) => {
                    let predefined = match sys {
                        System::About => PredefinedMenuItem::about(
                            Some(&format!("About {title}")),
                            Some(AboutMetadata { name: Some(title.to_owned()), version: Some(version.to_owned()), ..Default::default() }),
                        ),
                        System::Services => PredefinedMenuItem::services(None),
                        System::Hide => PredefinedMenuItem::hide(Some(&format!("Hide {title}"))),
                        System::HideOthers => PredefinedMenuItem::hide_others(None),
                        System::ShowAll => PredefinedMenuItem::show_all(None),
                        System::Minimize => PredefinedMenuItem::minimize(None),
                        System::Zoom => PredefinedMenuItem::maximize(None),
                        System::FullScreen => PredefinedMenuItem::fullscreen(None),
                        System::BringAllToFront => PredefinedMenuItem::bring_all_to_front(None),
                    };
                    parent.append(&predefined).map_err(|e| e.to_string())?;
                }
                Row::Entry { key, item } => {
                    let trimmed = item.shortcut.trim();
                    let accelerator = if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.parse::<Accelerator>().map_err(|e| format!("menu entry `{}`: shortcut `{trimmed}`: {e}", item.id))?)
                    };
                    let native = MudaItem::with_id(key.as_str(), &item.label, item.enabled, accelerator);
                    parent.append(&native).map_err(|e| e.to_string())?;
                    items.insert(key.clone(), native);
                }
                Row::Submenu { item, rows: children } => {
                    let sub = MudaSubmenu::new(&item.label, item.enabled);
                    append_rows(&sub, children, title, version, items, submenus)?;
                    parent.append(&sub).map_err(|e| e.to_string())?;
                    submenus.insert(item.id.clone(), sub);
                }
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
pub use macos::NativeMenu;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_bar() -> MenuBar {
        let mut recent = Item::action("menu.file.recent", "Open Recent", "");
        let mut open_box = Item::action("file.open_recent", "Box.torno", "");
        open_box.params = Some(json!({"path": "/tmp/box.torno"}));
        recent.children = vec![open_box, Item::sep(), Item::action("file.clear_recent", "Clear", "")];
        let mut file = Item::action("menu.file", "File", "");
        file.children = vec![Item::action("file.new", "New", ""), recent];
        let mut window = Item::action(WINDOW, "Window", "");
        window.enabled = false;
        window.children = vec![Item::action("window.next", "Next Tab", "")];
        MenuBar {
            title: "Torno".into(),
            version: "0.8.0".into(),
            app: vec![Item::action("app.prefs", "Settings…", "")],
            quit: Item::action("app.quit", "Quit", ""),
            menus: vec![file, window],
        }
    }

    fn row_tag(row: &Row<'_>) -> String {
        match row {
            Row::Separator => "-".into(),
            Row::Heading(h) => format!("heading:{h}"),
            Row::Entry { item, .. } => item.id.clone(),
            Row::Submenu { item, .. } => item.id.clone(),
            Row::System(sys) => format!("{sys:?}"),
        }
    }

    #[test]
    fn the_bar_follows_the_system_layout() {
        let bar = sample_bar();
        let mut table = MenuTable::default();
        let menus = table.layout(&bar);
        let headers: Vec<_> = menus.iter().map(|m| (m.id, m.label, m.enabled)).collect();
        assert_eq!(headers, [(APP, "Torno", true), ("menu.file", "File", true), (WINDOW, "Window", false)]);

        let app_tags: Vec<_> = menus[0].rows.iter().map(row_tag).collect();
        assert_eq!(app_tags, ["About", "-", "app.prefs", "-", "Services", "-", "Hide", "HideOthers", "ShowAll", "-", "app.quit"]);

        let win_tags: Vec<_> = menus[2].rows.iter().map(row_tag).collect();
        assert_eq!(win_tags, ["window.next", "-", "Minimize", "Zoom", "FullScreen", "-", "BringAllToFront"]);

        assert!(table.entries().all(|(_, id, _)| !id.starts_with("menu.")));
        assert_eq!(table.entries().count(), 6);
    }

    #[test]
    fn a_chosen_entry_maps_back_to_its_id_and_params_and_replace_forgets_the_old_ones() {
        let bar = sample_bar();
        let mut table = MenuTable::default();
        let menus = table.layout(&bar);

        let old_keys: Vec<String> = match &menus[1].rows[1] {
            Row::Submenu { rows, .. } => rows
                .iter()
                .filter_map(|r| match r {
                    Row::Entry { key, .. } => Some(key.clone()),
                    _ => None,
                })
                .collect(),
            _ => panic!("expected recent submenu"),
        };
        assert_eq!(table.find(&old_keys[0]), Some(("file.open_recent", Some(&json!({"path": "/tmp/box.torno"})))));
        assert_eq!(table.find("menu-999"), None);
        assert_eq!(table.within("menu.file.recent"), Some(&["menu.file".to_owned()][..]));

        let mut open_gear = Item::action("file.open_recent", "Gear.torno", "");
        open_gear.params = Some(json!({"path": "/tmp/gear.torno"}));
        let fresh = vec![open_gear];
        let new_rows = table.replace("menu.file.recent", &fresh).expect("replace recent");
        let new_key = match &new_rows[0] {
            Row::Entry { key, .. } => key.clone(),
            _ => panic!("expected entry"),
        };
        assert_eq!(table.find(&old_keys[0]), None);
        assert_eq!(table.find(&old_keys[1]), None);
        assert_eq!(table.find(&new_key), Some(("file.open_recent", Some(&json!({"path": "/tmp/gear.torno"})))));
        assert_eq!(table.entries().count(), 5);

        for invalid in ["menu.nothing", APP, "menu.file", WINDOW] {
            assert!(table.replace(invalid, &[]).is_err(), "{invalid} must fail");
        }
        assert_eq!(table.entries().count(), 5);
    }

    #[test]
    fn a_submenu_empty_at_build_time_stays_a_submenu_and_can_be_filled_later() {
        let mut nested = Item::action("menu.file.recent.cloud", "Cloud", "");
        nested.children = vec![];
        let mut recent = Item::action("menu.file.recent", "Open Recent", "");
        recent.children = vec![nested];
        let mut file = Item::action("menu.file", "File", "");
        file.children = vec![recent];
        let bar =
            MenuBar { title: "Torno".into(), version: "0.8.0".into(), app: vec![], quit: Item::action("app.quit", "Quit", ""), menus: vec![file] };

        let mut table = MenuTable::default();
        let _ = table.layout(&bar);
        assert_eq!(table.within("menu.file.recent"), Some(&["menu.file".to_owned()][..]));
        assert_eq!(table.within("menu.file.recent.cloud"), Some(&["menu.file".to_owned(), "menu.file.recent".to_owned()][..]));
        assert_eq!(table.entries().count(), 1);

        let populated = [Item::action("cloud.doc", "Bracket", "")];
        let rows = table.replace("menu.file.recent.cloud", &populated).expect("populate nested empty submenu");
        assert_eq!(rows.len(), 1);
        assert_eq!(table.entries().count(), 2);
    }
}
