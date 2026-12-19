//! The Schematic panel's tabs (node graph plan 4.7, #1762; spec page 03,
//! NG-450, NG-451, NG-453): one tab per page or graph opened in this
//! panel, above the breadcrumb and the canvas.
//!
//! - a **rig page** tab per page opened (they stay: no ×);
//! - a **Mesh Stack** tab per stack opened, and a **material** tab per
//!   material level, each closed with × (closing is view only);
//! - with **Follow selection** on, one 📌 stack tab shows the selected
//!   mesh's stack and comes to the front when the selection changes to a
//!   mesh with a stack; ⇱ keeps the stack it shows in a tab of its own.
//!   Turning Follow selection off (or × on that tab) removes it.
//!
//! Going into a group stays in the same tab (NG-153). A tab is opened by
//! whatever shows a level (a breadcrumb, `graph.openLevel`, a double-
//! click): each frame the panel finds the tab for what it shows, or adds
//! one. Session state, per panel; nothing here is saved or undone.

use super::schematic_instances::Domain;
use super::schematic_path::{LevelAddress, STACK};
use crate::*;
use operandi_core::schematic_pages::{self, PageId};

/// One tab: what it shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tab {
    /// A rig page.
    Rig(PageId),
    /// A mesh item's Mesh Stack.
    Stack(u64),
    /// A material level, by its outermost address.
    Material(LevelAddress),
    /// The stack of the selected mesh (NG-451).
    Follow,
}

/// A panel's tabs.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tabs {
    pub list: Vec<Tab>,
    pub active: usize,
    /// The mesh the following tab shows.
    pub followed: Option<u64>,
}

impl Tabs {
    /// Whether `tab` shows `here` (a Rig, Stack or Material tab).
    fn shows(&self, tab: &Tab, here: &Tab) -> bool {
        match tab {
            Tab::Follow => matches!(here, Tab::Stack(i) if Some(*i) == self.followed),
            t => t == here,
        }
    }

    pub(crate) fn active_tab(&self) -> Option<&Tab> {
        self.list.get(self.active)
    }

    /// Makes the tab that shows `here` the active one, adding a tab when
    /// none does.
    pub(crate) fn sync(&mut self, here: Tab) {
        if self.active_tab().is_some_and(|t| self.shows(t, &here)) {
            return;
        }
        match self.list.iter().position(|t| self.shows(t, &here)) {
            Some(i) => self.active = i,
            None => {
                self.list.push(here);
                self.active = self.list.len() - 1;
            }
        }
    }

    /// Takes tab `i` away; returns the tab to show next when it was the
    /// active one. Rig page tabs stay.
    pub(crate) fn close(&mut self, i: usize) -> Option<Tab> {
        if matches!(self.list.get(i), None | Some(Tab::Rig(_))) {
            return None;
        }
        if self.list[i] == Tab::Follow {
            self.followed = None;
        }
        self.list.remove(i);
        let was_active = i == self.active;
        if i < self.active || self.active >= self.list.len() {
            self.active = self.active.saturating_sub(1);
        }
        was_active.then(|| self.active_tab().cloned()).flatten()
    }

    /// The following tab shows `item` now and comes to the front.
    pub(crate) fn follow(&mut self, item: u64) {
        self.followed = Some(item);
        match self.list.iter().position(|t| *t == Tab::Follow) {
            Some(i) => self.active = i,
            None => {
                self.list.push(Tab::Follow);
                self.active = self.list.len() - 1;
            }
        }
    }

    /// Follow selection is off: no following tab.
    pub(crate) fn unfollow(&mut self) {
        if let Some(i) = self.list.iter().position(|t| *t == Tab::Follow) {
            self.close(i);
        }
        self.followed = None;
    }

    /// ⇱: the followed stack gets a tab of its own, which becomes active.
    pub(crate) fn keep(&mut self) {
        let Some(item) = self.followed else {
            return;
        };
        let at = self
            .list
            .iter()
            .position(|t| *t == Tab::Follow)
            .map_or(self.list.len(), |i| i + 1);
        match self.list.iter().position(|t| *t == Tab::Stack(item)) {
            Some(i) => self.active = i,
            None => {
                self.list.insert(at, Tab::Stack(item));
                self.active = at;
            }
        }
    }

    /// Drops the tabs whose page or graph is gone.
    pub(crate) fn retain(&mut self, alive: impl Fn(&Tab) -> bool) {
        let active = self.active_tab().cloned();
        self.list.retain(|t| *t == Tab::Follow || alive(t));
        self.active = active
            .and_then(|a| self.list.iter().position(|t| *t == a))
            .unwrap_or(0);
    }
}

