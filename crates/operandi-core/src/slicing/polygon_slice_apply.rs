//! Polygon Slice's Apply before the first cut (TPN-10). Lives here, not
//! with the other apply-once tools (`tools/click_start.rs`), so `tools`
//! doesn't depend on `slicing`.

use crate::{Editor, PlaneCut, Result, Tool};

impl Editor {
    /// Whether the live tool is Polygon Slice with no cut made yet.
    pub fn polygon_slice_not_started(&self) -> bool {
        self.session.live.as_ref().is_some_and(|l| {
            l.tool == Tool::PolygonSlice && l.params.slice.polygon_slice.cuts.is_empty()
        })
    }

    /// TPN-10: Apply on Polygon Slice before the first drag cuts once
    /// along the panel's Start→End line (the last session's cut, or the
    /// starting line), its plane containing Axis, as one undo step; the
    /// tool stays un-started.
    pub(crate) fn apply_unstarted_polygon_slice(&mut self) -> Result<()> {
        let live = self.session.live.as_ref().ok_or("No active tool")?;
        let mut run = live.params.clone();
        let o = &mut run.slice.polygon_slice;
        o.cuts.push(PlaneCut {
            start: o.start,
            end: o.end,
            up: o.axis_direction(),
        });
        let before = self.scene.clone();
        let mut staged = self.clone();
        staged.apply_once_and_stay_ready(Some(run))?;
        if staged.scene == before {
            return Err("The Start to End line cuts nothing here".into());
        }
        *self = staged;
        Ok(())
    }
}
