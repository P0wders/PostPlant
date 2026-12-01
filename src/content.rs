//! Names for the content IDs in match documents (agents, maps, weapons, …).
//!
//! Match documents only carry IDs. [`Content`] reads names from either
//! * Riot's `VAL-CONTENT-V1` response (`/val/content/v1/contents`): top-level
//!   lists of `{ "name", "id", "assetPath" }`, or
//! * a community content API response such as `https://valorant-api.com/v1/agents`:
//!   `{ "data": [{ "uuid", "displayName", "mapUrl" }] }`.
//!
//! Several sources can be merged into one [`Content`] with [`Content::extend_json`].

use crate::Result;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct Content {
    /// Lower-case ID (or asset path) → name.
    names: HashMap<String, String>,
}

impl Content {
    pub fn new() -> Content {
        Content::default()
    }

    /// Reads names from a content document (see the module docs).
    pub fn from_json(json: &str) -> Result<Content> {
        let mut c = Content::new();
        c.extend_json(json)?;
        Ok(c)
    }

    /// Adds the names from another content document.
    pub fn extend_json(&mut self, json: &str) -> Result<()> {
        let v: Value = serde_json::from_str(json)?;
        self.walk(&v);
        Ok(())
    }

    fn walk(&mut self, v: &Value) {
        match v {
            Value::Array(items) => items.iter().for_each(|i| self.walk(i)),
            Value::Object(o) => {
                let name = ["displayName", "name"]
                    .iter()
                    .find_map(|k| o.get(*k).and_then(Value::as_str));
                if let Some(name) = name {
                    for key in ["id", "uuid", "assetPath", "mapUrl"] {
                        if let Some(id) = o.get(key).and_then(Value::as_str) {
                            self.insert(id, name);
                        }
                    }
                }
                for child in o.values().filter(|c| c.is_array() || c.is_object()) {
                    self.walk(child);
                }
            }
            _ => {}
        }
    }

    /// Names an ID (IDs are matched without regard to case).
    pub fn insert(&mut self, id: &str, name: &str) {
        if !id.is_empty() && !name.is_empty() {
            self.names
                .entry(id.to_ascii_lowercase())
                .or_insert_with(|| name.to_string());
        }
    }

    /// The name for a content ID or map asset path.
    pub fn name(&self, id: &str) -> Option<&str> {
        self.names.get(&id.to_ascii_lowercase()).map(String::as_str)
    }

    /// The name, or the ID itself when unknown.
    pub fn name_or_id<'a>(&'a self, id: &'a str) -> &'a str {
        self.name(id).unwrap_or(id)
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}
