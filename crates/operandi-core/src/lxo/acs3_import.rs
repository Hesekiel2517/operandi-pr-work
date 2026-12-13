//! LXO import of ACS3 rigs onto Auto Rig (spec lxo-acs3-rigs, LAR-01..12).
//!
//! A scene with an Auto Character System 3 rig (`rs.root`) is not copied
//! item by item: the rig's own items are dropped (LAR-02) and the rig is
//! rebuilt as an Auto Rig, module by module. Each ACS3 module (`rs.module`,
//! its kind = ITAG `RSID`) is matched to a module of our template's list
//! (`acs3_modules`); its guides go onto our guides, its counts become our
//! options, and modules our list has but the file doesn't are left out of
//! the rig's own module list. What has no home is skipped and listed
//! (the import rule: skip + report).
//!
//! The file is read by `acs3_rig_read` (guide world places, module kinds,
//! panels). Module kind ids and naming are ACS3's (github.com/lukpazera/
//! AutoCharacterSystem at 6805cdf6, MIT; see `rigging/acs3_modules.rs`).
//!
//! Adding a module kind: give it a line in `counterpart` (and, if its
//! pieces are named differently from ours, in `guide_role`); adding a rig
//! template: a line in `TARGETS`.
use super::acs3_rig_read::{AcsGuide, AcsModule, AcsRig};
use super::phase1::RawItem;
use super::{Candidate, Report};
use crate::Scene;
use crate::character_rig::{self as cr, BipedOptions, RigContext, Side};
use crate::rigging::acs3_biped;
use crate::rigging::acs3_colour_scheme::ColourScheme;
use crate::rigging::acs3_modules::{
    AIM_AT_JOINT, ARM, BIPED_LEG, FK_CHAIN, JOINT, ModuleInstance, SPINE,
};
use crate::rigging::acs3_naming;
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// ACS3's root module: holds the rig's Base controller, no guides; our
/// rig builds its own Base.
const BASE: &str = "base";
/// ACS3's eyes module: its guides are tied to the Eyes Controller and the
/// eyeballs, so it has no guide of its own in our port.
const EYES: &str = "std.eyes";
/// Retarget Biped's root (G3: its Hips controller has no home here).
const RETARGET_ROOT: &str = "std.bpdRetargetRoot";
/// Retarget Biped's in-rig retargeting module (G4: not built).
const RETARGET: &str = "std.bipedRetarget";
/// The rig preset family of a Retarget Biped (`rs.root` ITAG `RSID`).
const RETARGET_PRESET: &str = "std.bipedRetarget";

/// A rig template the import can build: its preset id, its module list
/// and the module names it can't do without (a file missing one of these
/// isn't this kind of rig).
struct Target {
    preset: &'static str,
    modules: fn() -> Vec<ModuleInstance>,
    required: &'static [&'static str],
}

/// The templates, tried in order. PROVISIONAL (LAR-Q02, decided 12-13):
/// Retarget Biped maps onto our Biped until its own variant lands.
const TARGETS: &[Target] = &[Target {
    preset: acs3_biped::PRESET,
    modules: acs3_biped::module_list,
    required: &["spine", "arm", "leg"],
}];

/// One ACS3 rig mapped onto an Auto Rig template.
#[derive(Clone, Debug)]
pub struct Mapped {
    /// The rig's name (the part of its items' names before `__`).
    pub name: String,
    pub alternate_names: bool,
    pub colour_scheme: Option<ColourScheme>,
    /// Our template (`acs3_biped::PRESET`).
    pub preset: &'static str,
    /// The modules to build, in our list's order.
    pub modules: Vec<ModuleInstance>,
    /// The rig's options, from the file's counts (LAR-06).
    pub options: BipedOptions,
    /// Each guide's role and world place (LAR-04).
    pub guides: Vec<(String, DVec3)>,
    /// Template roles of the modules left out.
    pub dropped_guides: Vec<String>,
    /// What was skipped or changed, for the import report (LAR-11).
    pub notes: Vec<String>,
}

/// `Left.Arm` → (`Arm`, left).
fn split_side(name: &str) -> (&str, Side) {
    if let Some(n) = name.strip_prefix("Left.") {
        (n, Side::Left)
    } else if let Some(n) = name.strip_prefix("Right.") {
        (n, Side::Right)
    } else {
        (name, Side::Centre)
    }
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_ascii_lowercase().to_string() + c.as_str(),
        None => String::new(),
    }
}