/// What a click in the strip asks for.
enum Pick {
    Show(usize),
    Close(usize),
    Keep,
    Open(Tab),
    NewPage,
}

impl Operandi {
    /// What the current panel shows, as a tab.
    pub(crate) fn schematic_tab_here(&self) -> Tab {
        let domain = self
            .schematics
            .get(self.schematics.current())
            .map_or(Domain::Rig, |i| i.domain);
        match domain {
            Domain::Rig => Tab::Rig(self.schematic_rig_page()),
            Domain::Stack => self.schematic.stack.item.map_or(Tab::Follow, Tab::Stack),
            Domain::Material => {
                let path = self.schematic_path();
                let outer = path.0.get(1).or(path.here());
                Tab::Material(outer.map_or_else(LevelAddress::rig, |c| c.address.clone()))
            }
        }
    }

    /// The rig page shown: the one picked, else the first.
    fn schematic_rig_page(&self) -> PageId {
        let pages = schematic_pages::pages(&self.editor.scene);
        self.schematic
            .page
            .filter(|p| pages.iter().any(|(q, _)| q == p))
            .or(pages.first().map(|p| p.0))
            .unwrap_or(PageId::All)
    }

    /// Before the panel draws: the following tab follows the selection
    /// (NG-451), gone pages and stacks lose their tabs, and the tab for
    /// what the panel shows becomes the active one.
    pub(crate) fn schematic_tabs_frame(&mut self) {
        let follow = self.schematic_follows();
        let selected = self
            .editor
            .scene
            .selection
            .item
            .filter(|&i| self.schematic_has_stack(i));
        let pages = schematic_pages::pages(&self.editor.scene);
        let stacks: Vec<u64> = (self.editor.scene.items.iter())
            .filter(|i| i.mesh_stack.as_ref().is_some_and(|s| !s.ops.is_empty()))
            .map(|i| i.id)
            .collect();
        let tabs = &mut self.schematics.current_mut().tabs;
        tabs.retain(|t| match t {
            // With no page yet the rig shows everything (SC-74).
            Tab::Rig(p) => {
                pages.iter().any(|(q, _)| q == p) || (pages.is_empty() && *p == PageId::All)
            }
            Tab::Stack(i) => stacks.contains(i),
            _ => true,
        });
        if tabs.followed.is_some_and(|i| !stacks.contains(&i)) {
            tabs.followed = None;
        }
        let mut show = None;
        if !follow {
            tabs.unfollow();
        } else if let Some(item) = selected
            && tabs.followed != Some(item)
        {
            tabs.follow(item);
            show = Some(item);
        }
        if let Some(item) = show {
            let _ = self.schematic_open_level(&LevelAddress::of(STACK, item), None);
        }
        // A stack shown that's gone: back to the tab left in front.
        if let Tab::Stack(i) = self.schematic_tab_here()
            && !stacks.contains(&i)
        {
            let front = self.schematics.current_mut().tabs.active_tab().cloned();
            let tab = front.unwrap_or_else(|| Tab::Rig(self.schematic_rig_page()));
            self.schematic_show_tab(&tab);
        }
        let here = self.schematic_tab_here();
        self.schematics.current_mut().tabs.sync(here);
    }

    fn schematic_has_stack(&self, item: u64) -> bool {
        self.editor
            .scene
            .item(item)
            .and_then(|i| i.mesh_stack.as_ref())
            .is_some_and(|s| !s.ops.is_empty())
    }

    /// A tab's label: its domain and what it shows (NG-450).
    fn schematic_tab_label(&self, tab: &Tab, followed: Option<u64>) -> String {
        let item_name = |id: u64| {
            self.editor
                .scene
                .item(id)
                .map_or_else(|| format!("item {id}"), |i| i.name.clone())
        };
        match tab {
            Tab::Rig(p) => {
                let pages = schematic_pages::pages(&self.editor.scene);
                let name = pages
                    .iter()
                    .find(|(q, _)| q == p)
                    .map_or("Workspace", |(_, n)| n.as_str());
                format!("Rig · {name}")
            }
            Tab::Stack(i) => format!("Stack · {}", item_name(*i)),
            Tab::Follow => match followed {
                Some(i) => format!("📌 Stack · {}", item_name(i)),
                None => "📌 Stack".into(),
            },
            Tab::Material(_) => {
                let path = self.schematic_path();
                let label = path.0.get(1).map_or("Material", |c| c.label.as_str());
                format!("Material · {label}")
            }
        }
    }

