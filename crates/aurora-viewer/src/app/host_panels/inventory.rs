//! Personal inventory picker. Use the desktop inventory's sorted index,
//! query rules, folding and rows, without installing its drag/drop targets,
//! asset previews, clipboard or file dialogs in a second egui context.
//! Only an explicitly chosen original can be handed back to the catalog.
use super::super::host_items::{catalog_original, catalog_parent};
use super::{App, Panels};
use crate::{
    ui::{
        appearance::items,
        inventory::{
            self, Facts, InventoryPreferences, tree,
            view::{self, Filters, Links, SortHeader, TreeRow, TreeState, ViewCache},
        },
        widgets,
    },
    world::inventory::Inventory,
};
use aurora_i18n::tr;
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};
use uuid::Uuid;

const TABS: [usize; 4] = [0, 2, 3, 4];
const HANDOFF: Duration = Duration::from_secs(20);

pub(super) fn available(app: &App) -> bool {
    let inv = &app.world.inventory;
    !app.settings.rlva_enabled
        && !app.world.rlva.has("showinv")
        && app.in_world()
        && !inv.root.is_nil()
        && !inv.owner.is_nil()
        && inv.owner == app.world.agent_id
}

#[derive(Default)]
pub(super) struct State {
    initialized: bool,
    text: String,
    tab: usize,
    prefs: InventoryPreferences,
    view: ViewCache,
    tree: TreeState,
    rows: Vec<TreeRow>,
    selected: Option<Uuid>,
    ticket: Option<(Uuid, Uuid, Instant)>,
}

impl Panels {
    /// A token is valid for one viewer session and only while its selection
    /// is current. The catalog checks ownership and ancestry again at use.
    pub(in crate::app) fn inventory_original(&self, owner: Uuid, token: &str) -> Option<Uuid> {
        let key = Uuid::parse_str(token).ok()?;
        self.0
            .iter()
            .filter(|w| w.owner == owner)
            .find_map(|w| w.inventory.as_ref()?.resolve(key))
    }
}

fn visible(inv: &Inventory, protected: &HashSet<Uuid>, row: TreeRow) -> bool {
    if row.folder {
        catalog_parent(inv, protected, row.id)
    } else {
        inv.items
            .get(&row.id)
            .is_some_and(|it| it.id == row.id && catalog_original(inv, protected, it) && catalog_parent(inv, protected, it.parent))
    }
}