/// Our module (name, side) an ACS3 module goes onto, and a note when it
/// only goes on in part (a gap). `None`: it has no home.
fn counterpart(m: &AcsModule) -> Option<((String, Side), Option<&'static str>)> {
    let (local, side) = split_side(&m.name);
    let ours = |name: &str| (name.to_string(), side);
    match (local, m.kind.as_str()) {
        (_, BASE | EYES | RETARGET) => None,
        ("EyesController", _) => Some((ours("eyes"), None)),
        // Retarget Biped: an FK-chain spine with the chest as its own
        // joint module; both go onto our spline spine.
        ("Spine", FK_CHAIN) => Some((
            ours("spine"),
            Some(
                "its FK-chain spine is built as our spline spine; spine controllers and their keys differ (G1)",
            ),
        )),
        ("Chest", JOINT) => Some((ours("spine"), None)),
        ("Shoulder", JOINT) => Some((
            ours("shoulder"),
            Some("its plain-joint shoulder is built as our aiming shoulder (G2)"),
        )),
        ("Root", RETARGET_ROOT) => {
            Some((ours("root"), Some("its Hips controller has no home (G3)")))
        }
        (l, _) => Some((ours(&lower_first(l)), None)),
    }
}

/// Whether ACS3 kind `theirs` can be built as our kind `ours`.
fn compatible(ours: &str, theirs: &str) -> bool {
    ours == theirs
        || matches!(
            (ours, theirs),
            (SPINE, FK_CHAIN | JOINT) | (AIM_AT_JOINT, JOINT) | (JOINT, RETARGET_ROOT)
        )
}

/// `Seg3` → 3.
fn numbered(piece: &str, stem: &str) -> Option<u32> {
    piece.strip_prefix(stem)?.parse().ok()
}

/// The role of guide `piece` of ACS3 module `m`, built as our module
/// `ours`; `roles` maps our template's item base names to roles.
fn guide_role(
    m: &AcsModule,
    ours: &ModuleInstance,
    piece: &str,
    roles: &BTreeMap<String, String>,
) -> Option<String> {
    let (local, _) = split_side(&m.name);
    match (local, m.kind.as_str(), piece) {
        // Retarget Biped: Seg1 is the hips, the rest are vertebrae; its
        // tip is tied to the chest.
        ("Spine", FK_CHAIN, p) => match numbered(p, "Seg")? {
            1 => Some(ours.role("root")),
            n => Some(ours.role(&format!("vertebra{}", n - 1))),
        },
        ("Chest", JOINT, "Main") => Some(ours.role("chest")),
        ("Chest", JOINT, "Tip") => Some(ours.role("chestTip")),
        ("Root", RETARGET_ROOT, "BaseEdit") => Some(ours.role("main")),
        (_, JOINT, "Main") if ours.kind == AIM_AT_JOINT => Some(ours.role("base")),
        _ => roles.get(&format!("{}_{piece}", m.name)).cloned(),
    }
}

/// How many bind joints of the file are named `<module>_<stem><n>`.
fn bind_count(bind: &BTreeSet<String>, module: &str, stem: &str) -> Option<u32> {
    let n = bind
        .iter()
        .filter_map(|b| numbered(b.strip_prefix(module)?.strip_prefix('_')?, stem))
        .max()?;
    Some(n)
}

/// How many guides of module `m` are `<stem><n>`.
fn guide_count(rig: &AcsRig, m: &AcsModule, stem: &str) -> u32 {
    rig.guides
        .iter()
        .filter(|g| g.module == m.item && numbered(&g.piece, stem).is_some())
        .count() as u32
}

