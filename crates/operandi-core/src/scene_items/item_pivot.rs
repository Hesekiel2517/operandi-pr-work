//! An item's pivot as entries of its transform stack (#1074, ITS-10..15).
//!
//! The pivot is a point of the item, in the item's own coordinates, with a
//! turn of its own. The item's Rotation and Scale happen about it. Six rows
//! of the stack (transform_stack.rs) make that so:
//!
//! ```text
//! Pivot Position Compensation
//! Pivot Position
//! Position
//! Pivot Rotation Compensation
//! Pivot Rotation
//! Rotation
//! Pivot Rotation Inverse
//! Scale
//! Pivot Position Inverse
//! ```
//!
//! The position rows appear when the pivot is first moved, the rotation rows
//! when it is first turned (ITS-04, ITS-10, ITS-11). An Inverse row has no
//! values: it always undoes its partner (ITS-12). A tilted pivot tilts the
//! axes Rotation turns about, but Scale stays along the item's own axes
//! (ITS-14): the Rotation Inverse sits above Scale.
use super::scene::RotationOrder;
use super::transform_stack::{StackKind, StackSlot, TransformStack};
use crate::{Result, Scene};
use glam::{DMat3, DMat4, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The values of an item's pivot rows. Turns are radians.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pivot {
    /// The pivot point, in the item's own coordinates (ITS-13).
    #[serde(default)]
    pub position: DVec3,
    #[serde(default)]
    pub rotation: DVec3,
    /// What keeps the item still when the pivot moves (ITS-20).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub position_compensation: DVec3,
    /// What keeps the item still when the pivot turns (ITS-22).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation_compensation: DVec3,
    /// The order both turns' angles apply in: ZXY (measured with ITS-22),
    /// or ZYX for a pivot from before native version 180, so its angles and
    /// their keys keep their meaning.
    #[serde(default = "turn_order", skip_serializing_if = "is_turn_order")]
    pub order: RotationOrder,
}

fn turn_order() -> RotationOrder {
    RotationOrder::Zxy
}

fn is_turn_order(order: &RotationOrder) -> bool {
    *order == turn_order()
}

impl Default for Pivot {
    fn default() -> Self {
        Self {
            position: DVec3::ZERO,
            rotation: DVec3::ZERO,
            position_compensation: DVec3::ZERO,
            rotation_compensation: DVec3::ZERO,
            order: turn_order(),
        }
    }
}

fn is_zero(v: &DVec3) -> bool {
    *v == DVec3::ZERO
}

impl Pivot {
    fn uses_position_rows(&self) -> bool {
        self.position != DVec3::ZERO || self.position_compensation != DVec3::ZERO
    }

    fn uses_rotation_rows(&self) -> bool {
        self.rotation != DVec3::ZERO || self.rotation_compensation != DVec3::ZERO
    }

    /// The axes the item's Rotation values turn about, in its parent's
    /// space.
    pub fn axes(&self) -> DMat3 {
        DMat3::from_quat(self.order.quat(self.rotation_compensation) * self.turn())
    }

    /// Its Pivot Rotation, as a rotation.
    pub fn turn(&self) -> DQuat {
        self.order.quat(self.rotation)
    }
}

/// Which pivot entry a stack row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PivotRow {
    PositionCompensation,
    Position,
    RotationCompensation,
    Rotation,
    RotationInverse,
    PositionInverse,
}

impl PivotRow {
    pub(crate) fn matrix(self, pivot: &Pivot) -> DMat4 {
        match self {
            Self::PositionCompensation => DMat4::from_translation(pivot.position_compensation),
            Self::Position => DMat4::from_translation(pivot.position),
            Self::RotationCompensation => DMat4::from_quat(pivot.order.quat(pivot.rotation_compensation)),
            Self::Rotation => DMat4::from_quat(pivot.turn()),
            Self::RotationInverse => DMat4::from_quat(pivot.turn().inverse()),
            Self::PositionInverse => DMat4::from_translation(-pivot.position),
        }
    }

    /// Whether the row only turns the item.
    pub(crate) fn turns_only(self) -> bool {
        matches!(
            self,
            Self::RotationCompensation | Self::Rotation | Self::RotationInverse
        )
    }
}

impl TransformStack {
    fn has_row(&self, row: PivotRow) -> bool {
        self.slots.contains(&StackSlot::Pivot(row))
    }

