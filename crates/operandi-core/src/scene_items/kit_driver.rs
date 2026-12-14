//! Saved channel driver setup. Results and worker registration stay outside the scene.
use operandi_kit_api::value::ChannelAddress;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::Arc;

const MAX_DRIVERS: usize = 32;
const MAX_CHANNELS_PER_DRIVER: usize = 64;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverRecord {
    pub kind: String,
    pub version: u32,
    pub settings: serde_json::Value,
    /// Null bindings use the corresponding declared default.
    pub inputs: Vec<Option<ChannelAddress>>,
    /// Every output belongs to the item that owns the stack.
    pub outputs: Vec<DriverOutput>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverOutput {
    pub channel: String,
    pub mix: DriverMix,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum DriverMix {
    Override,
    Blend { weight: f64 },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DriverStack(Option<Arc<[DriverRecord]>>);

impl Serialize for DriverStack {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.records().serialize(serializer)
    }
}

impl DriverStack {
    pub fn new(records: Vec<DriverRecord>) -> crate::Result<Self> {
        if records.len() > MAX_DRIVERS {
            return Err("Too many channel drivers on the item".into());
        }
        for driver in &records {
            driver.validate()?;
        }
        Ok(Self((!records.is_empty()).then(|| records.into())))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    pub fn records(&self) -> &[DriverRecord] {
        self.0.as_deref().unwrap_or_default()
    }
}

impl<'de> Deserialize<'de> for DriverStack {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::new(Vec::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

impl DriverRecord {
    fn validate(&self) -> crate::Result<()> {
        super::kit_package::validate_kind(&self.kind)?;
        if self.inputs.len() > MAX_CHANNELS_PER_DRIVER
            || self.outputs.is_empty()
            || self.outputs.len() > MAX_CHANNELS_PER_DRIVER
        {
            return Err("Kit driver has an invalid number of inputs or outputs".into());
        }
        super::kit_package::validate_settings(self.version, &self.settings)?;
        let mut output_names = std::collections::BTreeSet::new();
        for output in &self.outputs {
            if !output_names.insert(&output.channel) || output.channel.is_empty() {
                return Err("Kit driver output must name a distinct channel".into());
            }
            if let DriverMix::Blend { weight } = output.mix
                && !(0.0..=1.0).contains(&weight)
            {
                return Err("Kit driver blend weight must be in 0–1".into());
            }
        }
        Ok(())
    }
}

pub(crate) fn has_unbound_inputs(scene: &crate::Scene) -> bool {
    scene
        .items
        .iter()
        .flat_map(|item| item.common.kit_drivers.records())
        .any(|driver| driver.inputs.iter().any(Option::is_none))
}