/// LAR-06: the rig's options from the file's counts: guides for the
/// spine, bind joints (when the file has them) for the neck and the twist
/// joints. Both sides share one set (ACS-Q4); the right side leads, as
/// ACS3's right guides drive their left twins.
fn options(rig: &AcsRig, bind: &BTreeSet<String>, notes: &mut Vec<String>) -> BipedOptions {
    let mut o = acs3_biped::default_options();
    let mut want: Vec<(&str, u32)> = Vec::new();
    for m in &rig.modules {
        match (split_side(&m.name), m.kind.as_str()) {
            (("Spine", _), SPINE) => want.push(("spine", guide_count(rig, m, "Vertebra"))),
            (("Spine", _), FK_CHAIN) => {
                let segs = bind_count(bind, &m.name, "Seg").unwrap_or(guide_count(rig, m, "Seg"));
                want.push(("spine", segs.saturating_sub(1)));
            }
            (("Neck", _), FK_CHAIN) => {
                let n = bind_count(bind, &m.name, "Seg").unwrap_or(guide_count(rig, m, "Seg"));
                want.push(("neck", n));
            }
            (("Arm", Side::Right), ARM) => {
                want.extend(bind_count(bind, &m.name, "ArmTwist").map(|n| ("upperArmTwist", n)));
                want.extend(bind_count(bind, &m.name, "ForearmTwist").map(|n| ("forearmTwist", n)));
            }
            (("Leg", Side::Right), BIPED_LEG) => {
                want.extend(bind_count(bind, &m.name, "ThighTwist").map(|n| ("thighTwist", n)));
                want.extend(bind_count(bind, &m.name, "ShinTwist").map(|n| ("shinTwist", n)));
            }
            _ => {}
        }
    }
    for (name, n) in want {
        let (_, lo, hi) = *acs3_biped::FIELDS
            .iter()
            .find(|f| f.0 == name)
            .expect("an option of the template");
        let v = n.clamp(lo, hi);
        if v != n {
            notes.push(format!("{name}: the file has {n}, built with {v}"));
        }
        o.set_in(&acs3_biped::FIELDS, name, v)
            .expect("clamped to its range");
    }
    o
}

/// Our template module of a file module, if the file module has one
/// that our template's list has and that its kind can be built as.
fn match_module<'a>(
    list: &'a [ModuleInstance],
    m: &AcsModule,
    notes: &mut Vec<String>,
) -> Option<&'a ModuleInstance> {
    let Some(((name, side), gap)) = counterpart(m) else {
        if m.kind == RETARGET {
            notes.push(format!(
                "{}: ACS3's in-rig retargeting isn't built; Operandi's retarget tools are separate (G4)",
                m.name
            ));
        } else if m.kind != BASE && m.kind != EYES {
            notes.push(format!(
                "{} ({}): no Auto Rig module for it",
                m.name, m.kind
            ));
        }
        return None;
    };
    let ours = list.iter().find(|o| o.name == name && o.side == side);
    match ours {
        Some(o) if compatible(&o.kind, &m.kind) => {
            if let Some(gap) = gap {
                notes.push(format!("{}: {gap}", m.name));
            }
            Some(o)
        }
        _ => {
            notes.push(format!(
                "{} ({}): no Auto Rig module for it",
                m.name, m.kind
            ));
            None
        }
    }
}

/// Maps ACS3 rig `rig` onto an Auto Rig template. `bind` holds the local
/// names of the file's bind joints (`Left.Arm_ArmTwist1`, without the
/// rig name and ` (Bind)`); empty when unknown. An error says why the
/// whole rig can't be rebuilt (LAR-Q03: it then imports as plain items).
pub fn map(rig: &AcsRig, bind: &BTreeSet<String>) -> Result<Mapped, String> {
    let mut notes = rig.skipped.clone();
    if rig.preset_id == RETARGET_PRESET {
        notes.push(
            "a Retarget Biped, built as our Biped until Auto Rig has its own (LAR-Q02)".into(),
        );
    }
    let target = TARGETS
        .iter()
        .find(|t| {
            let list = (t.modules)();
            t.required.iter().all(|r| {
                rig.modules.iter().any(|m| {
                    counterpart(m).is_some_and(|((n, _), _)| n == *r)
                        && list
                            .iter()
                            .any(|o| o.name == *r && compatible(&o.kind, &m.kind))
                })
            })
        })
        .ok_or_else(|| unsupported(rig))?;
    let list = (target.modules)();
    let options = options(rig, bind, &mut notes);
    let roles: BTreeMap<String, String> = acs3_biped::guides(options.spine)
        .into_iter()
        .map(|(role, _, _)| (acs3_biped::base_name(&role), role))
        .collect();
    let mut kept: BTreeSet<String> = BTreeSet::new();
    let mut guides = Vec::new();
    for m in &rig.modules {
        let Some(ours) = match_module(&list, m, &mut notes) else {
            continue;
        };
        kept.insert(ours.id());
        for g in rig.guides.iter().filter(|g| g.module == m.item) {
            place_guide(m, ours, g, &roles, &mut guides, &mut notes);
        }
        finger_segments(rig, m, ours, &mut notes);
    }
    let (mut modules, dropped) = keep_modules(&list, &kept, &mut notes);
    crate::rigging::acs3_root_motion::import_option(&mut modules, bind);
    let dropped_guides = roles
        .values()
        .filter(|r| dropped.iter().any(|d| module_of(r) == *d))
        .cloned()
        .collect();
    Ok(Mapped {
        name: rig.name.clone(),
        alternate_names: rig.alternate_names,
        colour_scheme: rig.colour_scheme,
        preset: target.preset,
        modules,
        options,
        guides,
        dropped_guides,
        notes,
    })
}

