//! The rig node picked on the Schematic, in Properties (NG-221, NG-261):
//! its operation or formula, each input's own value and its other
//! settings. The rows come from the node's own channels, so a new kind of
//! node shows here with nothing to add.
//!
//! Picking a rig node selects nothing in the scene (NG-164): Properties
//! remembers the pick and goes back to the items as soon as another item is
//! selected or the node is gone. The Shader Tree and Mesh Stack keep
//! Properties while they are in front, as they do over an item.
use super::schematic_ui::{math_op_label, math_op_line};
use crate::anim::channels_list_ui::display_name;
use crate::anim::channels_list_values::number_text;
use crate::form::rows;
use crate::*;
use operandi_core::animation::ChannelKey;
use operandi_core::nodes::value_nodes::MATH_OPS;
use operandi_core::rig::{self, Piece};

/// The Properties tab of a rig node.
pub(crate) const RIG_NODE_TAB: &str = "Node";

/// A picked rig node, and the items that were selected with it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pick {
    piece: u64,
    items: Vec<u64>,
}

/// A row's label: the input a setting belongs to, a target's name for its
/// weight, else the channel's name in words.
fn label(scene: &Scene, piece: &Piece, channel: &str) -> String {
    let inputs = rig::modifier(&piece.kind).map_or(&[][..], |n| n.inputs);
    if let Some(input) = inputs.iter().find(|i| i.setting == Some(channel)) {
        return input.name.to_owned();
    }
    let target = channel
        .strip_prefix("weight.")
        .and_then(|i| piece.targets.get(i.parse::<usize>().ok()?))
        .and_then(|id| scene.item(*id));
    if let Some(item) = target {
        return format!("Weight {}", item.name);
    }
    display_name(scene, &ChannelKey::new(piece.id, channel))
}

impl Operandi {
    /// A click or a marking drag changed the Schematic's selection: one rig
    /// node alone is what Properties shows. `lines` are the item selection
    /// lines about to run.
    pub(super) fn pick_rig_node(&mut self, lines: &[String]) {
        let mut nodes = self.schematic.selected_nodes.iter();
        let piece = match (nodes.next(), nodes.next()) {
            (Some(one), None) => one.strip_prefix("piece:").and_then(|id| id.parse().ok()),
            _ => None,
        };
        self.rig_node = piece.map(|piece| {
            let mut items = self.editor.scene.selected_items();
            items.retain(|id| !lines.contains(&format!("select.item {id} mode:remove")));
            Pick { piece, items }
        });
    }

    /// The rig node Properties shows, if it is one's turn.
    pub(crate) fn shown_rig_node(&self) -> Option<u64> {
        let pick = self.rig_node.as_ref()?;
        let scene = &self.editor.scene;
        let current = scene.animation.rig.piece(pick.piece).is_some()
            && scene.selected_items() == pick.items
            && !self.shader_properties_active()
            && !self.mesh_op_tab();
        current.then_some(pick.piece)
    }

    /// The Properties tab of the picked rig node, while there is one.
    pub(crate) fn rig_node_tab(&self) -> Option<&'static str> {
        self.shown_rig_node().map(|_| RIG_NODE_TAB)
    }

    /// The rows of a rig node's tab.
    pub(crate) fn rig_node_properties(&mut self, ui: &mut Ui, id: u64) {
        let Some(piece) = self.editor.scene.animation.rig.piece(id).cloned() else {
            return;
        };
        let mut lines = Vec::new();
        rows::value(ui, "Name", &operandi_core::rig_list::name(&piece));
        match piece.kind.as_str() {
            "mod.math" => operation_row(ui, &piece, &mut lines),
            "mod.expression" => {
                let formula = piece.names.get("expr").map_or("", |x| x.trim());
                rows::value(ui, "Formula", formula);
                if rows::button(ui, "Edit Expression…").clicked() {
                    self.open_expression_edit(id);
                }
            }
            _ => {}
        }
        let wired = rig::modifier_inputs(&piece);
        for (input, from) in &wired {
            self.received_row(ui, input, from);
        }
        for channel in rig::channel_names(&piece) {
            let inputs = rig::modifier(&piece.kind).map_or(&[][..], |n| n.inputs);
            let input = inputs.iter().find(|i| i.setting == Some(&channel));
            // Its wire's row is above: the setting isn't read now.
            if input.is_some_and(|i| wired.iter().any(|(name, _)| name == i.name)) {
                continue;
            }
            let key = ChannelKey::new(id, &channel);
            let own = piece.get(&channel);
            let set = own != rig::default_value(&piece.kind, &channel);
            self.anim_row_keys(std::slice::from_ref(&key), set);
            let label = label(&self.editor.scene, &piece, &channel);
            rows::row(ui, &label, |ui| self.channel_field(ui, &key, &mut lines));
        }
        for line in lines {
            self.execute(&line);
        }
    }

    /// A wired input: the number it receives, read only (NG-222).
    fn received_row(&self, ui: &mut Ui, input: &str, from: &ChannelKey) {
        let posed = self.editor.posed();
        let text = number_text(&posed, from).unwrap_or_else(|| "—".to_owned());
        let scene = &self.editor.scene;
        let source = match (scene.item(from.item), scene.animation.rig.piece(from.item)) {
            (Some(item), _) => item.name.clone(),
            (None, Some(piece)) => operandi_core::rig_list::name(piece),
            _ => "another node".to_owned(),
        };
        let why = format!(
            "Driven by {source} › {}: change it there, or cut the wire",
            from.channel
        );
        ui.add_enabled_ui(false, |ui| rows::value(ui, input, &text))
            .inner
            .on_disabled_hover_text(why);
    }
}

/// A Math node's operation, as its right-click menu lists it (#1193).
fn operation_row(ui: &mut Ui, piece: &Piece, lines: &mut Vec<String>) {
    let now = rig::math_op(piece);
    let options: Vec<(&str, &str)> = MATH_OPS
        .iter()
        .map(|op| (op.name, math_op_label(op.name)))
        .collect();
    let mut picked = now;
    let row =
        crate::option_row::choice(ui, "rig-node-operation", "Operation", &mut picked, &options);
    row.response
        .on_hover_text(format!("Out = {}", rig::math_formula(now)));
    if row.inner {
        lines.push(math_op_line(&piece.id.to_string(), picked));
    }
}
