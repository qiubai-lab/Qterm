//! Saved addresses belong to the device. Entry identity is the canonical
//! origin. Authentication and session handles are deliberately unrepresentable.
use crate::{Desktop, account::Result};
use atomic_write_file::AtomicWriteFile;
use qterm_core::infrastructure::persistence::configuration_gate;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{ErrorKind, Read, Write},
    path::Path,
};

const LIMIT: usize = 100;
const MAX_BYTES: u64 = 512 * 1024;
const INVALID: &str = "本机服务器列表损坏或版本不兼容，已保留原文件";

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub name: String,
    pub origin: String,
    /// Device-local, opaque sRGB (0xRRGGBB). Absent entries follow the theme.
    #[serde(rename = "iconColor", default, skip_serializing_if = "Option::is_none")]
    pub icon_color: Option<u32>,
}

impl Entry {
    pub fn new(name: &str, address: &str) -> Result<Self> {
        Self::with_icon_color(name, address, None)
    }

    pub fn with_icon_color(name: &str, address: &str, icon_color: Option<u32>) -> Result<Self> {
        if icon_color.is_some_and(|color| color > 0xffffff) {
            return Err("无效的工作区图标颜色".into());
        }
        let url = qterm_client::endpoint(address, true).map_err(|e| e.to_string())?;
        let origin = url.origin().ascii_serialization();
        let name = match name.trim() {
            "" => url.host_str().ok_or("无效的主机")?,
            other => other,
        };
        if origin.len() > 2048 || name.chars().count() > 80 || name.chars().any(char::is_control) {
            return Err("请输入有效的服务器地址与不超过 80 个字符的名称".into());
        }
        Ok(Self {
            name: name.into(),
            origin,
            icon_color,
        })
    }

    fn normalized(&self) -> Result<Self> {
        Self::with_icon_color(&self.name, &self.origin, self.icon_color)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Book {
    schema_version: u8,
    entries: Vec<Entry>,
}
impl Book {
    fn load(path: &Path) -> Result<Self> {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Ok(Self {
                    schema_version: 1,
                    entries: Vec::new(),
                });
            }
            Ok(meta) if meta.is_file() && meta.len() <= MAX_BYTES => {}
            _ => return Err(INVALID.into()),
        }
        let mut data = Vec::new();
        fs::File::open(path)
            .map_err(|_| INVALID)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut data)
            .map_err(|_| INVALID)?;
        let book: Self = serde_json::from_slice(&data).map_err(|_| INVALID)?;
        let mut used = HashSet::new();
        if data.len() as u64 > MAX_BYTES
            || book.schema_version != 1
            || book.entries.len() > LIMIT
            || book.entries.iter().any(|entry| {
                entry.normalized().as_ref() != Ok(entry) || !used.insert(&entry.origin)
            })
        {
            return Err(INVALID.into());
        }
        Ok(book)
    }
}

pub enum Change {
    Save {
        previous: Option<Entry>,
        entry: Entry,
    },
    Delete(Entry),
    Used(String),
}