/// Why rig `rig` has no template: the module kinds we can't build.
fn unsupported(rig: &AcsRig) -> String {
    let kinds: BTreeSet<&str> = rig
        .modules
        .iter()
        .filter(|m| m.kind != BASE)
        .map(|m| m.kind.as_str())
        .collect();
    format!(
        "ACS3 rig {} isn't a Biped (modules: {}); imported as plain items until Auto Rig has its kind",
        rig.name,
        kinds.into_iter().collect::<Vec<_>>().join(", ")
    )
}

/// `arm.L.forearm` → `arm.L`.
fn module_of(role: &str) -> &str {
    role.rsplit_once('.').map_or(role, |(m, _)| m)
}

/// Records guide `g` of module `m` (built as `ours`) at its world place.
fn place_guide(
    m: &AcsModule,
    ours: &ModuleInstance,
    g: &AcsGuide,
    roles: &BTreeMap<String, String>,
    guides: &mut Vec<(String, DVec3)>,
    notes: &mut Vec<String>,
) {
    let at = g.world.w_axis.truncate();
    match guide_role(m, ours, &g.piece, roles) {
        Some(role) if roles.values().any(|r| *r == role) => guides.push((role, at)),
        // A tied guide sits on another guide (LAR-04): our joint for it
        // is made from that one.
        _ if g.tied_to.is_some() => {}
        _ => notes.push(format!("{}_{}: guide not used", m.name, g.piece)),
    }
}

/// G5: our fingers have three segments.
fn finger_segments(rig: &AcsRig, m: &AcsModule, ours: &ModuleInstance, notes: &mut Vec<String>) {
    const OUR_FINGER_SEGMENTS: u32 = 3;
    if m.kind == FK_CHAIN && ours.owner.is_some() {
        let n = guide_count(rig, m, "Seg");
        if n != OUR_FINGER_SEGMENTS {
            notes.push(format!(
                "{}: {n} segments, built with {OUR_FINGER_SEGMENTS} (G5)",
                m.name
            ));
        }
    }
}

/// Our list without the modules the file doesn't have (and whatever is
/// plugged into or owned by them), and the ids left out.
fn keep_modules(
    list: &[ModuleInstance],
    kept: &BTreeSet<String>,
    notes: &mut Vec<String>,
) -> (Vec<ModuleInstance>, Vec<String>) {
    let mut out: Vec<ModuleInstance> = list
        .iter()
        .filter(|m| kept.contains(&m.id()))
        .cloned()
        .collect();
    // A module whose plug or owner went goes too.
    loop {
        let ids: BTreeSet<String> = out.iter().map(ModuleInstance::id).collect();
        let before = out.len();
        out.retain(|m| {
            m.plug.as_ref().is_none_or(|p| ids.contains(&p.module))
                && m.owner.as_ref().is_none_or(|o| ids.contains(o))
        });
        if out.len() == before {
            break;
        }
    }
    let dropped: Vec<String> = list
        .iter()
        .map(ModuleInstance::id)
        .filter(|id| !out.iter().any(|m| m.id() == *id))
        .collect();
    if !dropped.is_empty() {
        notes.push(format!(
            "not in the file, left out of the rig: {}",
            dropped.join(", ")
        ));
    }
    (out, dropped)
}

/// How close a left guide and its mirrored right twin must be for the
/// rebuilt rig to keep symmetry on (in scene units; ACS3 stores both
/// sides, so a hand-edited rig can differ).
const SYMMETRY_TOLERANCE: f64 = 1e-4;

