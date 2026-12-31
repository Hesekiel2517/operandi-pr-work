//! A curve drag's preview (GE-45): while the graph editor drags a key or a
//! handle, the scene holds the curves as letting go would leave them and
//! is posed on them, so the 3D view, the panels and everything else that
//! reads the scene follow the drag. One drag is still one undo step
//! (UIC-53):
//! - while it is held, nothing goes into the history;
//! - release: the scene goes back to how it was at the press and the
//!   drag's own command makes the change, as one step;
//! - cancel (Esc, focus loss, any command, a document switch arriving
//!   mid-drag): the scene goes back too, and the history is as it was;
//! - a time change (playback, mostly) keeps the preview, posed there.
//!
//! The graph editor draws and edits the curves as they were at the press.
//! It sets the preview aside while it works (`curve_preview_aside`) and
//! puts it back after; that only swaps two scenes, nothing is worked out
//! again.
use crate::anim_curve::Curve;
use crate::animation::{self, ChannelKey};
use crate::{Editor, Scene};
use std::collections::BTreeMap;

/// The curves a held drag shows instead of the scene's own.
pub type PreviewCurves = BTreeMap<ChannelKey, Curve>;

/// A held curve drag's preview.
#[derive(Clone, Debug, PartialEq)]
pub struct CurvePreview {
    /// The scene that isn't in `Editor::scene` now: the one from the press
    /// while the preview shows, the previewed one while it is aside.
    other: Scene,
    aside: bool,
    curves: PreviewCurves,
}

/// Puts `curves` in `scene` in place of its own. What plays around an
/// action layer's keys (AL-13) stays the scene's: a caller may hold only
/// the layer's own keys.
fn put_curves(scene: &mut Scene, curves: &PreviewCurves) {
    for (key, curve) in curves {
        if let Some(channel) = scene.animation.channels.get_mut(key) {
            let mix = channel.curve.mix.take();
            channel.curve = Curve {
                mix,
                ..curve.clone()
            };
        }
    }
}

/// Poses the channels of `curves` at the scene's time.
fn pose_curves(scene: &mut Scene, curves: &PreviewCurves) {
    // Setup mode shows the setup values, whatever the keys say (SK-01).
    if scene.animation.setup {
        return;
    }
    let now = scene.time.current;
    let values = curves
        .keys()
        .filter_map(|key| {
            let curve = &scene.animation.channels.get(key)?.curve;
            (!curve.is_empty()).then(|| (key.clone(), curve.value_at(now)))
        })
        .collect();
    animation::write_values(scene, values);
}

impl Editor {
    /// Whether a curve drag's preview is held.
    pub fn curve_preview_held(&self) -> bool {
        self.anim.curve_preview.is_some()
    }

    /// Whether exactly `curves` are previewed now (none: no preview held).
    pub fn curve_preview_is(&self, curves: &PreviewCurves) -> bool {
        match &self.anim.curve_preview {
            Some(held) => held.curves == *curves,
            None => curves.is_empty(),
        }
    }

    /// Shows the scene with `curves` in place of its own, for as long as a
    /// drag is held; none ends the preview. Answers whether the scene
    /// changed (the 3D view has something new to draw).
    pub fn show_curve_preview(&mut self, curves: PreviewCurves) -> bool {
        if curves.is_empty() {
            return self.cancel_curve_preview();
        }
        self.curve_preview_back();
        if self.curve_preview_is(&curves) {
            return false;
        }
        match self.anim.curve_preview.as_mut() {
            Some(held) => {
                // A channel this drag no longer changes goes back.
                let mut put = curves.clone();
                for key in held.curves.keys().filter(|k| !curves.contains_key(*k)) {
                    if let Some(channel) = held.other.animation.channels.get(key) {
                        put.insert(key.clone(), channel.curve.clone());
                    }
                }
                held.curves = curves;
                put_curves(&mut self.scene, &put);
                pose_curves(&mut self.scene, &put);
            }
            None => {
                self.cancel_channel_haul_drag();
                let start = self.scene.clone();
                put_curves(&mut self.scene, &curves);
                // The drop poses the whole scene (edits that aren't keyed
                // go, TK-40), so its preview does too, once.
                animation::repose(&mut self.scene);
                self.anim.curve_preview = Some(Box::new(CurvePreview {
                    other: start,
                    aside: false,
                    curves,
                }));
            }
        }
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// The scene as it was at the press, while the graph editor works on
    /// it; `curve_preview_back` or `show_curve_preview` returns to the
    /// preview. Nothing happens with none held.
    pub fn curve_preview_aside(&mut self) {
        if let Some(held) = self.anim.curve_preview.as_mut().filter(|h| !h.aside) {
            std::mem::swap(&mut self.scene, &mut held.other);
            held.aside = true;
        }
    }

    /// Back to the held preview after `curve_preview_aside`.
    pub fn curve_preview_back(&mut self) {
        if let Some(held) = self.anim.curve_preview.as_mut().filter(|h| h.aside) {
            std::mem::swap(&mut self.scene, &mut held.other);
            held.aside = false;
        }
    }

    /// Ends the held preview: the scene is as it was at the press. Answers
    /// whether one was held.
    pub fn cancel_curve_preview(&mut self) -> bool {
        self.curve_preview_aside();
        if self.anim.curve_preview.take().is_none() {
            return false;
        }
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Ends whatever animation drag is previewed in the scene, before
    /// something else reads or changes it: Channel Haul's or a curve's.
    pub(crate) fn cancel_animation_drags(&mut self) {
        self.cancel_channel_haul_drag();
        self.cancel_curve_preview();
    }

    /// Ends the held preview for a time change; its curves go back in with
    /// `show_curve_preview` once the scene is at the new time.
    pub(crate) fn take_curve_preview(&mut self) -> PreviewCurves {
        self.curve_preview_aside();
        self.anim
            .curve_preview
            .take()
            .map_or_else(PreviewCurves::new, |held| held.curves)
    }
}
