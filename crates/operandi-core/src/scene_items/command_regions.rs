//! Command regions (CONTROLS.md, CTL-02..19): named patches of a mesh's
//! polygons that, clicked in Items mode, select an item and run a command.
//!
//! Which polygons are in a region is stored the way work plane bookmarks
//! are (workplane_bookmarks.rs): in `MeshAttributes::polygon_sets`, under
//! keys the selection set lists leave out, so every edit that renumbers or
//! removes polygons carries them. What the region does is on the mesh item
//! (`ItemCommon::command_regions`). A polygon is in one region at most.
pub use crate::command_region_line::may_run;
use crate::mesh_attributes::MeshAttributes;
use crate::selection_sets::clean_name;
use crate::{Editor, Mode, Result, Scene};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type Polygons = BTreeSet<u32>;

/// The polygon-set key prefix of a region.
const PREFIX: &str = "#commandregion:";
const WHAT: &str = "command region";
/// The color of a region that is given none.
pub const COLOR: [f32; 3] = [0.5, 1., 0.5];
/// Longest command line a region keeps, bytes.
const MAX_LINE: usize = 4096;

const NO_POLYGONS: &str = "Select the polygons of the region first";
const NO_REGION: &str = "The selected polygons aren't in a command region";

/// What a click on a region does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CommandRegion {
    pub name: String,
    /// The item a click selects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<u64>,
    /// The command line a click runs, after selecting the item.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    pub color: [f32; 3],
}

/// How a region selection changes what is selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RegionSelect {
    #[default]
    Set,
    Add,
    Remove,
    Toggle,
}

/// One command region edit, one undo step.
#[derive(Clone, Debug, PartialEq)]
pub enum RegionEdit {
    /// The selected polygons get this region.
    Assign(CommandRegion),
    /// The region of the selected polygons gets another name, item, command
    /// or color.
    Rename(String),
    Item(Option<u64>),
    Command(String),
    Color([f32; 3]),
    /// The selected polygons without a region join the one the others are in.
    Join,
    /// The selected polygons leave their regions.
    Clear,
    /// Takes the named region off every polygon.
    ClearNamed(String),
    /// Selects by the regions the selected polygons are in, or by name.
    Select(RegionSelect),
    SelectNamed(String, RegionSelect),
}

/// Whether a polygon set's key is a region's, not a selection set's name.
pub fn is_region_key(key: &str) -> bool {
    key.starts_with(PREFIX)
}

fn key(name: &str) -> String {
    format!("{PREFIX}{name}")
}

/// Whether a scene holds a region (`scene-features/command_regions.feature`):
/// an older Operandi would list it as a selection set.
pub(crate) fn has_regions(scene: &Scene) -> bool {
    scene.items.iter().any(|item| {
        !item.common.command_regions.is_empty()
            || (item.mesh.read_attributes().polygon_sets.keys()).any(|key| is_region_key(key))
    })
}

/// The name of the region polygon `face` is in.
pub fn region_of(attributes: &MeshAttributes, face: u32) -> Option<&str> {
    regions(attributes)
        .find(|(_, faces)| faces.contains(&face))
        .map(|(name, _)| name)
}

/// The regions of a mesh with their polygons, by name.
pub fn regions(attributes: &MeshAttributes) -> impl Iterator<Item = (&str, &Polygons)> {
    let from = attributes.polygon_sets.range(PREFIX.to_owned()..);
    from.map_while(|(key, faces)| Some((key.strip_prefix(PREFIX)?, faces)))
}

impl Scene {
    /// The region a click on polygon `face` of mesh `item` meets.
    pub fn command_region_at(&self, item: u64, face: u32) -> Option<&CommandRegion> {
        let item = self.item(item)?;
        if item.common.command_regions.is_empty() {
            return None;
        }
        let name = region_of(&item.mesh.attributes, face)?;
        let mut all = item.common.command_regions.iter();
        all.find(|r| r.name == name)
    }

