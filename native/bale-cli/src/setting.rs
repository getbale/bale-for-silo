//! `bale-cli setting`: one setting of a profile on the server.

use std::io::Write;

use bale_core::settings_calls::{Scope, clear, write};
use serde_json::Value;

use crate::failure::{Done, Failure};
use crate::session::Session;

pub struct Change {
    key: String,
    /// None: whatever applies without it does again.
    value: Option<Value>,
    scope: Scope,
}

impl Change {
    pub fn read(key: &str, value: &str, is_for_device: bool) -> Done<Self> {
        let simple = |value: &Value| !(value.is_null() || value.is_object() || value.is_array());
        let value = match value {
            "clear" => None,
            json => {
                let value = serde_json::from_str(json).ok().filter(simple);
                Some(value.ok_or(Failure::Misused(
                    "The value has to be true, false, a number or a JSON string.",
                ))?)
            }
        };
        Ok(Self {
            key: key.to_owned(),
            value,
            scope: match is_for_device {
                true => Scope::Device,
                false => Scope::Profile,
            },
        })
    }

    pub fn make(&self, session: &Session, profile: &str, out: &mut impl Write) -> Done {
        session.act_as(profile)?;
        let key = &self.key;
        let done = match &self.value {
            Some(value) => {
                session.ask(|api| write(api, key, self.scope, value))?;
                "set"
            }
            None => {
                session.ask(|api| clear(api, key, self.scope))?;
                "cleared"
            }
        };
        Ok(writeln!(out, "{key} {done} for {profile}")?)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_value_is_one_word_of_json() {
        let read = |value| Change::read("ui.title_art", value, false).map(|it| it.value);
        assert_eq!(read("false").unwrap(), Some(json!(false)));
        assert_eq!(read("2.5").unwrap(), Some(json!(2.5)));
        assert_eq!(read("\"on\"").unwrap(), Some(json!("on")));
        assert_eq!(read("clear").unwrap(), None);
        for refused in ["on", "null", "{}", "[1]", ""] {
            assert!(
                matches!(read(refused), Err(Failure::Misused(_))),
                "{refused}"
            );
        }
    }
}
