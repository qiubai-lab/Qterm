//! Compare both sides with the last confirmed pair. One pass in dependency order,
//! so discarded conflicts and unselected items never introduce dangling references.
#[cfg(test)]
mod tests;
use super::configuration_merge::{planner::listener, unique_name};
use crate::domain::{
    configuration_merge::{MergeOptions, MergeResult},
    configuration_sync::*,
    profile::AuthPreference,
};
use std::collections::{HashMap, HashSet};

pub fn plan(
    local: &Manifest,
    remote: &Manifest,
    links: &[Link],
    direction: Direction,
    options: MergeOptions,
    selection: &Selection,
) -> MergeResult<Plan> {
    let (source, target) = match direction {
        Direction::Upload => (local, remote),
        Direction::Download => (remote, local),
    };
    let mut targets = HashMap::new();
    for item in &target.items {
        if targets.insert(item.key(), item.clone()).is_some() {
            return Err("目标清单包含重复记录");
        }
    }
    let mut base = HashMap::new();
    let mut owned = HashSet::new();
    for link in links {
        let (a, b, _, _) = link.sides(direction);
        base.insert(Key(link.kind, a.into()), link);
        owned.insert(Key(link.kind, b.into()));
    }
    let mut ctx = Planner {
        direction,
        options,
        selection,
        base,
        owned,
        targets,
        mapped: HashMap::new(),
        result: Plan {
            links: links.to_vec(),
            ..Default::default()
        },
    };
    let mut seen = HashSet::new();
    for item in &source.items {
        if !seen.insert(item.key()) {
            return Err("来源清单包含重复记录");
        }
    }
    let mut done = HashSet::new();
    for kind in [Kind::Credential, Kind::Group, Kind::Profile, Kind::Network] {
        let mut pending: Vec<_> = source.items.iter().filter(|i| i.kind() == kind).collect();
        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|item| {
                if let Data::Profile { jumps, .. } = &item.data
                    && jumps.iter().any(|id| !done.contains(id))
                {
                    return true;
                }
                ctx.visit(item);
                if kind == Kind::Profile {
                    done.insert(item.id.clone());
                }
                false
            });
            if before == pending.len() {
                return Err("跳板机路径存在循环或引用缺失");
            }
        }
    }
    Ok(ctx.result)
}
struct Planner<'a> {
    direction: Direction,
    options: MergeOptions,
    selection: &'a Selection,
    base: HashMap<Key, &'a Link>,
    owned: HashSet<Key>,
    targets: HashMap<Key, Item>,
    mapped: HashMap<Key, String>,
    result: Plan,
}
impl Planner<'_> {
    fn resolve(&self, kind: Kind, id: &str) -> Option<String> {
        let key = Key(kind, id.into());
        self.mapped.get(&key).cloned().or_else(|| {
            let (_, target, _, _) = self.base.get(&key)?.sides(self.direction);
            self.targets
                .contains_key(&Key(kind, target.into()))
                .then(|| target.to_owned())
        })
    }
    fn remap(&self, item: &mut Item, prior: Option<&Item>) -> MergeResult<&'static str> {
        let mut note = "";
        match &mut item.data {
            Data::Profile {
                auth,
                group,
                credential,
                jumps,
                ..
            } => {
                if self.direction == Direction::Upload && *auth == AuthPreference::SshAgent {
                    return Err("服务端不支持 SSH Agent");
                }
                if let Some(id) = group {
                    *id = self.resolve(Kind::Group, id).ok_or("请同时选择所属分组")?;
                }
                if let Some(id) = credential {
                    *credential = self.resolve(Kind::Credential, id);
                    if credential.is_none() {
                        if let Some(Item {
                            data:
                                Data::Profile {
                                    credential: bound,
                                    auth: old,
                                    ..
                                },
                            ..
                        }) = prior
                            && old == auth
                        {
                            *credential = bound.clone();
                        }
                        note = if credential.is_some() {
                            "保留目标凭证绑定"
                        } else {
                            "凭证未同步，需重新绑定"
                        };
                    }
                }
                for jump in jumps {
                    *jump = self
                        .resolve(Kind::Profile, jump)
                        .ok_or("请同时选择所需跳板机及凭证")?;
                    if !matches!(
                        self.targets
                            .get(&Key(Kind::Profile, jump.clone()))
                            .map(|i| &i.data),
                        Some(
                            Data::Profile {
                                credential: Some(_),
                                ..
                            } | Data::Profile {
                                auth: AuthPreference::SshAgent,
                                ..
                            }
                        )
                    ) {
                        return Err("跳板机缺少已绑定的凭证");
                    }
                }
            }
            Data::Network { profile, rule } => {
                *profile = self
                    .resolve(Kind::Profile, profile)
                    .ok_or("请同时选择对应连接")?;
                note = if self.targets.values().any(|i| {
                    matches!(&i.data,Data::Network{rule:r,..} if listener(r)==listener(rule))
                        && prior.is_none_or(|p| p.id != i.id)
                }) {
                    "监听地址和端口可能冲突，保持停止"
                } else {
                    "同步后保持停止"
                };
            }
            _ => {}
        }
        Ok(note)
    }
    fn visit(&mut self, src: &Item) {
        let key = src.key();
        let kind = src.kind();
        let enabled = kind.selected(self.options) && !self.selection.excluded.contains(&key);
        let prior = self.base.get(&key).map(|l| l.sides(self.direction));
        let known = prior.and_then(|(_, b, _, _)| self.targets.get(&Key(kind, b.into())));
        let mut item = src.clone();
        let mut note = match self.remap(&mut item, known) {
            Ok(n) => n,
            Err(note) => {
                if enabled {
                    self.result.rows.push(Row {
                        source: key,
                        name: src.name.clone(),
                        target: String::new(),
                        previous: None,
                        action: Action::Blocked,
                        conflict: false,
                        note,
                    });
                }
                return;
            }
        };
        let compatible = |i: &&Item| i.kind() == kind && !self.owned.contains(&i.key());
        let equal = |i: &&Item| {
            if i.name != item.name {
                return false;
            }
            if i.data == item.data {
                return true;
            }
            // A connection-only operation must not clear an existing target
            // binding. Compare the rest of the connection without that ID.
            if !self.options.credentials && kind == Kind::Profile {
                let mut comparable = i.data.clone();
                if let Data::Profile { credential, .. } = &mut comparable {
                    *credential = None;
                }
                let mut source = item.data.clone();
                if let Data::Profile { credential, .. } = &mut source {
                    *credential = None;
                }
                return source == comparable;
            }
            false
        };
        let same = if prior.is_none() {
            self.targets
                .values()
                .filter(compatible)
                .filter(equal)
                .min_by_key(|i| (i.id != src.id, &i.id))
                .or_else(|| {
                    self.targets
                        .values()
                        .filter(compatible)
                        .filter(|i| i.name.eq_ignore_ascii_case(&src.name) || i.id == src.id)
                        .min_by_key(|i| (i.id != src.id, &i.id))
                })
        } else {
            None
        };
        let target = known.or(same);
        if !enabled {
            if let Some(i) = target
                && (known.is_some() || equal(&i))
            {
                self.mapped.insert(key, i.id.clone());
            }
            return;
        }
        if !self.options.credentials
            && let Some(Item {
                data:
                    Data::Profile {
                        auth: prior,
                        credential: Some(bound),
                        ..
                    },
                ..
            }) = target
            && let Data::Profile {
                auth, credential, ..
            } = &mut item.data
            && prior == auth
        {
            *credential = Some(bound.clone());
            note = "保留目标凭证绑定";
        }
        let mut row = Row {
            source: key.clone(),
            name: src.name.clone(),
            target: target.map(|i| i.name.clone()).unwrap_or_default(),
            previous: target.map(|i| i.data.clone()),
            action: Action::Add,
            conflict: false,
            note,
        };
        let mut record = true;
        if let Some(i) = target {
            item.id = i.id.clone();
            if item == *i {
                row.action = Action::Skip;
                row.note = "内容相同";
            } else if let Some((_, _, a, b)) = prior {
                let changed = src.revision() != a;
                let changed_there = i.revision() != b;
                // An explicitly copied or newly included dependency now has
                // a different destination ID, even if the source is unchanged.
                let rebound = match (&item.data, &i.data) {
                    (
                        Data::Profile {
                            group,
                            credential,
                            jumps,
                            ..
                        },
                        Data::Profile {
                            group: g,
                            credential: c,
                            jumps: j,
                            ..
                        },
                    ) => group != g || jumps != j || (credential.is_some() && credential != c),
                    (
                        Data::Network { profile, .. },
                        Data::Network {
                            profile: target, ..
                        },
                    ) => profile != target,
                    _ => false,
                };
                if !changed && (!rebound || changed_there) {
                    row.action = Action::Skip;
                    record = false;
                    row.note = if changed_there {
                        "保留目标端更改"
                    } else {
                        "未变化"
                    };
                } else if changed_there {
                    row.conflict = true;
                    row.note = "两端均有修改";
                } else {
                    row.action = Action::Update;
                }
            } else {
                row.conflict = true;
                row.note = "同名或同 ID，内容不同";
            }
        } else if prior.is_some() {
            row.conflict = true;
            row.note = "目标已删除，是否恢复？";
        }
        let mut copy = false;
        if row.conflict {
            match self
                .selection
                .choices
                .get(&key)
                .copied()
                .unwrap_or_default()
            {
                Choice::Keep => {
                    row.action = Action::Conflict;
                    record = false;
                }
                Choice::Replace => {
                    row.action = if target.is_some() {
                        Action::Update
                    } else {
                        Action::Add
                    }
                }
                Choice::Copy => {
                    copy = true;
                    row.action = Action::Add;
                }
            }
        }
        if row.action == Action::Add {
            item.id = uuid::Uuid::new_v4().to_string();
            item.name = unique_name(
                &item.name,
                self.targets
                    .values()
                    .filter(|i| i.kind() == kind)
                    .map(|i| i.name.clone()),
            );
        }
        if matches!(row.action, Action::Add | Action::Update) {
            if copy
                && let Data::Profile { credential, .. } = &mut item.data
                && !self.options.credentials
            {
                *credential = None;
            }
            if kind == Kind::Group
                && self.targets.values().any(|t| {
                    t.kind() == kind && t.id != item.id && t.name.eq_ignore_ascii_case(&item.name)
                })
            {
                row.action = Action::Blocked;
                row.note = "分组名称已占用，请另存或重命名";
                row.conflict = true;
                record = false;
            } else if row.action == Action::Update
                && let Some(old) = target
                && matches!((&old.data,&item.data),(Data::Credential{private:a,..},Data::Credential{private:b,..}) if a!=b)
            {
                row.action = Action::Blocked;
                row.note = "凭证类型不同，请选择保留两份";
                record = false;
            } else {
                self.result.changes.push(Change {
                    from: src.id.clone(),
                    item: item.clone(),
                });
                row.target = item.name.clone();
                self.targets.insert(item.key(), item.clone());
            }
        }
        if record {
            let (local, remote) = match self.direction {
                Direction::Upload => (src, &item),
                Direction::Download => (&item, src),
            };
            self.result
                .links
                .retain(|l| l.kind != kind || (l.local != local.id && l.remote != remote.id));
            self.result.links.push(Link {
                kind,
                local: local.id.clone(),
                remote: remote.id.clone(),
                local_rev: local.revision(),
                remote_rev: remote.revision(),
            });
            self.mapped.insert(key, item.id.clone());
            self.owned.insert(item.key());
        }
        self.result.rows.push(row);
    }
}
