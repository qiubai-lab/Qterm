//! Optimistic draft writes. Offsets and limits are UTF-8 byte counts.
use qterm_core::domain::files::MAX_TEXT_FILE_BYTES;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_METADATA: usize = 64 * 1024;
// Two texts can each require six wire bytes per byte after JSON escaping.
pub const MAX_BODY: usize = 12 * MAX_TEXT_FILE_BYTES as usize + MAX_METADATA + 1024;

#[derive(Debug, Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Write {
    Full { revision: u64, value: Value },
    Patch { revision: u64, edit: Splice },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Splice {
    offset: usize,
    remove: usize,
    insert: String,
}

impl Splice {
    fn between(before: &str, after: &str) -> Self {
        let mut offset = before
            .bytes()
            .zip(after.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        while !before.is_char_boundary(offset) {
            offset -= 1;
        }
        let mut suffix = before[offset..]
            .bytes()
            .rev()
            .zip(after[offset..].bytes().rev())
            .take_while(|(a, b)| a == b)
            .count();
        while !before.is_char_boundary(before.len() - suffix) {
            suffix -= 1;
        }
        Self {
            offset,
            remove: before.len() - offset - suffix,
            insert: after[offset..after.len() - suffix].to_owned(),
        }
    }

    fn apply(self, base: &Value) -> Option<Value> {
        let text = base.get("content")?.as_str()?;
        let end = self.offset.checked_add(self.remove)?;
        if !text.is_char_boundary(self.offset) || !text.is_char_boundary(end) {
            return None;
        }
        let mut value = base.clone();
        let Value::String(content) = &mut value["content"] else {
            return None;
        };
        content.replace_range(self.offset..end, &self.insert);
        Some(value)
    }
}

impl Write {
    pub fn between(revision: u64, base: Option<&Value>, value: &Value) -> Self {
        if let Some(base) = base
            && let (Some(old), Some(new)) = (base.as_object(), value.as_object())
            && old.len() == new.len()
            && old
                .iter()
                .all(|(k, v)| k == "content" || new.get(k) == Some(v))
            && let (Some(before), Some(after)) =
                (base["content"].as_str(), value["content"].as_str())
        {
            return Self::Patch {
                revision,
                edit: Splice::between(before, after),
            };
        }
        let mut value = value.clone();
        // An unchanged file carries its text only once on the wire.
        if value["content"].is_string() && value["original"] == value["content"] {
            value["original"] = Value::Null;
        }
        Self::Full { revision, value }
    }

    pub fn revision(&self) -> u64 {
        match self {
            Self::Full { revision, .. } | Self::Patch { revision, .. } => *revision,
        }
    }

    /// Call only after checking the revision against the stored snapshot.
    pub fn apply(self, base: Option<&Value>) -> Option<Value> {
        match self {
            Self::Full { mut value, .. } => {
                if value.get("original") == Some(&Value::Null) {
                    value["original"] = Value::String(value.get("content")?.as_str()?.to_owned());
                }
                Some(value)
            }
            Self::Patch { edit, .. } => edit.apply(base?),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn diffs_round_trip_even_when_code_points_share_partial_bytes() {
        let cases = [
            "",
            "a",
            "开😀头",
            "开😁头",
            "开😀头x",
            "中é",
            "丮é",
            "a\u{301}",
            "👋\n中国",
        ];
        for a in cases {
            for b in cases {
                let base = json!({"content":a,"original":"old"});
                let next = json!({"content":b,"original":"old"});
                let write = Write::between(7, Some(&base), &next);
                assert!(matches!(write, Write::Patch { .. }));
                assert_eq!(write.apply(Some(&base)).unwrap(), next);
            }
        }
    }

    #[test]
    fn patches_use_confirmed_text_and_full_writes_reset_metadata() {
        let text = "a".repeat(64 * 1024);
        let mut base = json!({"content":text,"original":text,"revision":"file1"});
        let full = Write::between(0, None, &base);
        assert!(serde_json::to_value(&full).unwrap()["value"]["original"].is_null());
        assert_eq!(full.apply(None).unwrap(), base);
        for (i, c) in ['b', 'c'].into_iter().enumerate() {
            let mut next = base.clone();
            next["content"] = json!(format!("{}{c}", base["content"].as_str().unwrap()));
            let write = Write::between(i as u64 + 1, Some(&base), &next);
            assert!(serde_json::to_vec(&write).unwrap().len() < 100);
            base = write.apply(Some(&base)).unwrap();
            assert_eq!(base, next);
        }
        let next = json!({"content":text,"original":text,"revision":"file2"});
        assert!(matches!(
            Write::between(3, Some(&base), &next),
            Write::Full { .. }
        ));
        assert!(
            Write::between(4, Some(&next), &Value::Null)
                .apply(Some(&next))
                .unwrap()
                .is_null()
        );
    }

    #[test]
    fn malformed_or_ambiguous_edits_are_rejected() {
        let base = json!({"content":"中"});
        for (offset, remove) in [(0, 1), (2, 0), (4, 0), (3, usize::MAX)] {
            assert!(
                Splice {
                    offset,
                    remove,
                    insert: "x".into()
                }
                .apply(&base)
                .is_none()
            );
        }
        assert!(
            serde_json::from_value::<Write>(json!({"revision":1,"value":null,
            "edit":{"offset":0,"remove":0,"insert":""}}))
            .is_err()
        );
    }
}
