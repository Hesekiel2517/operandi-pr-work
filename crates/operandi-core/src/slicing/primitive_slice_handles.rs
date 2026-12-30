//! What dragging Primitive Slice's handles does to its shape (PSH-02..23,
//! measured 2026-12-29). The viewport finds the handle and how far the
//! pointer went; the sizes and the middle are worked out here.
use crate::{PrimitiveShape, PrimitiveSlice};
use glam::{DVec2, DVec3};

/// Smallest half size or Radius a drag can set, in metres.
pub const MIN_HALF_SIZE: f64 = 1e-4;

/// Where the shape lies in the world: its middle and its own axes, turned
/// by Heading, Pitch and Bank. With clones it's the first one's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeFrame {
    pub center: DVec3,
    pub x: DVec3,
    pub y: DVec3,
    pub normal: DVec3,
}

/// One of the shape's handles. A side or corner is named by its sign along
/// the shape's X and Y (1 or -1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShapeHandle {
    /// The squares left and right: Half Size X (a circle's Radius).
    SideX(f64),
    /// The squares above and below: Half Size Y (a circle's Radius).
    SideY(f64),
    /// The corner brackets.
    Corner(f64, f64),
    /// The middle square: the shape slides in its plane.
    Middle,
    /// The arrows: the shape moves along one of its own directions.
    AlongX,
    AlongY,
    AlongNormal,
}

impl PrimitiveSlice {
    /// `None` until the shape is placed on a face.
    pub fn frame(&self) -> Option<ShapeFrame> {
        let place = self.place?;
        let turn = self.rotation(&place);
        let (x, y) = (turn * place.x_axis, turn * place.y_axis());
        let shift = self.clone_shift();
        Some(ShapeFrame {
            center: place.center - x * shift.x - y * shift.y,
            x,
            y,
            normal: turn * place.normal,
        })
    }

