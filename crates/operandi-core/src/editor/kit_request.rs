//! Lane B supplies the current grant. A request is consumed by its reply;
//! a preview owns a proposed result until Apply or cancellation.
use super::kit_edit::{Edit, EditPlan};
use crate::{Editor, Result, Scene};
use operandi_kit_api::fixture::{Reply, Response, Target};
use operandi_kit_api::identity::{
    Document, KitGeneration, RequestStamp, Revision, Sequence, Snapshot, SnapshotBasis,
};
use std::collections::{BTreeMap, BTreeSet};

/// Host-issued rights from the current activation, after callback routing.
pub struct EditGrant {
    pub generation: KitGeneration,
    /// Qualified package names and exact schema versions owned by this kit.
    pub packages: BTreeMap<String, u32>,
    pub package_fields: BTreeSet<String>,
    /// Built-in channels are writable only for a document-edit callback.
    pub builtin_channels: bool,
}

pub struct EditRequest {
    stamp: RequestStamp,
    basis: SnapshotBasis,
    target: Target,
    scene: Scene,
    identity_publication: u64,
}

pub struct EditPreview {
    request: EditRequest,
    plan: EditPlan,
    scene: Scene,
}

impl Editor {
    /// A live UI callback stays on the same basis until the editor publishes
    /// another change. Geometry identities are checked again before committing.
    pub fn kit_callback_basis(&self) -> SnapshotBasis {
        SnapshotBasis {
            document: Document(self.identities.epoch),
            snapshot: Snapshot(self.identities.publication),
            revision: Revision(self.revision),
        }
    }
}

impl EditRequest {
    /// Bind an already queued live callback to the current editor state.
    pub fn from_callback(
        editor: &mut Editor,
        request: &operandi_kit_api::fixture::Request,
    ) -> Result<Self> {
        editor.synchronize_identities()?;
        if !matches!(request.target, Target::Tool { .. } | Target::Widget { .. })
            || request.stamp.document != request.basis.document
            || request.basis != editor.kit_callback_basis()
        {
            return Err("Kit edit snapshot is stale or has no edit rights".into());
        }
        Ok(Self {
            stamp: request.stamp,
            basis: request.basis,
            target: request.target.clone(),
            scene: editor.scene.clone(),
            identity_publication: editor.identities.publication,
        })
    }

    pub fn begin(
        editor: &mut Editor,
        generation: KitGeneration,
        sequence: Sequence,
        target: Target,
    ) -> Result<Self> {
        if !matches!(target, Target::Tool { .. } | Target::Widget { .. }) {
            return Err("This callback has no document edit rights".into());
        }
        let ticket = editor.identity_ticket()?;
        let document = Document(ticket.epoch);
        Ok(Self {
            stamp: RequestStamp {
                generation,
                document,
                sequence,
            },
            basis: SnapshotBasis {
                document,
                snapshot: Snapshot(ticket.request),
                revision: Revision(editor.revision),
            },
            target,
            scene: editor.scene.clone(),
            identity_publication: editor.identities.publication,
        })
    }

    pub fn stamp(&self) -> RequestStamp {
        self.stamp
    }

    pub fn basis(&self) -> SnapshotBasis {
        self.basis
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    fn check(&self, editor: &mut Editor, grant: &EditGrant, plan: &EditPlan) -> Result<()> {
        if grant.generation != self.stamp.generation {
            return Err("Kit generation has expired".into());
        }
        editor.synchronize_identities()?;
        if Document(editor.identities.epoch) != self.basis.document
            || Revision(editor.revision) != self.basis.revision
            || editor.identities.publication != self.identity_publication
        {
            return Err("Kit edit snapshot is stale".into());
        }
        for operation in &plan.operations {
            grant.check(operation)?;
        }
        Ok(())
    }

    /// Translate Lane A's recorded Tool/Widget reply. A reply can only edit
    /// the exact snapshot sent with the request.
    pub fn resolve(&self, response: Response, grant: &EditGrant) -> Result<Option<EditPlan>> {
        if response.stamp != self.stamp || grant.generation != self.stamp.generation {
            return Err("Kit edit reply stamp does not match".into());
        }
        let edit = match (&self.target, response.body) {
            (Target::Tool { .. }, Reply::Tool { edit, .. })
            | (Target::Widget { .. }, Reply::Widget { edit, .. }) => edit,
            _ => return Err("Kit reply type does not match the callback".into()),
        };
        let Some(edit) = edit else { return Ok(None) };
        if edit.basis != self.basis {
            return Err("Kit reply has a different edit basis".into());
        }
        let package_version = crate::anim::kit_channels::package_field(&edit.channel.key)
            .and_then(|(kind, _)| grant.packages.get(kind).copied());
        Ok(Some(EditPlan {
            operations: vec![Edit::SetChannel {
                address: edit.channel,
                package_version,
                value: edit.value,
            }],
        }))
    }

    pub fn commit(self, editor: &mut Editor, grant: &EditGrant, plan: EditPlan) -> Result<()> {
        self.check(editor, grant, &plan)?;
        plan.replay(editor)
    }

    pub fn preview(
        self,
        editor: &mut Editor,
        grant: &EditGrant,
        plan: EditPlan,
    ) -> Result<EditPreview> {
        self.check(editor, grant, &plan)?;
        let mut staged = editor.clone();
        plan.clone().replay(&mut staged)?;
        Ok(EditPreview {
            request: self,
            plan,
            scene: staged.scene,
        })
    }
}

impl EditPreview {
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    pub fn apply(self, editor: &mut Editor, grant: &EditGrant) -> Result<()> {
        self.request.commit(editor, grant, self.plan)
    }

