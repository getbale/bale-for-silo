//! The server's JSON objects, read as the generated client read them: a field that is missing, null or of another type
//! is no field, and costs nothing else.

use std::collections::HashMap;
use std::fmt;

use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;

use crate::api::ApiError;

/// An object's fields that aren't null, in the server's own JSON. The last one of a name counts.
#[derive(Debug, Default)]
pub struct Fields<'a>(HashMap<String, &'a RawValue>);

impl<'a> Fields<'a> {
    /// Reads a whole answer. One that is empty or no object has no fields.
    pub fn read(answer: &'a [u8]) -> Result<Self, ApiError> {
        if answer.is_empty() {
            return Ok(Self::default());
        }
        let json = serde_json::from_slice(answer).map_err(|_| ApiError::Unreadable)?;
        Ok(Self::of(json))
    }

    fn of(json: &'a RawValue) -> Self {
        serde_json::from_str(json.get()).unwrap_or_default()
    }

    /// None also when the field is no `T`.
    pub fn get<T: Deserialize<'a>>(&self, name: &str) -> Option<T> {
        serde_json::from_str(self.0.get(name)?.get()).ok()
    }

    /// The entries of a list of objects. One that is no object is an entry without fields.
    pub fn list(&self, name: &str) -> Vec<Fields<'a>> {
        let entries: Option<Vec<&RawValue>> = self.get(name);
        entries.into_iter().flatten().map(Self::of).collect()
    }
}

impl<'de: 'a, 'a> Deserialize<'de> for Fields<'a> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor;

        impl<'de> Visitor<'de> for ObjectVisitor {
            type Value = Fields<'de>;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("an object")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut object: M) -> Result<Fields<'de>, M::Error> {
                let mut fields = HashMap::new();
                while let Some((name, value)) = object.next_entry::<String, &RawValue>()? {
                    if value.get() != "null" {
                        fields.insert(name, value);
                    }
                }
                Ok(Fields(fields))
            }
        }

        deserializer.deserialize_map(ObjectVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_costs_nothing_but_itself() {
        let answer = br#"{ "a": "x", "b": null, "c": [ 1.50 ], "d": 1e400, "e": "\ud800", "a": 1, "a": null }"#;
        let fields = Fields::read(answer).unwrap();
        assert_eq!(fields.get::<i32>("a"), Some(1));
        assert_eq!(fields.get::<String>("a"), None);
        for name in ["b", "d", "e", "f"] {
            assert_eq!(fields.get::<serde_json::Value>(name), None, "{name}");
        }
        assert_eq!(fields.get::<&RawValue>("c").unwrap().get(), "[ 1.50 ]");
    }

    #[test]
    fn a_list_keeps_a_place_for_what_is_no_object() {
        let answer = br#"{ "list": [{ "id": 1 }, null, "x", [], { "id": 2 }], "one": {} }"#;
        let fields = Fields::read(answer).unwrap();
        let ids: Vec<Option<i32>> = fields.list("list").iter().map(|e| e.get("id")).collect();
        assert_eq!(ids, [Some(1), None, None, None, Some(2)]);
        assert!(fields.list("one").is_empty());
        assert!(fields.list("none").is_empty());
    }

    #[test]
    fn an_answer_that_is_no_object_says_nothing() {
        for answer in ["", " null ", "[]", "\"x\"", "1", "{}"] {
            assert!(
                Fields::read(answer.as_bytes()).unwrap().0.is_empty(),
                "{answer}"
            );
        }
        for answer in ["<html>", "{", "{} {}", " "] {
            assert!(
                matches!(Fields::read(answer.as_bytes()), Err(ApiError::Unreadable)),
                "{answer}"
            );
        }
    }
}