/// The reference size that best fits the template to the file's guides
/// (least squares of the template's fractions onto the world places).
fn reference_size(mapped: &Mapped) -> f64 {
    let template: BTreeMap<String, DVec3> = acs3_biped::guides(mapped.options.spine)
        .into_iter()
        .map(|(role, _, at)| (role, at))
        .collect();
    let (mut tf, mut tt) = (0., 0.);
    for (role, at) in &mapped.guides {
        if let Some(t) = template.get(role) {
            tf += t.dot(*at);
            tt += t.length_squared();
        }
    }
    /// Our template's own height, for a file with no usable guide.
    const FALLBACK_HEIGHT: f64 = 1.8;
    let s = tf / tt;
    if s.is_finite() && s > 0. {
        s
    } else {
        FALLBACK_HEIGHT
    }
}

/// Whether every left guide mirrors its right twin.
fn symmetric(mapped: &Mapped) -> bool {
    mapped.guides.iter().all(|(role, at)| {
        if cr::side_of(role) != Side::Left {
            return true;
        }
        let twin = cr::twin_role(role);
        mapped
            .guides
            .iter()
            .find(|(r, _)| *r == twin)
            .is_none_or(|(_, t)| (DVec3::new(-t.x, t.y, t.z) - *at).length() < SYMMETRY_TOLERANCE)
    })
}

/// LAR-05: builds `mapped` in `scene` as an Auto Rig: the template, its
/// options and module list, every guide at the file's place, then the
/// skeleton and controllers. The rig is left in the Animate context.
/// Returns its root.
pub fn build(scene: &mut Scene, mapped: &Mapped) -> crate::Result<u64> {
    let size = reference_size(mapped);
    let root = cr::add_biped(scene, mapped.preset, &mapped.name, DVec3::ZERO, size)?;
    let preset_list = TARGETS
        .iter()
        .find(|t| t.preset == mapped.preset)
        .map(|t| (t.modules)());
    {
        let rig = scene.character_rig_mut(root).expect("just made");
        rig.options = mapped.options;
        rig.symmetry = symmetric(mapped);
        if preset_list.as_ref() != Some(&mapped.modules) {
            rig.modules = Some(mapped.modules.clone());
        }
    }
    cr::sync_serial_guides(scene, root)?;
    drop_guides(scene, root, &mapped.dropped_guides)?;
    let rig = scene.character_rig(root).expect("just made").clone();
    // Parents first, so a child placed later isn't moved by its parent.
    for part in &rig.guides {
        if let Some((_, at)) = mapped.guides.iter().find(|(r, _)| *r == part.role) {
            cr::set_world_pos(scene, part.item, *at)?;
        }
    }
    cr::build_skeleton(scene, root)?;
    acs3_naming::apply_imported_schemes(scene, root, mapped.alternate_names, mapped.colour_scheme);
    if let Some(rig) = scene.character_rig_mut(root) {
        rig.context = RigContext::Animate;
    }
    Ok(root)
}

/// Deletes the guides of modules left out of the rig.
fn drop_guides(scene: &mut Scene, root: u64, roles: &[String]) -> crate::Result<()> {
    let rig = scene.character_rig(root).expect("just made").clone();
    let items: Vec<u64> = rig
        .guides
        .iter()
        .filter(|p| roles.contains(&p.role))
        .map(|p| p.item)
        .collect();
    if items.is_empty() {
        return Ok(());
    }
    scene.delete_items(&items, crate::item_delete::ChildrenOnDelete::Delete)?;
    let gone: BTreeSet<u64> = items.into_iter().collect();
    let rig = scene.character_rig_mut(root).expect("just made");
    rig.guides.retain(|p| !gone.contains(&p.item));
    Ok(())
}

/// The ACS3 rigs of a file, planned before the scene is made.
#[derive(Default)]
pub(super) struct Plan {
    rigs: Vec<Mapped>,
}

/// The rig name an item belongs to (`Bolo__Left.Arm (Module)` → `Bolo`).
fn rig_name(name: &str) -> Option<&str> {
    name.split_once("__").map(|(rig, _)| rig)
}

