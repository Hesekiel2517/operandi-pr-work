//! UIC-139, 141, 150–151: scene roles keep the same art across lists.
//! Selection and user colours belong to the row, never the type icon.
use crate::{camera_light_ui::LocatorGlyph, icons::Icon, tree_list::RowIcon};
use operandi_core::{
    Item, camera_light::LightKind, duplication::generator::GeneratorKind,
    item_list::AddItemKind as Kind,
};

pub(crate) fn add_icon(kind: Kind) -> Icon {
    match kind {
        Kind::ArrayGenerator => Icon::ListArrayGenerator,
        Kind::Backdrop => Icon::ListBackdrop,
        Kind::Camera => Icon::ListCamera,
        Kind::CurveGenerator => Icon::ListCurveGenerator,
        Kind::Environment => Icon::TreeEnvironment,
        Kind::GroupLocator => Icon::ListGroupLocator,
        Kind::Light(light) => match light {
            LightKind::Area => Icon::ListAreaLight,
            LightKind::Cylinder => Icon::ListCylinderLight,
            LightKind::Directional => Icon::ListDirectionalLight,
            LightKind::Dome => Icon::ListDomeLight,
            LightKind::Mesh => Icon::ListMeshLight,
            LightKind::Photometric => Icon::ListPhotometricLight,
            LightKind::Point => Icon::ListPointLight,
            LightKind::Portal => Icon::ListPortal,
            LightKind::Spot => Icon::ListSpotLight,
        },
        Kind::Locator => Icon::ListLocator,
        Kind::Mesh => Icon::ListMesh,
        Kind::Muscle => Icon::ListMuscle,
        Kind::PointShade => Icon::ListPointShade,
        Kind::PointTransform => Icon::ListPointTransform,
        Kind::PushApart => Icon::ListPushApart,
        Kind::Replicator => Icon::ListInstancer,
        Kind::Splats => Icon::ListGaussianSplats,
        Kind::StitchGenerator => Icon::ListStitchGenerator,
        Kind::SurfaceGenerator => Icon::ListSurfaceGenerator,
        Kind::Volume => Icon::ListVdbVolume,
    }
}

/// Skin has its own row (SK-36). Don't generate operation labels just to test for a gear.
pub(crate) fn has_stack(item: &Item) -> bool {
    item.mesh_stack.as_ref().is_some_and(|stack| {
        stack
            .ops
            .iter()
            .any(|op| op.kind.type_id() != operandi_core::skin::SKIN_OP)
    })
}

/// What an item is, for its icon and its type name.
enum Role {
    Effector,
    Falloff,
    /// The two texture locators draw their glyph, not a picture.
    Texture(LocatorGlyph),
    Instance,
    /// Any other item without a mesh.
    Other,
    MeshWithStack,
    Listed(Kind),
}

fn role(item: &Item) -> Role {
    // An effector can also be a locator. Classify the more specific role first.
    if item.is_effector() {
        return Role::Effector;
    }
    if item.is_falloff() {
        return Role::Falloff;
    }
    Role::Listed(match LocatorGlyph::of(item) {
        Some(glyph @ (LocatorGlyph::TextureGroup | LocatorGlyph::TextureLocator)) => {
            return Role::Texture(glyph);
        }
        Some(LocatorGlyph::Camera) => Kind::Camera,
        Some(LocatorGlyph::Light(kind)) => Kind::Light(kind),
        Some(LocatorGlyph::GroupLocator) => Kind::GroupLocator,
        Some(LocatorGlyph::Locator) => Kind::Locator,
        None if item.backdrop.is_some() => Kind::Backdrop,
        None if item.environment.is_some() => Kind::Environment,
        None if item.volume.is_some() => Kind::Volume,
        None if item.splats.is_some() => Kind::Splats,
        None if item.replicator.is_some() => Kind::Replicator,
        None if item.push_apart.is_some() => Kind::PushApart,
        None if let Some(op) = &item.point_op => match op.kind {
            operandi_core::duplication::point_op::OpKind::Transform(_) => Kind::PointTransform,
            operandi_core::duplication::point_op::OpKind::Shade(_) => Kind::PointShade,
        },
        None if let Some(generator) = &item.generator => match generator.kind {
            GeneratorKind::Surface => Kind::SurfaceGenerator,
            GeneratorKind::Curve => Kind::CurveGenerator,
            GeneratorKind::Array => Kind::ArrayGenerator,
            GeneratorKind::Stitch => Kind::StitchGenerator,
        },
        None if item.instance_of.is_some() => return Role::Instance,
        None if operandi_core::muscle::is_muscle(item) => Kind::Muscle,
        None if !item.is_mesh() => return Role::Other,
        None if has_stack(item) => return Role::MeshWithStack,
        None => Kind::Mesh,
    })
}

pub(crate) fn row_icon(item: &Item) -> RowIcon {
    RowIcon::Icon(match role(item) {
        Role::Effector => Icon::ListEffector,
        Role::Falloff => Icon::ListFalloff,
        Role::Texture(glyph) => return RowIcon::Locator(glyph),
        Role::Instance => Icon::ListMeshInstance,
        Role::Other => Icon::Cube,
        Role::MeshWithStack => Icon::ListMeshStack,
        Role::Listed(kind) => add_icon(kind),
    })
}

/// The item's type in words, as Find shows and searches it.
pub(crate) fn type_name(item: &Item) -> &'static str {
    match role(item) {
        Role::Effector => "Effector",
        Role::Falloff => "Falloff",
        Role::Texture(LocatorGlyph::TextureGroup) => "Texture Group",
        Role::Texture(_) => "Texture Locator",
        Role::Instance => "Mesh Instance",
        Role::Other => "Item",
        Role::MeshWithStack => "Mesh",
        Role::Listed(kind) => kind.label(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Operandi,
        item_list_ui::{CATEGORIES, TOP, item_catalog},
    };
    use operandi_core::editor::Command;

    #[test]
    fn add_item_and_renamed_scene_rows_share_distinct_artwork() {
        let catalog = item_catalog();
        let mut seen = std::collections::BTreeSet::new();
        for &(label, kind) in TOP
            .iter()
            .chain(CATEGORIES.iter().flat_map(|(_, entries)| entries.iter()))
        {
            let icon = catalog
                .entries
                .iter()
                .find(|e| e.id == kind.key())
                .unwrap()
                .icon
                .unwrap();
            assert!(seen.insert(icon), "{label}");
            assert!(icon.slug().starts_with("item-list-"));
            let mut app = Operandi::empty();
            app.editor.dispatch(Command::AddItem(kind)).unwrap();
            let item = app.editor.scene.active_mut().unwrap();
            item.name = "Bend Effector".into();
            assert_eq!(row_icon(item), RowIcon::Icon(icon), "{label}");
        }
        assert_eq!(seen.len(), catalog.entries.len());
    }
}
