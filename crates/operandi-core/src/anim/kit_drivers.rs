//! Validation and combination of saved kit driver batches. The graph
//! scheduler supplies compatible results in the saved stack order.
use crate::{Result, Scene};
use operandi_kit_api::identity::ItemId;
use operandi_kit_api::value::{ChannelAddress, Value};

pub use crate::scene_items::kit_driver::{DriverMix, DriverOutput, DriverRecord, DriverStack};

pub(crate) fn replace(scene: &mut Scene, item: ItemId, drivers: DriverStack) -> Result<()> {
    for driver in drivers.records() {
        for input in driver.inputs.iter().flatten() {
            super::kit_channels::describe(scene, input.clone())?;
        }
        for output in &driver.outputs {
            let descriptor = super::kit_channels::describe(
                scene,
                ChannelAddress {
                    item,
                    key: output.channel.clone(),
                },
            )?;
            if !descriptor.keyable
                || matches!(output.mix, DriverMix::Blend { .. })
                    && !matches!(descriptor.value, Value::Number(_))
            {
                return Err(format!(
                    "Driver mode is incompatible with {}",
                    output.channel
                ));
            }
        }
    }
    scene
        .item_mut(item.0)
        .ok_or("Missing driver item")?
        .common
        .kit_drivers = drivers;
    Ok(())
}

/// Combine a single already validated batch with the accumulated channel
/// values. Missing callbacks are skipped by the caller, retaining those values.
pub fn combine(driver: &DriverRecord, previous: &[Value], reply: &[Value]) -> Result<Vec<Value>> {
    if previous.len() != driver.outputs.len() || reply.len() != driver.outputs.len() {
        return Err("Kit driver reply length does not match its outputs".into());
    }
    driver
        .outputs
        .iter()
        .zip(previous)
        .zip(reply)
        .map(|((output, current), incoming)| mix(output.mix, current, incoming))
        .collect()
}

fn mix(mode: DriverMix, current: &Value, incoming: &Value) -> Result<Value> {
    match (mode, current, incoming) {
        (DriverMix::Blend { weight }, Value::Number(a), Value::Number(b))
            if a.is_finite() && b.is_finite() && (0.0..=1.0).contains(&weight) =>
        {
            let value = a * (1.0 - weight) + b * weight;
            if value.is_finite() {
                return Ok(Value::Number(value));
            }
        }
        (DriverMix::Override, Value::Number(_), Value::Number(v)) if v.is_finite() => {
            return Ok(incoming.clone());
        }
        (DriverMix::Override, Value::Bool(_), Value::Bool(_))
        | (DriverMix::Override, Value::Integer(_), Value::Integer(_)) => {
            return Ok(incoming.clone());
        }
        _ => {}
    }
    Err("Kit driver returned an incompatible channel value".into())
}