/// What the plan reads of a file item; both LXO readers' items have it.
pub(super) trait FileItem {
    fn name(&self) -> &str;
    fn kind(&self) -> &str;
    /// The items its links point at.
    fn targets(&self) -> Vec<u32>;
    /// Whether its ITAG `RSST` is `rig` (an ACS3 rig assembly).
    fn tagged_rig(&self) -> bool;
    /// Forgets its links to `gone`.
    fn drop_links(&mut self, gone: &BTreeSet<u32>);
}

impl FileItem for RawItem {
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> &str {
        &self.kind
    }
    fn targets(&self) -> Vec<u32> {
        self.links.iter().map(|(_, t, _)| *t).collect()
    }
    fn tagged_rig(&self) -> bool {
        self.tags.get("RSST").is_some_and(|t| t == "rig")
    }
    fn drop_links(&mut self, gone: &BTreeSet<u32>) {
        self.links.retain(|(_, t, _)| !gone.contains(t));
    }
}

impl FileItem for super::decode::Item {
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> &str {
        &self.kind
    }
    fn targets(&self) -> Vec<u32> {
        self.links.iter().map(|(_, t, _)| *t).collect()
    }
    fn tagged_rig(&self) -> bool {
        self.tags
            .iter()
            .any(|t| &t.id == b"RSST" && t.value == "rig")
    }
    fn drop_links(&mut self, gone: &BTreeSet<u32>) {
        self.links.retain(|(_, t, _)| !gone.contains(t));
    }
}

/// LAR-01..03: reads the file's ACS3 rigs (`bytes`) and drops from
/// `items` every item of each rig that will be rebuilt, so the generic
/// import never sees it; rigs that can't be rebuilt stay as plain items.
/// Leftover rig assemblies (an `RSST=rig` group with no rig root) are
/// dropped too. Everything is noted in `report`.
pub(super) fn plan<I: FileItem>(
    bytes: &[u8],
    items: &mut BTreeMap<u32, I>,
    report: &mut Report,
) -> Plan {
    if !items
        .values()
        .any(|i| i.kind() == "rs.root" || i.tagged_rig())
    {
        return Plan::default();
    }
    let rigs = match super::acs3_rig_read::read(bytes) {
        Ok(rigs) => rigs,
        Err(e) => {
            report.notes.push(format!(
                "ACS3 rig data unreadable ({e}); imported as plain items"
            ));
            return Plan::default();
        }
    };
    let mut plan = Plan::default();
    let mut drop_names: BTreeSet<String> = BTreeSet::new();
    let mut alternate = BTreeSet::new();
    for rig in &rigs {
        let bind = bind_joints(items, &rig.name, rig.alternate_names);
        match map(rig, &bind) {
            Ok(mapped) => {
                drop_names.insert(rig.name.clone());
                if rig.alternate_names {
                    alternate.insert(rig.name.clone());
                }
                plan.rigs.push(mapped);
            }
            Err(why) => report.notes.push(why),
        }
    }
    // LAR-03: a rig assembly left behind by a rig that is gone.
    let roots: BTreeSet<&str> = rigs.iter().map(|r| r.name.as_str()).collect();
    let leftovers: BTreeSet<String> = items
        .values()
        .filter(|i| i.tagged_rig() && i.kind() != "rs.root")
        .filter_map(|i| rig_name(i.name()))
        .filter(|n| !roots.contains(n))
        .map(str::to_string)
        .collect();
    for name in &leftovers {
        report.notes.push(format!(
            "ACS3 rig assembly {name} has no rig (left over from an older rig); skipped"
        ));
    }
    drop_names.extend(leftovers);
    let dropped = strip(items, &drop_names, &alternate);
    if dropped > 0 {
        report.notes.push(format!(
            "{dropped} ACS3 rig items (internal wiring) replaced by the rebuilt Auto Rig"
        ));
    }
    plan
}

/// The local names of rig `rig`'s bind joints.
fn bind_joints<I: FileItem>(
    items: &BTreeMap<u32, I>,
    rig: &str,
    alternate: bool,
) -> BTreeSet<String> {
    let prefix = format!("{rig}__");
    items
        .values()
        .filter_map(|i| {
            let normalized = alternate
                .then(|| acs3_naming::standard_lxo_name(i.name(), rig))
                .flatten();
            normalized
                .as_deref()
                .unwrap_or(i.name())
                .strip_prefix(&prefix)?
                .strip_suffix(" (Bind)")
                .map(str::to_owned)
        })
        .collect()
}