    /// The one region the selected polygons are in, if they agree: what the
    /// Controls tab shows.
    pub fn picked_command_region(&self) -> Option<&CommandRegion> {
        if self.selection.mode != Mode::Polygon {
            return None;
        }
        let mut found = None;
        for id in self.active_meshes() {
            for (_, region) in self.touched(id, self.selection.faces_of(id)) {
                match found {
                    None => found = Some(region),
                    Some(other) if other == region => {}
                    Some(_) => return None,
                }
            }
        }
        found
    }

    /// The regions of mesh `id` that hold some of `faces`.
    fn touched(&self, id: u64, faces: &[u32]) -> Vec<(&Polygons, &CommandRegion)> {
        let Some(item) = self.item(id) else {
            return Vec::new();
        };
        if item.common.command_regions.is_empty() || faces.is_empty() {
            return Vec::new();
        }
        regions(&item.mesh.attributes)
            .filter(|(_, held)| faces.iter().any(|f| held.contains(f)))
            .filter_map(|(name, held)| {
                let mut all = item.common.command_regions.iter();
                Some((held, all.find(|r| r.name == name)?))
            })
            .collect()
    }

    /// Puts `faces` of mesh `id` into the region called `name` and out of
    /// any other; regions left without polygons go.
    fn set_region_faces(&mut self, id: u64, name: Option<&str>, faces: &Polygons) -> Result<()> {
        let item = self.item_mut(id).ok_or("Missing mesh")?;
        let sets = &mut item.mesh.attributes.polygon_sets;
        for (_, held) in sets.iter_mut().filter(|(k, _)| is_region_key(k)) {
            held.retain(|f| !faces.contains(f));
        }
        if let Some(name) = name {
            sets.entry(key(name)).or_default().extend(faces);
        }
        sets.retain(|k, held| !is_region_key(k) || !held.is_empty());
        let left: BTreeSet<String> = sets.keys().cloned().collect();
        item.common
            .command_regions
            .retain(|r| left.contains(&key(&r.name)));
        Ok(())
    }
}

fn check(scene: &Scene, region: &CommandRegion) -> Result<()> {
    clean_name(&region.name, WHAT)?;
    if region.command.len() > MAX_LINE {
        return Err("The command is too long".into());
    }
    if let Some(id) = region.item
        && scene.item(id).is_none()
    {
        return Err("The item to select isn't in the scene".into());
    }
    if !(region.color.iter()).all(|c| c.is_finite() && (0. ..=1.).contains(c)) {
        return Err("Colors run from 0 to 1".into());
    }
    Ok(())
}

impl Editor {
    /// The selected polygons of each selected mesh.
    fn region_polygons(&self) -> Result<BTreeMap<u64, Polygons>> {
        if self.scene.selection.mode != Mode::Polygon {
            return Err("Command regions work in Polygons mode".into());
        }
        let picked: BTreeMap<u64, Polygons> = (self.scene.active_meshes().into_iter())
            .map(|id| {
                let faces = self.scene.selection.faces_of(id);
                (id, faces.iter().copied().collect::<Polygons>())
            })
            .filter(|(_, faces)| !faces.is_empty())
            .collect();
        if picked.is_empty() {
            return Err(NO_POLYGONS.into());
        }
        Ok(picked)
    }

    pub(crate) fn edit_command_regions(&mut self, edit: &RegionEdit) -> Result<()> {
        self.require_idle()?;
        let before = self.scene.clone();
        let done = match edit {
            RegionEdit::Select(how) => self.select_touched_regions(*how),
            RegionEdit::SelectNamed(name, how) => self.select_named_region(name, *how),
            _ => self.change_regions(edit),
        };
        let done = done.and_then(|label| {
            self.scene.validate()?;
            Ok(label)
        });
        let label = match done {
            Ok(label) => label,
            Err(e) => {
                self.scene = before;
                return Err(e);
            }
        };
        if self.scene == before {
            return Ok(());
        }
        if matches!(edit, RegionEdit::Select(_) | RegionEdit::SelectNamed(..)) {
            self.record_selection(label.into(), before);
        } else {
            self.record(label.into(), before);
        }
        Ok(())
    }

