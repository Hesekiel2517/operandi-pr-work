//! `item.channel` table for a Locator's or Group Locator's Display Size
//! and Shape settings (locator_shape.rs; docs/COMMAND_REGISTRY.md, "How to
//! add channels"). The names are the script names LS-03 lists, so scripts
//! carry over (LS-08). Every set is one `Command::EditLocatorShape` (one
//! undo step). Plain settings for now: animating them waits for the
//! channel/keyframe work (LS-Q2).
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::render::locator_shape::{AXIS_NAMES, CustomShape, DrawShape, LocatorShape, ShapeStyle};
use crate::{Command, Scene};

fn has_shape(scene: &Scene, target: Target) -> bool {
    matches!(target, Target::Item(id) if scene.item(id).is_some_and(|i| i.has_locator_shape()))
}

fn shape(scene: &Scene, target: Target) -> Option<LocatorShape> {
    match target {
        Target::Item(id) => scene
            .item(id)
            .filter(|i| i.has_locator_shape())
            .map(|i| i.locator_shape()),
        _ => None,
    }
}

/// The command that sets `target`'s settings to `edit` of them.
fn edit(
    scene: &Scene,
    target: Target,
    edit: impl FnOnce(&mut LocatorShape) -> Result<()>,
) -> Result<Command> {
    let Target::Item(item) = target else {
        return Err("Not a Locator".into());
    };
    let mut s = shape(scene, target).ok_or("Not a Locator or Group Locator")?;
    edit(&mut s)?;
    s.validate()?;
    Ok(Command::EditLocatorShape {
        item,
        shape: Box::new(s),
    })
}

fn float(v: ChannelValue) -> Result<f64> {
    match v {
        ChannelValue::Float(f) => Ok(f),
        ChannelValue::Int(i) => Ok(i as f64),
        _ => Err("Expected a number".into()),
    }
}

fn boolean(v: ChannelValue) -> Result<bool> {
    match v {
        ChannelValue::Bool(b) => Ok(b),
        _ => Err("Expected true or false".into()),
    }
}

fn choice(v: ChannelValue, count: usize) -> Result<usize> {
    match v {
        ChannelValue::Enum(i) if i < count => Ok(i),
        _ => Err("Expected one of the names".into()),
    }
}

/// A plain number setting.
macro_rules! number {
    ($name:literal, $ty:ident, $field:ident) => {
        Channel {
            name: $name,
            ty: ChannelType::$ty,
            applies: has_shape,
            get: |s, t| shape(s, t).map(|v| ChannelValue::Float(v.$field)),
            set: |s, t, x| edit(s, t, |v| Ok(v.$field = float(x)?)),
        }
    };
}

/// An on/off setting.
macro_rules! flag {
    ($name:literal, $field:ident) => {
        Channel {
            name: $name,
            ty: ChannelType::Bool,
            applies: has_shape,
            get: |s, t| shape(s, t).map(|v| ChannelValue::Bool(v.$field)),
            set: |s, t, x| edit(s, t, |v| Ok(v.$field = boolean(x)?)),
        }
    };
}

/// One component (`$k`) of a distance vector.
macro_rules! component {
    ($name:literal, $field:ident, $k:literal) => {
        Channel {
            name: $name,
            ty: ChannelType::Distance,
            applies: has_shape,
            get: |s, t| shape(s, t).map(|v| ChannelValue::Float(v.$field[$k])),
            set: |s, t, x| edit(s, t, |v| Ok(v.$field[$k] = float(x)?)),
        }
    };
}

/// The settings' channels, in panel order (LS-03).
pub(crate) static ITEM: &[Channel] = &[
    number!("size", Float, display_size),
    Channel {
        name: "drawShape",
        ty: ChannelType::Enum(DrawShape::NAMES),
        applies: has_shape,
        get: |s, t| {
            shape(s, t).map(|v| {
                ChannelValue::Enum(
                    DrawShape::ALL
                        .iter()
                        .position(|d| *d == v.draw_shape)
                        .unwrap_or(0),
                )
            })
        },
        set: |s, t, x| {
            edit(s, t, |v| {
                v.draw_shape = DrawShape::ALL[choice(x, DrawShape::ALL.len())?];
                Ok(())
            })
        },
    },
    Channel {
        name: "isStyle",
        ty: ChannelType::Enum(ShapeStyle::NAMES),
        applies: has_shape,
        get: |s, t| {
            shape(s, t).map(|v| {
                ChannelValue::Enum(
                    ShapeStyle::ALL
                        .iter()
                        .position(|d| *d == v.style)
                        .unwrap_or(0),
                )
            })
        },
        set: |s, t, x| {
            edit(s, t, |v| {
                v.style = ShapeStyle::ALL[choice(x, ShapeStyle::ALL.len())?];
                Ok(())
            })
        },
    },
    Channel {
        name: "isShape",
        ty: ChannelType::Enum(CustomShape::NAMES),
        applies: has_shape,
        get: |s, t| shape(s, t).map(|v| ChannelValue::Enum(v.shape.index())),
        set: |s, t, x| {
            edit(s, t, |v| {
                v.shape = CustomShape::ALL[choice(x, CustomShape::ALL.len())?];
                Ok(())
            })
        },
    },
    flag!("isSolid", solid),
    flag!("isAlign", align),
    Channel {
        name: "isAxis",
        ty: ChannelType::Enum(AXIS_NAMES),
        applies: has_shape,
        get: |s, t| shape(s, t).map(|v| ChannelValue::Enum(v.axis)),
        set: |s, t, x| {
            edit(s, t, |v| {
                v.axis = choice(x, AXIS_NAMES.len())?;
                Ok(())
            })
        },
    },
    component!("isOffset.X", offset, 0),
    component!("isOffset.Y", offset, 1),
    component!("isOffset.Z", offset, 2),
    component!("isSize.X", size, 0),
    component!("isSize.Y", size, 1),
    component!("isSize.Z", size, 2),
    number!("isRadius", Distance, radius),
];
