// SPDX-FileCopyrightText: 2025-2026 Yoshiaki Tazaki
// SPDX-FileCopyrightText: 2026 Operandi contributors
//
// SPDX-License-Identifier: MPL-2.0
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this file,
// You can obtain one at https://mozilla.org/MPL/2.0/.
//
// After Yoshiaki Tazaki's SelectWithinSelection kit
// (https://github.com/tazee/SelectWithinSelection, 697d2ce): a lasso that
// only keeps what was already selected, front and back faces alike, in
// wireframe and shaded views. Written fresh in Rust; none of the kit's
// Modo SDK code is used.

//! Lasso Within Selection (beyond Modo; Select > Lasso Style > Within
//! Selection, `operandi.lasso.within`): with it on, a lasso without Shift
//! or Ctrl deselects every selected element it doesn't enclose, so the
//! selection shrinks to the part inside. Hidden elements count (the lasso
//! goes through), and nothing new is ever added. Shift and Ctrl lassos
//! work as always.
use super::*;
use std::collections::BTreeSet;

impl Operandi {
    pub(crate) fn finish_lasso_within(&mut self, region: &[Pos2], middle: bool, r: Rect) {
        let meshes = match self.lasso_hits_with(region, middle, true, r) {
            Ok(meshes) => meshes,
            Err(error) => {
                self.run(Command::EndSelection { cancel: true });
                self.status = error;
                return;
            }
        };
        let mode = self.editor.scene.selection.mode;
        let before = self.editor.picked_count();
        // Comparable keys; an edge either way round is one edge.
        let key = |c: &Component| match *c {
            Component::Vertex(v) => (0u8, v, 0u32),
            Component::Edge(a, b) => (1, a.min(b), a.max(b)),
            Component::Polygon(f) => (2, f, 0),
            Component::Item => (3, 0, 0),
        };
        let mut drop = Vec::new();
        for (item, hits) in meshes {
            let inside: BTreeSet<_> = hits.iter().map(key).collect();
            // On a Mesh Stack's result: the picks made there (MSS-30).
            let picked = self.editor.picked_components(item);
            let selected: Vec<Component> = match mode {
                Mode::Vertex => picked
                    .vertices
                    .iter()
                    .map(|&v| Component::Vertex(v))
                    .collect(),
                Mode::Edge => picked
                    .edges
                    .iter()
                    .map(|&(a, b)| Component::Edge(a, b))
                    .collect(),
                Mode::Polygon => picked
                    .faces
                    .iter()
                    .map(|&f| Component::Polygon(f))
                    .collect(),
                Mode::Item | Mode::Center | Mode::Pivot => Vec::new(),
            };
            drop.extend(
                selected
                    .into_iter()
                    .filter(|c| !inside.contains(&key(c)))
                    .map(|c| (item, c)),
            );
        }
        let kept = before.saturating_sub(drop.len());
        for (item, component) in drop {
            self.click_select(Click {
                hit: Some((item, component)),
                how: ClickHow::Remove,
                over_skipped_mesh: false,
            });
        }
        self.run(Command::EndSelection { cancel: false });
        self.status = format!("Lasso Within Selection kept {kept} of the selected elements");
    }
}
