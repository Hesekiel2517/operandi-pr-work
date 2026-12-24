//! Which API 4 kits may run: the person's approval of a kit's files, kept
//! in `kits.toml` (`KitState::approved`) and compared with the installed
//! files at every start, and the developing switch for a kit's author.
use super::{Activation, State};
use crate::{Operandi, Result};
use operandi_core::kits::kit_folder::KitState;
use operandi_core::kits::kit_worker_package::{WorkerPackage, is_worker_folder};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::sync_channel;

/// Why a kit stays off after its files changed.
pub(super) const CHANGED: &str =
    "Changed since you approved it. Turn it on again to review the new files.";

/// The installed kit `id`, when `state` allows the files it has now.
pub(super) fn read_allowed(kits: &Path, id: &str, state: &KitState) -> Result<WorkerPackage> {
    let package = WorkerPackage::read(&kits.join(id))?;
    if package.manifest.kit.id != id {
        return Err(format!(
            "Kit folder must be named {}",
            package.manifest.kit.id
        ));
    }
    if !state.allows(id, &package.digest) {
        return Err(CHANGED.into());
    }
    Ok(package)
}

impl Operandi {
    fn kit_state(&self) -> KitState {
        KitState::read(&self.environment.paths().kit_state())
    }

    /// Operandi started: compare every approved kit's files with its
    /// approval, each on a thread of its own (a kit can hold big programs).
    /// `Workers::poll` starts the kits that match.
    pub(in crate::kits) fn check_approved_workers(&mut self) {
        let state = self.kit_state();
        let kits = self.environment.paths().kits();
        for id in state.approved.keys() {
            if self.kit_pythons.workers.kits.contains_key(id) || !is_worker_folder(&kits.join(id)) {
                continue;
            }
            let (send, receive) = sync_channel(1);
            let (folder, kit, approvals) = (kits.clone(), id.clone(), state.clone());
            let started = std::thread::Builder::new()
                .name(format!("Kit {id} check"))
                .spawn(move || {
                    let _ = send.send(read_allowed(&folder, &kit, &approvals));
                });
            let state = match started {
                Ok(_) => State::Checking(receive),
                Err(error) => State::Failed(error.to_string()),
            };
            self.kit_pythons
                .workers
                .kits
                .insert(id.clone(), Activation::idle(state));
        }
    }

    /// Start the kits whose files matched their approval.
    pub(super) fn start_checked_workers(&mut self, checked: Vec<(String, Result<WorkerPackage>)>) {
        if checked.is_empty() {
            return;
        }
        for (id, package) in checked {
            self.start_worker_or_say_why(&id, package);
        }
        let problems = self.reload_kits();
        if !problems.is_empty() {
            self.status = problems.join("; ");
        }
    }

    pub(super) fn start_worker_or_say_why(&mut self, id: &str, package: Result<WorkerPackage>) {
        let workers = &mut self.kit_pythons.workers;
        workers.retire(id);
        if let Err(error) = package.and_then(|package| workers.activate(package)) {
            workers.stop(id);
            workers
                .kits
                .insert(id.into(), Activation::idle(State::Failed(error)));
        }
    }

    /// An install may have replaced a kit that is on: stop it when it isn't
    /// the approved one any more.
    pub(in crate::kits) fn reconcile_worker_kits(&mut self) {
        let kits = self.environment.paths().kits();
        let state = self.kit_state();
        let workers = &mut self.kit_pythons.workers;
        let stopped: Vec<String> = workers
            .kits
            .iter()
            .filter(|(id, activation)| {
                activation.checked
                    && !read_allowed(&kits, id, &state).is_ok_and(|p| {
                        p.digest == activation.digest || state.developing.contains(*id)
                    })
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in &stopped {
            if let Some(mut activation) = workers.retire(id) {
                activation.checked = false;
                activation.state = State::Failed(CHANGED.into());
                workers.kits.insert(id.clone(), activation);
            }
        }
        if !stopped.is_empty() {
            self.reload_kits();
        }
    }

    /// Kit `id`'s "I am developing this kit" switch. Only the Kit Manager
    /// calls this; there is no command for it, so no script or scene can.
    pub(in crate::kits) fn set_kit_developing(&mut self, id: &str, on: bool) {
        let path = self.environment.paths().kit_state();
        let mut state = self.kit_state();
        if on {
            state.developing.insert(id.into());
        } else {
            state.developing.remove(id);
        }
        self.status = match state.write(&path) {
            Ok(()) if on => {
                format!("Developing kit {id}: it stays approved when its files change")
            }
            Ok(()) => format!("Kit {id} asks again when its files change"),
            Err(error) => error,
        };
        self.kit_manager.stale();
        // Files edited meanwhile were never reviewed.
        self.reconcile_worker_kits();
    }

    /// The files of the kits being developed, before an install.
    pub(in crate::kits) fn developed_digests(&self) -> BTreeMap<String, Option<String>> {
        let kits = self.environment.paths().kits();
        self.kit_state()
            .developing
            .into_iter()
            .map(|id| {
                let digest = WorkerPackage::read(&kits.join(&id)).ok().map(|p| p.digest);
                (id, digest)
            })
            .collect()
    }

    /// An install that replaced a kit being developed brought somebody's
    /// package, not the author's edits: the switch goes off, so the package
    /// has to be reviewed. Scripts can install kits.
    pub(in crate::kits) fn end_replaced_development(
        &mut self,
        before: &BTreeMap<String, Option<String>>,
    ) {
        let after = self.developed_digests();
        let replaced: Vec<_> = before
            .iter()
            .filter(|(id, d)| after.get(*id) != Some(d))
            .collect();
        if replaced.is_empty() {
            return;
        }
        let path = self.environment.paths().kit_state();
        let mut state = self.kit_state();
        for (id, _) in replaced {
            state.developing.remove(id);
        }
        if let Err(error) = state.write(&path) {
            self.status = error;
        }
    }
}