    /// The strip of tabs, with ▾ listing every page and graph (NG-450).
    pub(crate) fn schematic_tab_strip(&mut self, ui: &mut Ui) {
        let tabs = self.schematics.current_mut().tabs.clone();
        let mut pick = None;
        ui.horizontal(|ui| {
            for (i, tab) in tabs.list.iter().enumerate() {
                let label = self.schematic_tab_label(tab, tabs.followed);
                let on = i == tabs.active;
                if ui.selectable_label(on, &label).clicked() {
                    pick = Some(Pick::Show(i));
                }
                if *tab == Tab::Follow
                    && tabs.followed.is_some()
                    && ui
                        .small_button("⇱")
                        .on_hover_text("Keep this stack in a tab of its own; this tab goes on following the selection")
                        .clicked()
                {
                    pick = Some(Pick::Keep);
                }
                if !matches!(tab, Tab::Rig(_))
                    && ui
                        .small_button("×")
                        .on_hover_text(if *tab == Tab::Follow {
                            "Close: turns Follow selection off\noperandi.graph.followSelection"
                        } else {
                            "Close this tab (the graph stays)"
                        })
                        .clicked()
                {
                    pick = Some(Pick::Close(i));
                }
                ui.separator();
            }
            ui.menu_button("▾", |ui| {
                if let Some(p) = self.schematic_tab_menu(ui) {
                    pick = Some(p);
                    ui.close();
                }
            })
            .response
            .on_hover_text("Every page and graph that can be opened");
        });
        if let Some(p) = pick {
            self.schematic_tab_pick(p);
        }
    }

    /// ▾'s entries: the rig pages, every Mesh Stack, New Page….
    fn schematic_tab_menu(&self, ui: &mut Ui) -> Option<Pick> {
        let mut pick = None;
        ui.label(egui::RichText::new("Rig").weak());
        for (id, name) in schematic_pages::pages(&self.editor.scene) {
            if ui.button(name).clicked() {
                pick = Some(Pick::Open(Tab::Rig(id)));
            }
        }
        if ui
            .button("New Page…")
            .on_hover_text("Add an empty rig page, asking for its name\noperandi.rig.workspaceAdd")
            .clicked()
        {
            pick = Some(Pick::NewPage);
        }
        let stacks = operandi_core::stack_level::levels(&self.editor);
        if !stacks.is_empty() {
            ui.separator();
            ui.label(egui::RichText::new("Mesh Stacks").weak());
        }
        for (id, name) in stacks {
            if ui
                .button(format!("{name} Stack"))
                .on_hover_text(format!("operandi.graph.openLevel level:stack:{id}"))
                .clicked()
            {
                pick = Some(Pick::Open(Tab::Stack(id)));
            }
        }
        pick
    }

    fn schematic_tab_pick(&mut self, pick: Pick) {
        let tabs = &mut self.schematics.current_mut().tabs;
        let show = match pick {
            Pick::Show(i) => {
                tabs.active = i;
                tabs.active_tab().cloned()
            }
            Pick::Close(i) => {
                if tabs.list.get(i) == Some(&Tab::Follow) {
                    self.schematics.current_mut().follow = false;
                }
                self.schematics.current_mut().tabs.close(i)
            }
            Pick::Keep => {
                tabs.keep();
                tabs.active_tab().cloned()
            }
            Pick::Open(tab) => Some(tab),
            Pick::NewPage => {
                self.schematic.ask_new_page();
                self.schematics.current_mut().domain = Domain::Rig;
                None
            }
        };
        if let Some(tab) = show {
            self.schematic_show_tab(&tab);
        }
    }

    /// Shows what `tab` holds in the current panel.
    pub(crate) fn schematic_show_tab(&mut self, tab: &Tab) {
        let followed = self.schematics.current_mut().tabs.followed;
        let result = match tab {
            Tab::Rig(page) => {
                let r = self.schematic_open_level(&LevelAddress::rig(), None);
                self.schematic.page = Some(*page);
                r
            }
            Tab::Stack(item) => self.schematic_open_level(&LevelAddress::of(STACK, *item), None),
            Tab::Follow => match followed {
                Some(item) => self.schematic_open_level(&LevelAddress::of(STACK, item), None),
                None => Ok(()),
            },
            Tab::Material(level) => self.schematic_open_level(level, None),
        };
        if let Err(e) = result {
            self.status = e;
        }
    }
}
