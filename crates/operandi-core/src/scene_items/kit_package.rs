//! Authored package attachments on ordinary items. Opening a scene needs no kit.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A package is a settings record. Bulk data belongs in a separate asset.
const MAX_PACKAGE_BYTES: usize = 64 * 1024;
const MAX_PACKAGES_PER_ITEM: usize = 32;
const MAX_KIND_BYTES: usize = 256;
const MAX_DATA_DEPTH: usize = 32;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PackageRecord {
    pub version: u32,
    pub data: Value,
    /// Envelope extensions from newer hosts also survive a load/save.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl PackageRecord {
    pub fn new(version: u32, data: Value) -> Self {
        Self {
            version,
            data,
            extra: BTreeMap::new(),
        }
    }

    pub(crate) fn validate(&self) -> crate::Result<()> {
        if self.version == 0 || !self.data.is_object() {
            return Err("A kit package needs a version and a settings object".into());
        }
        for (key, value) in &self.extra {
            if matches!(key.as_str(), "version" | "data") || !bounded_depth(value, 0) {
                return Err("Invalid kit package extension".into());
            }
        }
        if !bounded_depth(&self.data, 0) {
            return Err("Kit package settings are nested too deeply".into());
        }
        let mut budget = ByteBudget(MAX_PACKAGE_BYTES);
        serde_json::to_writer(&mut budget, self).map_err(|_| "Kit package is too large".into())
    }
}

pub(crate) fn validate_settings(version: u32, data: &Value) -> crate::Result<()> {
    if version == 0 || !data.is_object() || !bounded_depth(data, 0) {
        return Err("Kit settings need a valid version and a bounded settings object".into());
    }
    let mut budget = ByteBudget(MAX_PACKAGE_BYTES);
    serde_json::to_writer(&mut budget, data).map_err(|_| "Kit settings are too large".into())
}

fn bounded_depth(value: &Value, depth: usize) -> bool {
    if depth > MAX_DATA_DEPTH {
        return false;
    }
    match value {
        Value::Array(values) => values.iter().all(|v| bounded_depth(v, depth + 1)),
        Value::Object(values) => values.values().all(|v| bounded_depth(v, depth + 1)),
        _ => true,
    }
}

struct ByteBudget(usize);

impl std::io::Write for ByteBudget {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 = self
            .0
            .checked_sub(bytes.len())
            .ok_or_else(|| std::io::Error::other("Package byte budget exceeded"))?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Packages(Option<Arc<BTreeMap<String, PackageRecord>>>);

impl Serialize for Packages {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.iter())
    }
}

impl Packages {
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    fn len(&self) -> usize {
        self.0.as_deref().map_or(0, BTreeMap::len)
    }

    pub fn get(&self, kind: &str) -> Option<&PackageRecord> {
        self.0.as_deref()?.get(kind)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &PackageRecord)> {
        self.0
            .iter()
            .flat_map(|records| records.iter())
            .map(|(kind, record)| (kind.as_str(), record))
    }

    pub(crate) fn attach(&mut self, kind: String, record: PackageRecord) -> crate::Result<()> {
        validate_kind(&kind)?;
        record.validate()?;
        if self.get(&kind).is_some() {
            return Err(format!("Package {kind} is already attached"));
        }
        if self.len() >= MAX_PACKAGES_PER_ITEM {
            return Err("Too many packages on the item".into());
        }
        Arc::make_mut(self.0.get_or_insert_with(Arc::default)).insert(kind, record);
        Ok(())
    }

    pub(crate) fn change(
        &mut self,
        kind: &str,
        version: u32,
        change: impl FnOnce(&mut PackageRecord) -> crate::Result<()>,
    ) -> crate::Result<()> {
        let mut next = self.compatible(kind, version)?.clone();
        change(&mut next)?;
        next.validate()?;
        Arc::make_mut(self.0.get_or_insert_with(Arc::default)).insert(kind.to_owned(), next);
        Ok(())
    }

    pub(crate) fn detach(&mut self, kind: &str, version: u32) -> crate::Result<()> {
        self.compatible(kind, version)?;
        if self.len() == 1 {
            self.0 = None;
        } else if let Some(records) = &mut self.0 {
            Arc::make_mut(records).remove(kind);
        }
        Ok(())
    }

    pub(crate) fn compatible(&self, kind: &str, version: u32) -> crate::Result<&PackageRecord> {
        let record = self
            .get(kind)
            .ok_or_else(|| format!("Missing package {kind}"))?;
        if record.version != version {
            return Err(format!(
                "Package {kind} v{} is read-only for schema v{version}",
                record.version
            ));
        }
        Ok(record)
    }
}

impl<'de> Deserialize<'de> for Packages {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct PackagesVisitor;
        impl<'de> serde::de::Visitor<'de> for PackagesVisitor {
            type Value = Packages;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a map of qualified kit package records")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Packages, A::Error> {
                let mut packages = Packages::default();
                while let Some(kind) = map.next_key::<String>()? {
                    if packages.len() == MAX_PACKAGES_PER_ITEM || packages.get(&kind).is_some() {
                        return Err(serde::de::Error::custom(
                            "Too many or duplicate kit packages",
                        ));
                    }
                    let record = map.next_value::<PackageRecord>()?;
                    packages
                        .attach(kind, record)
                        .map_err(serde::de::Error::custom)?;
                }
                Ok(packages)
            }
        }
        d.deserialize_map(PackagesVisitor)
    }
}

pub(crate) fn validate_kind(kind: &str) -> crate::Result<()> {
    let valid_segment = |segment: &str| {
        !segment.is_empty()
            && segment
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    };
    if kind.len() > MAX_KIND_BYTES || !kind.contains('.') || !kind.split('.').all(valid_segment) {
        return Err("A kit package needs a qualified kind name".into());
    }
    Ok(())
}

pub(crate) fn scene_has_packages(scene: &crate::Scene) -> bool {
    scene
        .items
        .iter()
        .any(|item| !item.common.kit_packages.is_empty() || !item.common.kit_drivers.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn kit_edit_rejects_oversized_and_duplicate_saved_packages() {
        let large = json!({"loom.profile": {"version": 1, "data": {"label": "a".repeat(MAX_PACKAGE_BYTES)}}});
        assert!(serde_json::from_value::<Packages>(large).is_err());
        let duplicate =
            r#"{"loom.profile":{"version":1,"data":{}},"loom.profile":{"version":2,"data":{}}}"#;
        assert!(serde_json::from_str::<Packages>(duplicate).is_err());
    }

    #[test]
    fn kit_edit_preserves_a_future_version_without_interpreting_settings() {
        let future = json!({"loom.profile": {
            "version": 42, "data": {"unknown": {"values": [0, null, false]}},
            "extra": "keep"
        }});
        let read = serde_json::from_value::<Packages>(future.clone()).unwrap();
        assert_eq!(serde_json::to_value(read).unwrap(), future);
    }
}
