use super::*;
use similar::{ChangeTag, TextDiff};
pub struct Diff {
    pub lines: Vec<Line>,
    pub added: usize,
    pub removed: usize,
}
pub struct Line {
    pub kind: Kind,
    pub number: usize,
    pub text: String,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Context,
    Insert,
    Delete,
    Info,
}

fn text(version: GitConflictVersionDto) -> Option<String> {
    match version.kind {
        GitConflictContentKindDto::Missing => Some(String::new()),
        GitConflictContentKindDto::Text => version.content,
        _ => None,
    }
}
pub(super) async fn compute(
    before: GitConflictVersionDto,
    after: GitConflictVersionDto,
) -> Result<Diff> {
    spawn_blocking(move || {
        let mut result = Diff {
            lines: vec![],
            added: 0,
            removed: 0,
        };
        let (Some(a), Some(b)) = (text(before), text(after)) else {
            result.lines.push(Line {
                kind: Kind::Info,
                number: 0,
                text: "二进制文件或内容无法预览".into(),
            });
            return result;
        };
        let diff = TextDiff::configure()
            .timeout(Duration::from_millis(250))
            .diff_lines(&a, &b);
        for change in diff.iter_all_changes() {
            if result.lines.len() >= 50_000 {
                result.lines.push(Line {
                    kind: Kind::Info,
                    number: 0,
                    text: "仅预览前 50,000 行".into(),
                });
                break;
            }
            let kind = match change.tag() {
                ChangeTag::Delete => {
                    result.removed += 1;
                    Kind::Delete
                }
                ChangeTag::Insert => {
                    result.added += 1;
                    Kind::Insert
                }
                _ => Kind::Context,
            };
            let number = change.new_index().or(change.old_index()).unwrap_or(0) + 1;
            let value = change.value().trim_end_matches(['\n', '\r']);
            let text = if value.len() > 4096 {
                format!("{}…", &value[..value.floor_char_boundary(4096)])
            } else {
                value.to_owned()
            };
            result.lines.push(Line { number, kind, text });
        }
        result
    })
    .await
    .map_err(|_| "无法计算文件差异".into())
}
