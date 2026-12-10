//! Produces an evaluated scene pose from the current driver host.
use super::eval_driver_records::{Catalog, address, resolve_at};
use super::eval_drivers::{
    Batch, BatchId, Document, Evaluator, Host, KitGeneration, Request, Value,
};
use crate::anim::kit_channels;
use crate::time_tick::Tick;
use crate::{Result, Scene};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Installed callbacks available to this document. The app can replace this
/// snapshot on kit activation, expiration or a change in the request basis.
pub trait RuntimeHost: Send + Sync {
    fn catalog(&self) -> &Catalog;
    fn generation(&self, kind: &str, version: u32) -> Option<KitGeneration>;
    fn evaluate(&self, request: Request<'_>) -> Result<Vec<Value>>;
}

#[derive(Default)]
pub(super) struct Runtime {
    pub host: Option<(Document, Arc<dyn RuntimeHost>)>,
    evaluator: Evaluator,
    pub diagnostics: BTreeMap<BatchId, String>,
    pub problem: Option<String>,
}

impl Runtime {
    pub fn pose(&mut self, scene: &Scene, time: Tick) -> Option<Scene> {
        self.diagnostics.clear();
        self.problem = None;
        let (document, host) = self.host.as_ref()?;
        if scene
            .items
            .iter()
            .all(|item| item.common.kit_drivers.is_empty())
        {
            return None;
        }
        let resolved = match resolve_at(scene, host.catalog(), time) {
            Ok(resolved) => resolved,
            Err(problem) => {
                self.problem = Some(problem);
                return None;
            }
        };
        let mut adapter = DocumentHost {
            host: host.as_ref(),
            blocked: &resolved.diagnostics,
        };
        let mut pose = None;
        let sample = self.evaluator.sample_with(
            *document,
            time,
            resolved.schematic.schedule(),
            &resolved.keyed,
            &mut adapter,
            |batch, values| apply(scene, &mut pose, batch, values),
        );
        self.diagnostics = sample.diagnostics;
        pose
    }
}

struct DocumentHost<'a> {
    host: &'a dyn RuntimeHost,
    blocked: &'a BTreeMap<BatchId, String>,
}

impl Host for DocumentHost<'_> {
    fn generation(&self, kind: &str, version: u32) -> Option<KitGeneration> {
        self.host.generation(kind, version)
    }

    fn evaluate(&mut self, request: Request<'_>) -> Result<Vec<Value>> {
        if let Some(problem) = self.blocked.get(&request.id) {
            return Err(problem.clone());
        }
        self.host.evaluate(request)
    }
}

fn apply(
    scene: &Scene,
    pose: &mut Option<Scene>,
    batch: &Batch,
    values: Vec<Value>,
) -> Result<Vec<Value>> {
    // A multi-output batch commits only when each channel setter accepts its
    // value. Read back any clamped values before a downstream batch sees them.
    let mut candidate = pose.as_ref().unwrap_or(scene).clone();
    let result = batch
        .outputs
        .iter()
        .zip(values)
        .map(|(output, value)| {
            kit_channels::pose(&mut candidate, &address(&output.target), &value)
                .map_err(|problem| format!("{}: {problem}", output.target.text()))
        })
        .collect::<Result<_>>()?;
    *pose = Some(candidate);
    Ok(result)
}