impl Desktop {
    pub fn saved_servers(&self) -> Result<Vec<Entry>> {
        let _guard = configuration_gate::lock();
        Ok(Book::load(&self.root.join("device/servers-gpui.json"))?.entries)
    }
    pub fn change_server(&self, change: Change) -> Result<Vec<Entry>> {
        let _guard = configuration_gate::lock();
        let path = self.root.join("device/servers-gpui.json");
        let mut book = Book::load(&path)?;
        let entries = &mut book.entries;
        let remove = |entries: &mut Vec<Entry>, old: Entry| -> Result<()> {
            let index = entries
                .iter()
                .position(|e| *e == old)
                .ok_or("记录已更改，请刷新后重试")?;
            entries.remove(index);
            Ok(())
        };
        match change {
            Change::Save { previous, entry } => {
                let entry = entry.normalized()?;
                if let Some(old) = previous {
                    remove(entries, old)?;
                }
                if entries.iter().any(|e| e.origin == entry.origin) {
                    return Err("这个服务器地址已经保存".into());
                }
                if entries.len() >= LIMIT {
                    return Err("最多保存 100 个服务器地址".into());
                }
                entries.insert(0, entry);
            }
            Change::Delete(entry) => remove(entries, entry)?,
            Change::Used(origin) => {
                let Some(i) = entries.iter().position(|e| e.origin == origin) else {
                    return Ok(book.entries);
                };
                if i == 0 {
                    return Ok(book.entries);
                }
                entries[..=i].rotate_right(1);
            }
        }
        let failed = "本机服务器列表保存失败";
        let mut out = AtomicWriteFile::open(&path).map_err(|_| failed)?;
        serde_json::to_writer(&mut out, &book).map_err(|_| failed)?;
        out.write_all(b"\n").map_err(|_| failed)?;
        out.commit().map_err(|_| failed)?;
        Ok(book.entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn icon_colors_follow_origins_across_save_reorder_and_reset() {
        let temp = tempfile::tempdir().unwrap();
        let host =
            Desktop::open(temp.path().to_owned(), tokio::runtime::Handle::current()).unwrap();
        let path = temp.path().join("device/servers-gpui.json");
        let legacy = br#"{"schemaVersion":1,"entries":[{"name":"dev","origin":"https://a.test"}]}"#;
        fs::write(&path, legacy).unwrap();
        let plain = Entry::new("dev", "https://a.test").unwrap();
        assert_eq!(host.saved_servers().unwrap(), std::slice::from_ref(&plain));
        assert_eq!(fs::read(&path).unwrap(), legacy);

        let a = Entry::with_icon_color("dev", "https://A.test:443/", Some(0x00abcd)).unwrap();
        let b = Entry::with_icon_color("dev", "https://b.test", Some(0)).unwrap();
        let save = |old, entry| {
            host.change_server(Change::Save {
                previous: old,
                entry,
            })
        };
        save(Some(plain.clone()), a.clone()).unwrap();
        assert!(save(Some(plain.clone()), plain.clone()).is_err());
        save(None, b.clone()).unwrap();
        host.change_server(Change::Used(a.origin.clone())).unwrap();
        assert_eq!(host.saved_servers().unwrap(), [a.clone(), b.clone()]);
        save(Some(a), plain.clone()).unwrap();
        assert_eq!(host.saved_servers().unwrap(), [plain, b.clone()]);
        host.change_server(Change::Delete(b)).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap().trim(),
            std::str::from_utf8(legacy).unwrap()
        );
    }

    #[tokio::test]
    async fn invalid_icon_colors_do_not_overwrite_the_book() {
        let temp = tempfile::tempdir().unwrap();
        let host =
            Desktop::open(temp.path().to_owned(), tokio::runtime::Handle::current()).unwrap();
        let path = temp.path().join("device/servers-gpui.json");
        let mut invalid = Entry::new("dev", "https://a.test").unwrap();
        invalid.icon_color = Some(0x1000000);
        assert!(
            host.change_server(Change::Save {
                previous: None,
                entry: invalid
            })
            .is_err()
        );
        assert!(!path.exists());
        let bad = br#"{"schemaVersion":1,"entries":[{"name":"dev","origin":"https://a.test","iconColor":16777216}]}"#;
        fs::write(&path, bad).unwrap();
        assert!(
            host.change_server(Change::Used("https://a.test".into()))
                .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), bad);
    }

    #[tokio::test]
    async fn saves_explicit_origins_only_and_does_not_touch_unknown_data() {
        let temp = tempfile::tempdir().unwrap();
        let host =
            Desktop::open(temp.path().to_owned(), tokio::runtime::Handle::current()).unwrap();
        let path = temp.path().join("device/servers-gpui.json");
        for raw in [
            "https://u:p@a.test",
            "https://a.test/x",
            "https://a.test/?token=secret",
        ] {
            assert!(Entry::new("bad", raw).is_err());
        }
        host.change_server(Change::Used("https://other.test".into()))
            .unwrap();
        assert!(!path.exists());
        let a = Entry::new(" 服务 A ", "https://A.test:443/").unwrap();
        let b = Entry::new("", "http://b.test:8000").unwrap();
        let add = |entry| {
            host.change_server(Change::Save {
                previous: None,
                entry,
            })
        };
        assert_eq!(a.origin, "https://a.test");
        assert_eq!(a.name, "服务 A");
        assert_eq!(add(a.clone()).unwrap(), vec![a.clone()]);
        assert!(add(a.clone()).is_err());
        add(b.clone()).unwrap();
        assert_eq!(
            host.change_server(Change::Used(a.origin.clone())).unwrap(),
            vec![a.clone(), b.clone()]
        );
        assert!(
            host.change_server(Change::Save {
                previous: Some(a.clone()),
                entry: b.clone()
            })
            .is_err()
        );
        assert_eq!(host.saved_servers().unwrap().len(), 2);
        host.change_server(Change::Delete(a.clone())).unwrap();
        assert!(host.change_server(Change::Delete(a)).is_err());
        let body: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            body,
            serde_json::json!({"schemaVersion":1,"entries":[{"name":"b.test","origin":"http://b.test:8000"}]})
        );
        let future = br#"{"schemaVersion":2,"entries":[]}"#;
        fs::write(&path, future).unwrap();
        assert!(add(b).is_err());
        assert_eq!(fs::read(&path).unwrap(), future);
    }
}