    fn change_regions(&mut self, edit: &RegionEdit) -> Result<&'static str> {
        match edit {
            RegionEdit::Assign(region) => self.assign_region(region),
            RegionEdit::Join => self.join_region(),
            RegionEdit::Clear => {
                for (id, faces) in self.region_polygons()? {
                    self.scene.set_region_faces(id, None, &faces)?;
                }
                Ok("Clear Command Region")
            }
            RegionEdit::ClearNamed(name) => {
                for (id, faces) in self.named_region(name)? {
                    self.scene.set_region_faces(id, None, &faces)?;
                }
                Ok("Clear Command Region")
            }
            RegionEdit::Rename(name) => {
                let name = clean_name(name, WHAT)?;
                self.rename_region(&name)?;
                Ok("Rename Command Region")
            }
            RegionEdit::Item(item) => {
                self.change_region(|r| r.item = *item)?;
                Ok("Item to Select")
            }
            RegionEdit::Command(command) => {
                if !command.trim().is_empty() {
                    may_run(command)?;
                }
                self.change_region(|r| r.command = command.trim().to_owned())?;
                Ok("Region Command")
            }
            RegionEdit::Color(color) => {
                self.change_region(|r| r.color = *color)?;
                Ok("Region Color")
            }
            RegionEdit::Select(_) | RegionEdit::SelectNamed(..) => Err("Not a change".into()),
        }
    }

    fn assign_region(&mut self, region: &CommandRegion) -> Result<&'static str> {
        let picked = self.region_polygons()?;
        let region = CommandRegion {
            name: clean_name(&region.name, WHAT)?,
            command: region.command.trim().to_owned(),
            ..region.clone()
        };
        if region.item.is_none() && region.command.is_empty() {
            return Err("Give the region an item to select or a command".into());
        }
        if !region.command.is_empty() {
            may_run(&region.command)?;
        }
        check(&self.scene, &region)?;
        for (id, faces) in picked {
            self.scene
                .set_region_faces(id, Some(&region.name), &faces)?;
            let item = self.scene.item_mut(id).ok_or("Missing mesh")?;
            let all = &mut item.common.command_regions;
            match all.iter_mut().find(|r| r.name == region.name) {
                Some(old) => *old = region.clone(),
                None => all.push(region.clone()),
            }
        }
        Ok("Assign Command Region")
    }

    /// The other selected polygons join the region some of them are in.
    fn join_region(&mut self) -> Result<&'static str> {
        let mut joined = false;
        for (id, faces) in self.region_polygons()? {
            let list: Vec<u32> = faces.iter().copied().collect();
            let names: Vec<String> = (self.scene.touched(id, &list).iter())
                .map(|(_, r)| r.name.clone())
                .collect();
            match &names[..] {
                [] => {}
                [name] => {
                    self.scene.set_region_faces(id, Some(name), &faces)?;
                    joined = true;
                }
                _ => return Err("Select polygons of one command region only".into()),
            }
        }
        if !joined {
            return Err(NO_REGION.into());
        }
        Ok("Add to Command Region")
    }

    /// Changes the region the selected polygons are in, on every mesh.
    fn change_region(&mut self, change: impl Fn(&mut CommandRegion)) -> Result<()> {
        let mut changed = false;
        for (id, faces) in self.region_polygons()? {
            let list: Vec<u32> = faces.into_iter().collect();
            let names: Vec<String> = (self.scene.touched(id, &list).iter())
                .map(|(_, r)| r.name.clone())
                .collect();
            for name in names {
                let item = self.scene.item(id).ok_or("Missing mesh")?;
                let at = (item.common.command_regions.iter())
                    .position(|r| r.name == name)
                    .ok_or(NO_REGION)?;
                let mut region = item.common.command_regions[at].clone();
                change(&mut region);
                check(&self.scene, &region)?;
                let item = self.scene.item_mut(id).ok_or("Missing mesh")?;
                item.common.command_regions[at] = region;
                changed = true;
            }
        }
        if changed {
            Ok(())
        } else {
            Err(NO_REGION.into())
        }
    }

    fn rename_region(&mut self, to: &str) -> Result<()> {
        let mut renamed = false;
        for (id, faces) in self.region_polygons()? {
            let list: Vec<u32> = faces.into_iter().collect();
            let found: Vec<String> = (self.scene.touched(id, &list).iter())
                .map(|(_, r)| r.name.clone())
                .collect();
            let from = match &found[..] {
                [] => continue,
                [name] => name.clone(),
                _ => return Err("Select polygons of one command region only".into()),
            };
            renamed = true;
            if from == to {
                continue;
            }
            let item = self.scene.item_mut(id).ok_or("Missing mesh")?;
            if (item.common.command_regions.iter()).any(|r| r.name == to) {
                return Err(format!("This mesh already has a command region “{to}”"));
            }
            for region in &mut item.common.command_regions {
                if region.name == from {
                    region.name = to.to_owned();
                }
            }
            let sets = &mut item.mesh.attributes.polygon_sets;
            if let Some(held) = sets.remove(&key(&from)) {
                sets.insert(key(to), held);
            }
        }
        if renamed {
            Ok(())
        } else {
            Err(NO_REGION.into())
        }
    }

    /// The polygons of the named region on each selected mesh that has it.
    fn named_region(&self, name: &str) -> Result<Vec<(u64, Polygons)>> {
        let name = clean_name(name, WHAT)?;
        let found: Vec<(u64, Polygons)> = (self.scene.active_meshes().into_iter())
            .filter_map(|id| {
                let sets = &self.scene.item(id)?.mesh.attributes.polygon_sets;
                Some((id, sets.get(&key(&name))?.clone()))
            })
            .collect();
        if found.is_empty() {
            return Err(format!("The selected mesh has no command region “{name}”"));
        }
        Ok(found)
    }

    fn select_named_region(&mut self, name: &str, how: RegionSelect) -> Result<&'static str> {
        let found = self.named_region(name)?;
        self.scene.selection.mode = Mode::Polygon;
        self.scene.selection.tag = None;
        if how == RegionSelect::Set {
            self.scene.clear_active_components(Mode::Polygon);
        }
        for (id, held) in found {
            self.select_region_faces(id, &held, how);
        }
        Ok("Select Command Region")
    }

    /// Grows or shrinks the selection by the regions it touches.
    fn select_touched_regions(&mut self, how: RegionSelect) -> Result<&'static str> {
        for (id, faces) in self.region_polygons()? {
            let list: Vec<u32> = faces.into_iter().collect();
            let mut held = Polygons::new();
            for (faces, _) in self.scene.touched(id, &list) {
                held.extend(faces);
            }
            self.select_region_faces(id, &held, how);
        }
        Ok("Select Command Region")
    }

    fn select_region_faces(&mut self, id: u64, held: &Polygons, how: RegionSelect) {
        let selection = &mut self.scene.selection;
        let mut components = selection.take_components(id);
        let was: Polygons = components.faces.iter().copied().collect();
        let mut faces: Vec<u32> = match how {
            RegionSelect::Set => Vec::new(),
            RegionSelect::Add => components.faces.to_vec(),
            RegionSelect::Remove | RegionSelect::Toggle => (components.faces.iter().copied())
                .filter(|f| !held.contains(f))
                .collect(),
        };
        match how {
            RegionSelect::Set => faces.extend(held),
            RegionSelect::Add | RegionSelect::Toggle => {
                faces.extend(held.iter().filter(|f| !was.contains(f)));
            }
            RegionSelect::Remove => {}
        }
        components.faces = faces.into();
        selection.put_components(id, components);
    }
}
