//! Shared response shapes for local and SFTP file operations.
pub use qterm_core::domain::files::MAX_IMAGE_FILE_BYTES;
use qterm_core::domain::files::{DirectoryListing, FileDocument, FileEntry};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub is_directory: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub modified_at: Option<u64>,
    pub permission_mode: Option<u32>,
}
impl From<FileEntry> for Entry {
    fn from(e: FileEntry) -> Self {
        Self {
            name: e.name,
            path: e.path,
            is_directory: e.is_directory,
            is_symlink: e.is_symlink,
            size: e.size,
            modified_at: e.modified_at,
            permission_mode: e.permission_mode,
        }
    }
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Directory {
    pub path: String,
    pub entries: Vec<Entry>,
}
impl From<DirectoryListing> for Directory {
    fn from(d: DirectoryListing) -> Self {
        Self {
            path: d.path,
            entries: d.entries.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Text {
    pub content: String,
    pub revision: String,
    pub size: u64,
    pub modified_at: Option<u64>,
}
impl TryFrom<FileDocument> for Text {
    type Error = std::string::FromUtf8Error;
    fn try_from(file: FileDocument) -> Result<Self, Self::Error> {
        let size = file.bytes.len() as u64;
        Ok(Self {
            content: String::from_utf8(file.bytes)?,
            revision: file.revision,
            size,
            modified_at: file.modified_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn json_has_existing_v1_names_and_byte_lengths() {
        let text = Text::try_from(FileDocument {
            bytes: "文".as_bytes().to_vec(),
            revision: "r".into(),
            modified_at: None,
        })
        .unwrap();
        assert_eq!(
            serde_json::to_value(text).unwrap(),
            serde_json::json!({"content":"文","revision":"r","size":3,"modifiedAt":null})
        );
        assert!(
            Text::try_from(FileDocument {
                bytes: vec![0xc1],
                revision: "r".into(),
                modified_at: None
            })
            .is_err()
        );
    }
}