impl State {
    fn resolve(&self, key: Uuid) -> Option<Uuid> {
        let (ticket, item, when) = self.ticket?;
        (ticket == key && self.selected == Some(item) && when.elapsed() < HANDOFF).then_some(item)
    }
    fn toolbar(&mut self, ui: &mut egui::Ui, app: &App) -> Option<bool> {
        let p = &app.palette;
        let labels = [
            (tr!("inventory-tab-all"), true),
            (tr!("inventory-tab-recent"), true),
            (tr!("inventory-tab-worn"), true),
            (tr!("inventory-tab-favorites"), true),
        ];
        let mut changed = widgets::wrapping_tabs(ui, p, &mut self.tab, &labels);
        let width = ui.available_width();
        let clear = !self.text.is_empty();
        let (field, cleared) = tree::search_field(
            ui,
            p,
            &mut self.text,
            tr!("inventory-search-name"),
            width,
            clear,
            tr!("common-clear"),
        );
        if cleared {
            self.text.clear();
        }
        if field.changed() || cleared {
            if let Some((at, _)) = self.text.char_indices().nth(96) {
                self.text.truncate(at);
            }
            changed = true;
        }
        let mut fold = None;
        let sort = if TABS[self.tab] == 2 {
            &mut self.prefs.recent_sort
        } else {
            &mut self.prefs.sort
        };
        ui.horizontal(|ui| {
            if widgets::icon_button(ui, p, "chevrons-down", tr!("common-expand"), true) {
                fold = Some(true);
            }
            if widgets::icon_button(ui, p, "chevrons-up", tr!("common-collapse"), true) {
                fold = Some(false);
            }
            let (current, reversed) = sort.header();
            for (header, label) in [
                (SortHeader::Name, tr!("inventory-sort-name")),
                (SortHeader::Date, tr!("inventory-sort-date")),
            ] {
                if ui.add(egui::Button::selectable(header == current, label)).clicked() {
                    sort.click(header);
                }
                if header == current {
                    widgets::glyph(ui, widgets::sort_caret(!reversed), p.muted, 12.);
                }
            }
        });
        if changed {
            self.selected = None;
            self.ticket = None;
            fold = Some(true);
        }
        fold
    }
    fn refresh(&mut self, app: &App, fold: Option<bool>) {
        let inv = &app.world.inventory;
        let protected = &app.settings.inventory.protected;
        let tab = TABS[self.tab];
        let facts = Facts {
            agent: inv.owner,
            worn: items::worn_items(&app.world),
            active_gestures: app.world.active_gestures.clone(),
            ..Default::default()
        };
        let filters = Filters {
            links: Links::Exclude,
            ..Filters::for_tab(tab)
        };
        self.view.search(
            inv,
            inv.root,
            &self.text,
            &self.prefs,
            &filters,
            tab,
            None,
            &facts,
            inv.owner,
            view::now(),
        );
        if let Some(open) = fold {
            self.tree.set_all(&self.view, inv.root, tab, open);
        }
        if self.tree.prepare(&self.view, inv.root, tab, false) || &self.prefs.protected != protected {
            self.prefs.protected.clone_from(protected);
            self.rows.clear();
            self.rows
                .extend(self.tree.rows.iter().copied().filter(|row| visible(inv, protected, *row)));
            if let Some(id) = self.selected
                && !self.rows.iter().any(|row| row.id == id)
            {
                self.selected = None;
                self.ticket = None;
            }
        }
    }
    fn body(&mut self, ui: &mut egui::Ui, app: &App) -> Option<Uuid> {
        let inv = &app.world.inventory;
        let p = &app.palette;
        let fold = self.toolbar(ui, app);
        self.refresh(app, fold);
        let mut open = false;
        let mut toggle = None;
        if !ui.ctx().egui_wants_keyboard_input()
            && let Some(id) = self.selected
        {
            let tab = TABS[self.tab];
            if inv.folders.contains_key(&id) {
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)) {
                    self.tree.set_open(id, tab, false);
                }
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)) {
                    self.tree.set_open(id, tab, true);
                }
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
                    toggle = Some(id);
                }
            } else {
                open = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            }
        }
        let height = tree::height(ui);
        tree::frame(ui, p, |ui| {
            tree::spacing(ui);
            let scroll = tree::scroll(ui, height);
            let scroll = if fold.is_some() {
                scroll.scroll_offset(egui::Vec2::ZERO)
            } else {
                scroll
            };
            scroll.show_rows(ui, 20., self.rows.len(), |ui, range| {
                for index in range {
                    let row = self.rows[index];
                    let id = row.id;
                    if !visible(inv, &app.settings.inventory.protected, row) {
                        continue;
                    }
                    ui.push_id(id, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(row.depth.min(12) as f32 * 12.);
                            if row.branches {
                                if tree::caret(ui, p, row.open).clicked() {
                                    toggle = Some(id);
                                }
                            } else {
                                ui.allocate_exact_size(tree::CARET, egui::Sense::hover());
                            }
                            let (name, icon, color) = if row.folder {
                                let Some(folder) = inv.folders.get(&id) else { return };
                                (
                                    inventory::folder_name(inv, id),
                                    tree::folder_icon(folder.info.type_default, row.open),
                                    p.violet_light,
                                )
                            } else {
                                let Some(it) = inv.items.get(&id) else { return };
                                let (icon, color) = inventory::inventory_item_icon(inv, it, p);
                                (it.name.clone(), icon, color)
                            };
                            widgets::glyph(ui, icon, color, 16.);
                            let hit = tree::label(ui, tree::name(&name, p), self.selected == Some(id), egui::Sense::click(), false);
                            if hit.clicked() || hit.double_clicked() {
                                self.selected = Some(id);
                                self.ticket = None;
                            }
                            if hit.double_clicked() {
                                if row.folder {
                                    toggle = Some(id);
                                } else {
                                    open = true;
                                }
                            }
                        })
                    });
                }
            });
        });
        if let Some(id) = toggle {
            self.tree.toggle(id, TABS[self.tab]);
        }
        let chosen = self.selected.filter(|id| {
            inv.items.get(id).is_some_and(|it| {
                it.id == *id
                    && catalog_original(inv, &app.settings.inventory.protected, it)
                    && catalog_parent(inv, &app.settings.inventory.protected, it.parent)
            })
        });
        ui.horizontal(|ui| {
            let count = self.rows.len();
            let number = aurora_i18n::integer(count as i64);
            tree::status_text(ui, &tr!("inventory-items-count", count = count, number = number), p.muted);
            // The hosted glyph atlas can omit the folder icon. A text button
            // reserves its full width even when the icon font is unavailable.
            let reveal = egui::Button::new(tr!("inventory-show-main"));
            if ui.add_enabled(chosen.is_some() && !app.demo, reveal).clicked() {
                open = true;
            }
        });
        if !open || app.demo {
            return None;
        }
        let id = chosen?;
        let key = Uuid::new_v4();
        self.ticket = Some((key, id, Instant::now()));
        Some(key)
    }
    pub(super) fn draw(&mut self, ctx: &egui::Context, app: &App) -> Option<Uuid> {
        if !self.initialized {
            let prefs = &app.settings.inventory;
            self.prefs.sort = prefs.sort.legacy();
            self.prefs.recent_sort = prefs.recent_sort.legacy();
            self.prefs.recent_hours = prefs.recent_hours;
            self.prefs.last_logout = prefs.last_logout;
            self.prefs.favorites_show_parent_folders = prefs.favorites_show_parent_folders;
            self.prefs.search_library = false;
            self.prefs.show_library = false;
            self.prefs.search_trash = false;
            self.prefs.search_outfits = false;
            self.initialized = true;
        }
        let mut selected = None;
        ctx.root_ui(|root| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(root, |ui| {
                let rect = ui.available_rect_before_wrap().shrink(8.);
                let mut main = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                selected = self.body(&mut main, app);
            });
        });
        selected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_visible_personal_originals_can_leave_the_picker() {
        use aurora_net::inventory::{InvFolder, InvItem};
        let id = Uuid::new_v4();
        let parent = Uuid::new_v4();
        let owner = Uuid::new_v4();
        let root = Uuid::new_v4();
        let mut inv = Inventory {
            owner,
            root,
            ..Default::default()
        };
        inv.created_folders(vec![InvFolder {
            id: root,
            type_default: 8,
            ..Default::default()
        }]);
        inv.created_folders(vec![InvFolder {
            id: parent,
            parent: root,
            type_default: -1,
            ..Default::default()
        }]);
        let item = InvItem {
            id,
            parent,
            owner,
            asset_type: 6,
            ..Default::default()
        };
        let row = TreeRow {
            id,
            depth: 1,
            folder: false,
            open: false,
            branches: false,
        };
        let none = HashSet::new();
        for unrelated in [
            InvItem {
                owner: Uuid::new_v4(),
                ..item.clone()
            },
            InvItem {
                group_owned: true,
                ..item.clone()
            },
            InvItem {
                asset_type: 24,
                ..item.clone()
            },
            InvItem {
                asset_type: 25,
                ..item.clone()
            },
            InvItem {
                parent: Uuid::new_v4(),
                ..item.clone()
            },
        ] {
            inv.items.insert(id, unrelated);
            assert!(!visible(&inv, &none, row));
        }
        inv.items.insert(id, item);
        assert!(visible(&inv, &none, row));
        for protected in [root, parent, id] {
            assert!(!visible(&inv, &HashSet::from([protected]), row));
        }
        inv.folders.get_mut(&parent).unwrap().library = true;
        assert!(!visible(&inv, &none, row));
        inv.folders.get_mut(&parent).unwrap().library = false;
        inv.folders.get_mut(&parent).unwrap().info.type_default = 46;
        assert!(!visible(&inv, &none, row));
        inv.folders.get_mut(&parent).unwrap().info.type_default = -1;
        inv.folders.get_mut(&parent).unwrap().info.parent = parent;
        assert!(!visible(&inv, &none, row));
    }
    #[test]
    fn handoff_needs_the_current_selection_and_expires() {
        let item = Uuid::new_v4();
        let token = Uuid::new_v4();
        let mut state = State {
            selected: Some(item),
            ticket: Some((token, item, Instant::now())),
            ..Default::default()
        };
        assert_eq!(state.resolve(token), Some(item));
        assert_eq!(state.resolve(Uuid::new_v4()), None);
        state.selected = None;
        assert_eq!(state.resolve(token), None);
        state.selected = Some(item);
        state.ticket = Some((token, item, Instant::now() - HANDOFF));
        assert_eq!(state.resolve(token), None);
    }
}
