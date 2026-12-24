//! A worker kit's calls into Operandi and their answers as bytes: the same
//! [`Request`]s and [`Reply`]s a script in this process sends, packed
//! (postcard: points and indices travel as numbers, not text). Both ends are
//! the same build, so the form needs no version.
use crate::{Reply, Request};
use operandi_core::item_put::PreparedPuts;
use serde::{Deserialize, Serialize};

pub(crate) fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    postcard::to_stdvec(value).map_err(|e| format!("Couldn't send it to the kit's program: {e}"))
}

pub(crate) fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, String> {
    postcard::from_bytes(bytes).map_err(|e| e.to_string())
}

/// A kit's call, ready to serve. `put_items` meshes are built here, on the
/// thread that reads the pipe, so the app's turn only puts them in the scene.
pub(crate) fn request(bytes: &[u8]) -> Result<Request, String> {
    match decode(bytes).map_err(|e| format!("Unreadable kit call: {e}"))? {
        Request::PutEntries(label, entries) => {
            PreparedPuts::new(entries).map(|puts| Request::PutItems(label, puts))
        }
        request => Ok(request),
    }
}

pub(crate) fn reply(bytes: &[u8]) -> Reply {
    decode(bytes).unwrap_or_else(|e| Reply::Failed(format!("Unreadable answer from Operandi: {e}")))
}

/// What a job runs.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct JobCode {
    pub(crate) code: String,
    /// Shown in tracebacks.
    pub(crate) name: String,
}

/// JSON as text: postcard's form doesn't say what a value is, which reading
/// JSON values needs.
pub(crate) mod json {
    use serde::de::{DeserializeOwned, Error};
    use serde::{Deserialize, Deserializer, Serialize, Serializer, ser};

    pub(crate) fn serialize<T: Serialize, S: Serializer>(
        value: &T,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        s.serialize_str(&serde_json::to_string(value).map_err(ser::Error::custom)?)
    }

    pub(crate) fn deserialize<'de, T: DeserializeOwned, D: Deserializer<'de>>(
        d: D,
    ) -> Result<T, D::Error> {
        serde_json::from_str(&String::deserialize(d)?).map_err(D::Error::custom)
    }
}

/// Built meshes never travel: `Request::PutEntries` does. (`serde(skip)`
/// would number the variants after it differently when reading.)
pub(crate) mod built_here {
    use operandi_core::item_put::PreparedPuts;
    use serde::{Deserializer, Serializer, de, ser};

    const WHY: &str = "built meshes stay in their process";

    pub(crate) fn serialize<S: Serializer>(_: &PreparedPuts, _: S) -> Result<S::Ok, S::Error> {
        Err(ser::Error::custom(WHY))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(_: D) -> Result<PreparedPuts, D::Error> {
        Err(de::Error::custom(WHY))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CommandChange, QueryStart, SettingChange};
    use operandi_core::item_put::ItemPut;
    use operandi_core::script_mesh::MeshData;

    /// Not every request can be compared, so the packed bytes are.
    fn survives(sent: Request) {
        let bytes = encode(&sent).unwrap();
        let read: Request = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(format!("{read:?}"), format!("{sent:?}"));
    }

    fn data() -> serde_json::Map<String, serde_json::Value> {
        let serde_json::Value::Object(map) =
            serde_json::json!({"uvs": [[0.1, null]], "name": "ü", "deep": {"n": -1}})
        else {
            unreachable!()
        };
        map
    }

    #[test]
    fn calls_and_answers_survive_the_pipe() {
        survives(Request::Run("item.name {a b}".into()));
        survives(Request::GroupEnd);
        survives(Request::MeshGet(Some(u64::MAX), true));
        survives(Request::Bridge("item_get".into(), data()));
        survives(Request::Ask(data().into()));
        survives(Request::Settings("a".into(), None));
        survives(Request::SceneData("a".into(), None));
        let kept = SettingChange::Keep("k".into(), data().into());
        survives(Request::SceneData("a".into(), Some(kept)));
        survives(Request::Listen("a".into(), vec!["item_added".into()]));
        survives(Request::TakeChanges("a".into()));
        let null = SettingChange::Keep("k".into(), serde_json::Value::Null);
        survives(Request::Settings("a".into(), Some(null)));
        let gone = SettingChange::Forget("k".into());
        survives(Request::Settings("a".into(), Some(gone)));
        survives(Request::CommandState(
            Some("a".into()),
            CommandChange::default(),
        ));
        survives(Request::CommandState(
            None,
            CommandChange {
                command: "a.go".into(),
                enabled: Some(false),
                reason: Some("Connect first".into()),
                lit: Some(true),
            },
        ));
        survives(Request::QueryBegin(QueryStart {
            command: "a.count".into(),
            whole: true,
        }));
        survives(Request::QueryEnd);
        survives(Request::MeshSet {
            item: None,
            points: vec![[0.1, -2., f64::MIN_POSITIVE]],
            polygons: Some(vec![vec![0, 1, u32::MAX], vec![]]),
            data: data(),
        });
        let mesh = MeshData {
            points: vec![[1., 2., 3.]],
            polygons: vec![vec![0, 0, 0]],
        };
        let Reply::Mesh(7, read) = reply(&encode(&Reply::Mesh(7, mesh.clone())).unwrap()) else {
            panic!("a mesh comes back as a mesh");
        };
        assert_eq!(read, mesh);
        assert!(matches!(reply(b"\xff"), Reply::Failed(_)));
    }

    #[test]
    fn put_items_is_built_and_checked_on_arrival() {
        let entry = |points: usize| ItemPut {
            mesh: Some(MeshData {
                points: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]][..points].to_vec(),
                polygons: vec![vec![0, 1, 2]],
            }),
            ..Default::default()
        };
        let send =
            |n| request(&encode(&Request::PutEntries("Put".into(), vec![entry(n)])).unwrap());
        assert!(matches!(send(3), Ok(Request::PutItems(..))));
        let refused = send(2).unwrap_err();
        assert!(refused.starts_with("Entry 0: "), "{refused}");
    }
}