    /// This shape after `handle` was dragged by `delta` (world). `self` is
    /// the shape at the press. `None` until the shape is placed.
    pub fn handle_dragged(&self, handle: ShapeHandle, delta: DVec3) -> Option<Self> {
        let frame = self.frame()?;
        let mut out = self.clone();
        let (hx, hy) = self.half_size();
        let half = DVec2::new(hx.abs(), hy.abs());
        let moved = DVec2::new(delta.dot(frame.x), delta.dot(frame.y));
        let circle = self.shape == PrimitiveShape::Circle;
        let at_least = |v: f64| v.max(MIN_HALF_SIZE);
        let mut center = frame.center;
        match handle {
            // The middle stays, so the other side moves too (PSH-20).
            ShapeHandle::SideX(side) if circle => out.radius = at_least(half.x + side * moved.x),
            ShapeHandle::SideY(side) if circle => out.radius = at_least(half.y + side * moved.y),
            ShapeHandle::SideX(side) => out.half_x = at_least(half.x + side * moved.x),
            ShapeHandle::SideY(side) => out.half_y = at_least(half.y + side * moved.y),
            ShapeHandle::Corner(sx, sy) if circle => {
                // How much further from the middle the bracket went, so it
                // stays with the pointer along its diagonal (PSH-23).
                let corner = DVec2::new(sx, sy) * half;
                let further = (corner + moved).length() - corner.length();
                out.radius = at_least(half.x + further / std::f64::consts::SQRT_2);
            }
            ShapeHandle::Corner(sx, sy) => {
                let sign = DVec2::new(sx, sy);
                let out_by = sign * moved;
                // From the middle the whole drag is half size; else the
                // opposite corner stays and it is shared by both halves.
                let share = if self.edit_from_center { 1. } else { 0.5 };
                let new = (half + out_by * share).max(DVec2::splat(MIN_HALF_SIZE));
                (out.half_x, out.half_y) = (new.x, new.y);
                if !self.edit_from_center {
                    let slide = sign * (new - half);
                    center += frame.x * slide.x + frame.y * slide.y;
                }
            }
            ShapeHandle::Middle => center += frame.x * moved.x + frame.y * moved.y,
            ShapeHandle::AlongX => center += frame.x * moved.x,
            ShapeHandle::AlongY => center += frame.y * moved.y,
            ShapeHandle::AlongNormal => center += frame.normal * delta.dot(frame.normal),
        }
        let shift = out.clone_shift();
        out.place.as_mut()?.center = center + frame.x * shift.x + frame.y * shift.y;
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ShapePlace;

    fn shape(shape: PrimitiveShape) -> PrimitiveSlice {
        PrimitiveSlice {
            shape,
            half_x: 0.4,
            half_y: 0.2,
            radius: 0.3,
            place: Some(ShapePlace::on(DVec3::new(1., 0., 2.), DVec3::Y)),
            ..Default::default()
        }
    }
    /// Where the corner (sx, sy) of the shape's box is.
    fn corner(o: &PrimitiveSlice, sx: f64, sy: f64) -> DVec3 {
        let f = o.frame().unwrap();
        let (hx, hy) = o.half_size();
        f.center + f.x * hx * sx + f.y * hy * sy
    }
    fn close(a: DVec3, b: DVec3) {
        assert!((a - b).length() < 1e-12, "{a} != {b}");
    }

    /// PSH-20: a side works from the middle, whichever way Edit From Center
    /// is set, and leaves the other size alone.
    #[test]
    fn a_side_changes_one_size_and_the_middle_stays() {
        for from_center in [false, true] {
            let mut o = shape(PrimitiveShape::Rectangle);
            o.edit_from_center = from_center;
            let f = o.frame().unwrap();
            let drag = f.x * -0.1 + f.y * 0.05;
            let new = o.handle_dragged(ShapeHandle::SideX(-1.), drag).unwrap();
            assert!((new.half_x - 0.5).abs() < 1e-12);
            assert_eq!((new.half_y, new.place), (o.half_y, o.place));
            let new = o.handle_dragged(ShapeHandle::SideY(1.), drag).unwrap();
            assert!((new.half_y - 0.25).abs() < 1e-12);
            assert_eq!((new.half_x, new.place), (o.half_x, o.place));
        }
    }

    /// With Edit From Center off the opposite corner stays, and the dragged
    /// one follows the pointer; also on a turned shape with clones.
    #[test]
    fn a_corner_keeps_the_opposite_corner() {
        let mut turned = shape(PrimitiveShape::Ellipse);
        (turned.heading, turned.bank) = (20., 35.);
        (turned.clone_x, turned.clone_y, turned.center_clones) = (3, 2, true);
        for o in [shape(PrimitiveShape::Rectangle), turned] {
            let f = o.frame().unwrap();
            let drag = f.x * 0.1 - f.y * 0.06;
            let new = o
                .handle_dragged(ShapeHandle::Corner(1., -1.), drag)
                .unwrap();
            close(corner(&new, -1., 1.), corner(&o, -1., 1.));
            close(corner(&new, 1., -1.), corner(&o, 1., -1.) + drag);
        }
    }

    #[test]
    fn a_corner_keeps_the_middle_with_edit_from_center() {
        let mut o = shape(PrimitiveShape::Rectangle);
        o.edit_from_center = true;
        let f = o.frame().unwrap();
        let drag = f.x * 0.1 + f.y * 0.06;
        let new = o.handle_dragged(ShapeHandle::Corner(1., 1.), drag).unwrap();
        assert_eq!(new.place, o.place);
        assert!((new.half_x - 0.5).abs() < 1e-12 && (new.half_y - 0.26).abs() < 1e-12);
    }

    #[test]
    fn a_circle_s_handles_change_its_radius_only() {
        let o = shape(PrimitiveShape::Circle);
        let f = o.frame().unwrap();
        let drag = f.x * 0.1 + f.y * 0.1;
        for handle in [
            ShapeHandle::SideX(1.),
            ShapeHandle::SideY(1.),
            ShapeHandle::Corner(1., 1.),
        ] {
            let new = o.handle_dragged(handle, drag).unwrap();
            assert!((new.radius - 0.4).abs() < 1e-12, "{handle:?}");
            assert_eq!(new.place, o.place);
        }
    }

    #[test]
    fn the_middle_and_the_arrows_move_the_shape_and_keep_its_size() {
        let o = shape(PrimitiveShape::Rectangle);
        let f = o.frame().unwrap();
        let drag = f.x * 0.1 + f.y * 0.2 + f.normal * 0.3;
        for (handle, by) in [
            (ShapeHandle::Middle, f.x * 0.1 + f.y * 0.2),
            (ShapeHandle::AlongX, f.x * 0.1),
            (ShapeHandle::AlongY, f.y * 0.2),
            (ShapeHandle::AlongNormal, f.normal * 0.3),
        ] {
            let new = o.handle_dragged(handle, drag).unwrap();
            assert_eq!(new.half_size(), o.half_size());
            close(new.place.unwrap().center, f.center + by);
        }
    }

    /// Dragged past the middle a side stops just short of nothing.
    #[test]
    fn sizes_never_reach_zero() {
        let o = shape(PrimitiveShape::Rectangle);
        let f = o.frame().unwrap();
        let new = o.handle_dragged(ShapeHandle::SideX(1.), f.x * -3.).unwrap();
        assert_eq!(new.half_x, MIN_HALF_SIZE);
        let mut unplaced = o;
        unplaced.place = None;
        assert!(unplaced.handle_dragged(ShapeHandle::Middle, f.x).is_none());
    }
}