/// Kinds that are the scene's own content, never rig wiring: the drop
/// stops at them (a bound mesh links to the rig's influences).
fn content(kind: &str) -> bool {
    super::phase1::scene_kind(kind) || matches!(kind, "environment" | "polyRender" | "scene")
}

/// Transform items (`xfrmCore`) belong to whatever they move.
fn transform(kind: &str) -> bool {
    matches!(
        kind,
        "translation" | "rotation" | "scale" | "transform" | "shear"
    )
}

/// LAR-02: drops every item of the rigs named `rigs`: their named items,
/// then everything linked to a dropped item, either way, that isn't the
/// scene's own content (influences, channel modifiers, assemblies,
/// constraints, the rig's groups). A transform item of content stays.
/// The survivors' links to dropped items go too. Returns how many went.
fn strip<I: FileItem>(
    items: &mut BTreeMap<u32, I>,
    rigs: &BTreeSet<String>,
    alternate: &BTreeSet<String>,
) -> usize {
    if rigs.is_empty() {
        return 0;
    }
    let mut next: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (id, i) in items.iter() {
        for t in i.targets() {
            next.entry(*id).or_default().push(t);
            next.entry(t).or_default().push(*id);
        }
    }
    let belongs = |name: &str| {
        rig_name(name).is_some_and(|r| rigs.contains(r))
            || alternate
                .iter()
                .any(|r| acs3_naming::standard_lxo_name(name, r).is_some())
    };
    let keeps = |id: u32| -> bool {
        let Some(i) = items.get(&id) else {
            return true;
        };
        if belongs(i.name()) {
            return false;
        }
        content(i.kind())
            || (transform(i.kind())
                && i.targets().iter().any(|t| {
                    items
                        .get(t)
                        .is_some_and(|t| content(t.kind()) && !belongs(t.name()))
                }))
    };
    let mut gone: BTreeSet<u32> = items
        .iter()
        .filter(|(_, i)| belongs(i.name()))
        .map(|(id, _)| *id)
        .collect();
    let mut todo: Vec<u32> = gone.iter().copied().collect();
    while let Some(id) = todo.pop() {
        for &n in next.get(&id).map_or(&[][..], Vec::as_slice) {
            if !gone.contains(&n) && !keeps(n) {
                gone.insert(n);
                todo.push(n);
            }
        }
    }
    items.retain(|id, _| !gone.contains(id));
    for i in items.values_mut() {
        i.drop_links(&gone);
    }
    gone.len()
}

/// After `plan` on a format 2-4 file: what the older reader holds about
/// dropped items goes too (it expects every reference to resolve).
pub(super) fn prune_legacy(raw: &mut super::decode::Raw<'_>) {
    let ids: BTreeSet<u32> = raw.items.keys().copied().collect();
    for a in &mut raw.actions {
        a.values.retain(|v| ids.contains(&v.0));
        a.gradients.retain(|g| ids.contains(&g.0));
        a.strings.retain(|s| ids.contains(&s.owner));
        a.owners.retain(|o| ids.contains(o));
    }
    raw.envelope_references.retain(|r| ids.contains(&r.owner));
    raw.sizes.retain(|s| ids.contains(&s.owner));
    raw.unreadable.retain(|(owner, _)| ids.contains(owner));
}

/// Builds the planned rigs in the imported scene and lists what was left
/// out (LAR-05, LAR-11). A rig that fails to build is noted and skipped;
/// the rest of the scene stays.
pub(super) fn rebuild(candidate: &mut Candidate, plan: Plan) {
    let selection = candidate.scene.selection.clone();
    for mapped in &plan.rigs {
        let before = candidate.scene.clone();
        let built = build(&mut candidate.scene, mapped).and_then(|_| {
            candidate.scene.validate_for_import().map_err(|e| match e {
                crate::scene::SceneValidationError::FiniteTransformRange(d)
                | crate::scene::SceneValidationError::Other(d) => d,
            })
        });
        let notes = &mut candidate.report.notes;
        match built {
            Ok(()) => notes.extend(
                mapped
                    .notes
                    .iter()
                    .map(|n| format!("ACS3 rig {}: {n}", mapped.name)),
            ),
            Err(e) => {
                candidate.scene = before;
                notes.push(format!("ACS3 rig {} not rebuilt: {e}", mapped.name));
            }
        }
    }
    candidate.scene.selection = selection;
}
