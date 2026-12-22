//! `viewport_capture`'s `frame_item` and `full_copies` (#1966): a close
//! look at one part without a helper camera, and Instancer copies drawn
//! in full instead of as boxes, for this one picture. Both are put back
//! with the view once the picture is taken.
use crate::view_display::ReplicatorDisplay;
use glam::DVec3;
use serde_json::Value;

/// What a capture changed that goes back afterwards.
#[derive(Default)]
pub(crate) struct CaptureRestore {
    /// The Instancers drawing setting before `full_copies` changed it.
    pub copies: Option<ReplicatorDisplay>,
}

/// The item ids `frame_item` names: one id or a list of them.
pub(crate) fn frame_items(args: &Value) -> Result<Option<Vec<u64>>, String> {
    let bad = || "frame_item is an item id or a list of item ids".to_string();
    match args.get("frame_item").filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(Value::Array(list)) if !list.is_empty() => list
            .iter()
            .map(|v| v.as_u64().ok_or_else(bad))
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        Some(v) => v.as_u64().map(|id| Some(vec![id])).ok_or_else(bad),
    }
}

/// The world box of `ids` with everything under them: their children, and
/// an Instancer's copies.
fn frame_box(editor: &operandi_core::Editor, ids: &[u64]) -> Result<(DVec3, DVec3), String> {
    for id in ids {
        if editor.scene.item(*id).is_none() {
            return Err(format!("frame_item: no item {id}"));
        }
    }
    let scene = &editor.scene;
    let under = |item: u64| {
        let rep = operandi_core::replicator::copy_replicator(item);
        rep.is_some_and(|r| ids.contains(&r))
            || ids.contains(&item)
            || scene.item_ancestors(item).iter().any(|a| ids.contains(a))
    };
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for (id, b) in operandi_mcp::item_bounds::world_bounds(editor) {
        if under(id) {
            lo = lo.min(b.min);
            hi = hi.max(b.max);
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        return Err("frame_item: nothing to frame (no geometry under those items)".into());
    }
    Ok((lo, hi))
}

impl crate::Operandi {
    /// Fits the view to `frame_item` and turns on full copies, as the
    /// capture asks; returns what to put back.
    pub(crate) fn mcp_capture_setup(&mut self, args: &Value) -> Result<CaptureRestore, String> {
        if let Some(ids) = frame_items(args)? {
            let (lo, hi) = frame_box(&self.editor, &ids)?;
            self.fit_view_to(lo, hi);
        }
        let mut restore = CaptureRestore::default();
        match args.get("full_copies").filter(|v| !v.is_null()) {
            None => {}
            Some(Value::Bool(false)) => {}
            Some(Value::Bool(true)) => {
                let drawing = &mut self.display.settings.drawing;
                restore.copies = Some(drawing.replicators);
                drawing.replicators = ReplicatorDisplay::All;
            }
            Some(_) => return Err("full_copies is true or false".into()),
        }
        Ok(restore)
    }

    /// Puts back what [`Self::mcp_capture_setup`] changed.
    pub(crate) fn mcp_capture_restore(&mut self, restore: &mut CaptureRestore) {
        if let Some(copies) = restore.copies.take() {
            self.display.settings.drawing.replicators = copies;
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn frame_item_takes_an_id_or_a_list() {
        let f = |v| super::frame_items(&json!({ "frame_item": v }));
        assert_eq!(f(json!(4)), Ok(Some(vec![4])));
        assert_eq!(f(json!([4, 7])), Ok(Some(vec![4, 7])));
        assert!(f(json!("chair")).is_err());
        assert!(f(json!([])).is_err());
        assert_eq!(super::frame_items(&json!({})), Ok(None));
    }
}
