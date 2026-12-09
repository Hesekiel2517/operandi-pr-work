//! Rename controls shared by operation rows in Mesh Stack and Items (#903).
use super::mesh_stack_ui::OpKey;
use crate::Operandi;
use operandi_core::mesh_stack_editor::OpRef;

impl Operandi {
    pub(crate) fn rename_operation(&mut self, target: &str, name: &str) {
        let name = operandi_core::command_record::quote_text(name);
        self.execute(&format!("item.name name:{name} item:{target}"));
    }

    fn stack_rename_target(&self, key: OpKey) -> Option<String> {
        let (r, n) = match key {
            OpKey::Op(item, op) => {
                let stack = self.editor.scene.item(item)?.mesh_stack.as_ref()?;
                stack.index_of(op)?;
                return Some(format!("op:{item}:{op}"));
            }
            OpKey::Sel(item, op, n) => (OpRef { item, op }, n),
            OpKey::GroupSel(_, _, group, n) => {
                let items = &self.editor.scene.selection_items;
                let operandi_core::meshop_selection::SelKind::Group { rows, .. } =
                    &items.get(group)?.kind
                else {
                    return None;
                };
                let selection = items.get(rows.get(n)?.item)?;
                return Some(format!("selop:{}", selection.id));
            }
            _ => return None,
        };
        let stack = self.editor.scene.item(r.item)?.mesh_stack.as_ref()?;
        let id = stack.ops[stack.index_of(r.op)?].selection.get(n)?.item;
        let selection = self.editor.scene.selection_items.get(id)?;
        Some(format!("selop:{}", selection.id))
    }

    pub(super) fn rename_stack_row(&mut self, key: OpKey, name: &str) {
        if let Some(target) = self.stack_rename_target(key) {
            self.rename_operation(&target, name);
        }
    }
}