    /// The pivot's values, when the stack has any pivot row.
    pub fn pivot(&self) -> Option<&Pivot> {
        (self.has_row(PivotRow::Position) || self.has_row(PivotRow::Rotation))
            .then_some(&self.pivot)
    }

    /// Sets the pivot's values, adding the rows they need. Rows stay once
    /// they are there, also at zero (as Reset leaves them, ITS-42).
    pub fn set_pivot(&mut self, pivot: Pivot) {
        self.pivot = pivot;
        if pivot.uses_position_rows() && !self.has_row(PivotRow::Position) {
            // Around the whole list, so the pivot is a point of the
            // geometry whatever other entries there are.
            self.slots.splice(
                0..0,
                [PivotRow::PositionCompensation, PivotRow::Position].map(StackSlot::Pivot),
            );
            self.slots.push(StackSlot::Pivot(PivotRow::PositionInverse));
        }
        if pivot.uses_rotation_rows()
            && !self.has_row(PivotRow::Rotation)
            && let Some(at) = self
                .slots
                .iter()
                .position(|s| *s == StackSlot::Primary(StackKind::Rotation))
        {
            self.slots
                .insert(at + 1, StackSlot::Pivot(PivotRow::RotationInverse));
            self.slots.splice(
                at..at,
                [PivotRow::RotationCompensation, PivotRow::Rotation].map(StackSlot::Pivot),
            );
        }
    }
}

impl Scene {
    /// Item `id`'s pivot values, when it has a pivot of its own.
    pub fn pivot_of(&self, id: u64) -> Option<Pivot> {
        self.item(id)?.transform_stack.as_ref()?.pivot().copied()
    }

    /// Sets item `id`'s pivot values and nothing else: the item moves when
    /// the placement they make differs.
    pub fn set_pivot_of(&mut self, id: u64, pivot: Pivot) -> Result<()> {
        if self.pivot_of(id).unwrap_or_default() == pivot {
            return Ok(());
        }
        let item = self.item_mut(id).ok_or("Missing item")?;
        item.transform_stack
            .get_or_insert_with(Default::default)
            .set_pivot(pivot);
        Ok(())
    }

    /// Pivots from before native version 180 were kept with the rig, by
    /// item, and scaled the item along the pivot's tilted axes. They become
    /// stack rows; an item that a tilted pivot scaled unevenly gets channels
    /// that place it as before. When its Rotation or Scale is animated they
    /// stay as they were: no one set of channels fits every frame.
    pub(crate) fn adopt_rig_pivots(&mut self) {
        let pivots: BTreeMap<u64, Pivot> = std::mem::take(&mut self.animation.rig.old_pivots);
        for (id, mut pivot) in pivots {
            let turns = pivot.rotation != DVec3::ZERO
                || self
                    .animation
                    .item_channels(id)
                    .any(|(key, _)| key.channel.starts_with(PIVOT_TURN));
            if !turns {
                pivot.order = turn_order();
            }
            let animated = self.animation.item_channels(id).any(|(key, channel)| {
                !channel.curve.is_empty()
                    && key
                        .transform_part()
                        .is_some_and(|(group, _)| group != "pos")
            });
            let Some(item) = self.item_mut(id) else {
                continue;
            };
            let own = item.placement_matrix();
            item.transform_stack
                .get_or_insert_with(Default::default)
                .set_pivot(pivot);
            if animated || pivot.rotation == DVec3::ZERO {
                continue;
            }
            let was = scaled_along_the_pivot(own, &pivot);
            if item.placement_matrix().abs_diff_eq(was, SAME_PLACE) {
                continue;
            }
            if let Some(channels) = item
                .primaries_for_placement(was)
                .ok()
                .and_then(|m| crate::item_shear::from_matrix(m, &item.transform))
            {
                item.transform = channels;
            }
        }
    }
}

/// What the names of the Pivot Rotation channels start with.
const PIVOT_TURN: &str = "pivot.rot.";

/// Two placements closer than this are the same: double-precision roundoff.
const SAME_PLACE: f64 = 1e-12;