    pub fn cancel(self) {}
}

impl EditGrant {
    fn check(&self, operation: &Edit) -> Result<()> {
        let (kind, version) = match operation {
            Edit::SetDrivers { .. } => {
                return Err("A live callback cannot edit driver setup".into());
            }
            Edit::SetChannel {
                address,
                package_version: Some(_),
                ..
            }
            | Edit::SetKey {
                address,
                package_version: Some(_),
                ..
            } if !self.package_fields.contains(&address.key) => {
                return Err("Kit callback has no rights for this package channel".into());
            }
            Edit::Attach {
                package, record, ..
            } => (Some(package.as_str()), Some(record.version)),
            Edit::Detach {
                package, version, ..
            } => (Some(package.as_str()), Some(*version)),
            Edit::SetChannel {
                address,
                package_version,
                ..
            }
            | Edit::SetKey {
                address,
                package_version,
                ..
            } => (
                crate::anim::kit_channels::package_field(&address.key).map(|(kind, _)| kind),
                *package_version,
            ),
        };
        match (kind, version) {
            (Some(kind), Some(version)) if self.packages.get(kind) == Some(&version) => Ok(()),
            (None, None) if self.builtin_channels => Ok(()),
            _ => Err("Kit callback has no rights for this document edit".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use crate::camera_light::LightKind;
    use crate::editor::kit_edit::{PackageRecord, describe};
    use operandi_kit_api::fixture::Recording;
    use operandi_kit_api::identity::ItemId;
    use operandi_kit_api::value::{ChannelAddress, Value};
    use serde_json::json;

    const PROFILE: &str = "loom.profile";
    const GAIN: &str = "loom.profile.gain";

    fn fixture_preview(editor: &mut Editor, id: ItemId, grant: &EditGrant) -> EditPreview {
        let fixture: Recording = serde_json::from_str(include_str!(
            "../../../../fixtures/kit-api/v1/exchanges.json"
        ))
        .unwrap();
        let mut exchange = fixture
            .exchanges
            .into_iter()
            .find(|e| matches!(e.request.target, Target::Tool { .. }))
            .unwrap();
        let request = EditRequest::begin(
            editor,
            grant.generation,
            exchange.request.stamp.sequence,
            exchange.request.target,
        )
        .unwrap();
        exchange.reply.stamp = request.stamp();
        let Reply::Tool {
            edit: Some(edit), ..
        } = &mut exchange.reply.body
        else {
            panic!("expected a fixture edit");
        };
        edit.basis = request.basis();
        edit.channel.item = id;
        let plan = request.resolve(exchange.reply, grant).unwrap().unwrap();
        request.preview(editor, grant, plan).unwrap()
    }

    #[test]
    fn kit_edit_fixture_preview_cancels_or_commits_one_step() {
        let mut editor = Editor::default();
        editor
            .dispatch(Command::NewLight(LightKind::Point))
            .unwrap();
        let id = ItemId(editor.scene.active().unwrap().id);
        EditPlan {
            operations: vec![Edit::Attach {
                item: id,
                package: PROFILE.into(),
                record: PackageRecord::new(1, json!({"gain": 0.25})),
            }],
        }
        .replay(&mut editor)
        .unwrap();
        let mut grant = EditGrant {
            generation: KitGeneration(1),
            packages: BTreeMap::from([(PROFILE.into(), 1)]),
            package_fields: BTreeSet::from([GAIN.into()]),
            builtin_channels: false,
        };
        let address = ChannelAddress {
            item: id,
            key: GAIN.into(),
        };
        let base = editor.scene.clone();
        let mark = editor.history.history_mark;
        let preview = fixture_preview(&mut editor, id, &grant);
        assert_eq!(
            describe(preview.scene(), address.clone()).unwrap().value,
            Value::Number(0.5)
        );
        preview.cancel();
        assert_eq!(editor.scene, base);
        assert_eq!(editor.history.history_mark, mark);

        let preview = fixture_preview(&mut editor, id, &grant);
        editor.dispatch(Command::NewLight(LightKind::Spot)).unwrap();
        assert!(preview.apply(&mut editor, &grant).is_err());

        let preview = fixture_preview(&mut editor, id, &grant);
        grant.generation = KitGeneration(2);
        assert!(preview.apply(&mut editor, &grant).is_err());
        let preview = fixture_preview(&mut editor, id, &grant);
        let expected = preview.scene().clone();
        let mark = editor.history.history_mark;
        preview.apply(&mut editor, &grant).unwrap();
        assert_eq!(editor.steps_since(mark), 1);
        assert_eq!(editor.scene, expected);
    }
}