/// What a rig pivot made of an item's own placement before version 180:
/// T · P · Rp · (R · S) · Rp⁻¹ · P⁻¹, where `own` = T · R · S.
fn scaled_along_the_pivot(own: DMat4, pivot: &Pivot) -> DMat4 {
    let axes = DMat3::from_quat(pivot.turn());
    let linear = axes * DMat3::from_mat4(own) * axes.transpose();
    let at = own.w_axis.truncate() + pivot.position - linear * pivot.position;
    crate::item_shear::placed(linear, at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Transform;

    const TOLERANCE: f64 = 1e-9;

    fn rows(stack: &TransformStack) -> Vec<StackSlot> {
        stack.slots.clone()
    }

    fn tilted() -> Pivot {
        Pivot {
            position: DVec3::new(0.5, -0.25, 1.),
            rotation: DVec3::new(0.3, 0.8, -0.4),
            ..Default::default()
        }
    }

    fn posed() -> Transform {
        Transform {
            translation: DVec3::new(1., 2., 3.),
            rotation: DVec3::new(0.3, -0.7, 1.1),
            scale: DVec3::new(2., 0.5, 1.5),
            ..Default::default()
        }
    }

    #[test]
    fn the_rows_come_in_the_measured_order() {
        use PivotRow as P;
        use StackKind::{Position, Rotation, Scale};
        use StackSlot::{Pivot as Row, Primary};
        let mut stack = TransformStack::default();
        stack.set_pivot(Pivot {
            position: DVec3::X,
            ..Default::default()
        });
        // ITS-10.
        assert_eq!(
            rows(&stack),
            [
                Row(P::PositionCompensation),
                Row(P::Position),
                Primary(Position),
                Primary(Rotation),
                Primary(Scale),
                Row(P::PositionInverse),
            ]
        );
        stack.set_pivot(tilted());
        // ITS-11.
        assert_eq!(
            rows(&stack),
            [
                Row(P::PositionCompensation),
                Row(P::Position),
                Primary(Position),
                Row(P::RotationCompensation),
                Row(P::Rotation),
                Primary(Rotation),
                Row(P::RotationInverse),
                Primary(Scale),
                Row(P::PositionInverse),
            ]
        );
    }

    #[test]
    fn rotation_and_scale_keep_the_pivot_point_and_scale_follows_the_item() {
        let mut stack = TransformStack::default();
        stack.set_pivot(tilted());
        let t = posed();
        let m = stack.matrix(&t);
        // ITS-15: the pivot point only takes the Position.
        let at = m.transform_point3(tilted().position);
        assert!(at.abs_diff_eq(t.translation + tilted().position, TOLERANCE));
        // ITS-14: an unturned item under a tilted pivot scales along its
        // own axes, so nothing leans.
        let scaled = Transform {
            rotation: DVec3::ZERO,
            ..t
        };
        let linear = DMat3::from_mat4(stack.matrix(&scaled));
        assert!(linear.abs_diff_eq(DMat3::from_diagonal(scaled.scale), TOLERANCE));
    }

    #[test]
    fn a_placement_gives_back_the_channels_under_a_tilted_pivot() {
        let mut stack = TransformStack::default();
        stack.set_pivot(Pivot {
            position_compensation: DVec3::new(3., 0., -1.),
            rotation_compensation: DVec3::new(-0.2, 0.1, 0.9),
            ..tilted()
        });
        let t = Transform {
            shear: DVec3::new(0.2, 0., -0.1),
            ..posed()
        };
        let got = stack.primaries_for(&t, stack.matrix(&t)).unwrap();
        assert!(got.abs_diff_eq(t.matrix(), TOLERANCE));
        // From another pose.
        let got = stack
            .primaries_for(&Transform::default(), stack.matrix(&t))
            .unwrap();
        assert!(got.abs_diff_eq(t.matrix(), TOLERANCE));
    }

    #[test]
    fn an_old_tilted_pivot_places_its_item_as_before() {
        let old = Pivot {
            order: RotationOrder::Zyx,
            ..tilted()
        };
        let mut scene = Scene::default();
        let id = scene.add_locator().unwrap();
        scene.item_mut(id).unwrap().transform = posed();
        let was = scaled_along_the_pivot(posed().matrix(), &old);
        scene.animation.rig.old_pivots.insert(id, old);
        scene.adopt_rig_pivots();
        assert!(scene.animation.rig.old_pivots.is_empty());
        assert_eq!(scene.pivot_of(id), Some(old));
        assert!(
            scene
                .world_matrix(id)
                .unwrap()
                .abs_diff_eq(was, TOLERANCE)
        );
    }
}
