//! The only persistent state is qterm-core's v10 document. Session handles,
//! drag state, timers and authentication never enter the layout tree.
use qterm_core::domain::workspace::{
    LayoutNode as Node, SplitDirection, Workspace, WorkspaceDocument as Doc,
};
use uuid::Uuid;

pub(crate) const MAX_WORKSPACES: usize = 20;

pub fn id(kind: &str) -> String {
    format!("{kind}-{}", Uuid::new_v4())
}

pub fn terminal(profile_id: Option<String>, restore_directory: Option<String>) -> Node {
    Node::Terminal {
        block_id: id("block"),
        profile_id,
        restore_directory,
    }
}

fn workspace(index: usize) -> Workspace {
    let layout = terminal(None, None);
    Workspace {
        id: id("workspace"),
        name: format!("工作区-{index}"),
        active_block_id: key(&layout).to_owned(),
        layout,
    }
}

pub fn initial() -> Doc {
    let first = workspace(1);
    Doc {
        active_workspace_id: first.id.clone(),
        recent_profile_ids: Vec::new(),
        recent_git_repositories: Vec::new(),
        workspaces: vec![first],
    }
}

pub fn key(node: &Node) -> &str {
    match node {
        Node::Terminal { block_id, .. }
        | Node::Files { block_id, .. }
        | Node::Network { block_id, .. }
        | Node::Git { block_id, .. }
        | Node::Web { block_id, .. } => block_id,
        Node::Split { id, .. } => id,
    }
}

pub fn leaves<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    if let Node::Split { first, second, .. } = node {
        leaves(first, out);
        leaves(second, out);
    } else {
        out.push(node);
    }
}

pub fn all(node: &Node) -> Vec<&Node> {
    let mut list = Vec::new();
    leaves(node, &mut list);
    list
}

pub fn find_mut<'a>(node: &'a mut Node, id: &str) -> Option<&'a mut Node> {
    if key(node) == id {
        return Some(node);
    }
    if let Node::Split { first, second, .. } = node {
        find_mut(first, id).or_else(|| find_mut(second, id))
    } else {
        None
    }
}

fn split(node: &mut Node, add: Node, direction: SplitDirection, before: bool) {
    let (first, second) = if before {
        (add, node.clone())
    } else {
        (node.clone(), add)
    };
    *node = Node::Split {
        id: id("split"),
        direction,
        ratio: 0.5,
        first: Box::new(first),
        second: Box::new(second),
    };
}

fn swap_leaves(node: &mut Node, a: &Node, b: &Node) {
    if let Node::Split { first, second, .. } = node {
        swap_leaves(first, a, b);
        swap_leaves(second, a, b);
    } else if key(node) == key(a) {
        *node = b.clone();
    } else if key(node) == key(b) {
        *node = a.clone();
    }
}

fn remove(node: &mut Node, block: &str) -> Option<Node> {
    let Node::Split { first, second, .. } = node else {
        return None;
    };
    if key(first) == block {
        let out = first.as_ref().clone();
        *node = second.as_ref().clone();
        return Some(out);
    }
    if key(second) == block {
        let out = second.as_ref().clone();
        *node = first.as_ref().clone();
        return Some(out);
    }
    remove(first, block).or_else(|| remove(second, block))
}

pub fn lookup<'a>(doc: &'a Doc, id: &str) -> Option<&'a Node> {
    doc.workspaces
        .iter()
        .flat_map(|w| all(&w.layout))
        .find(|n| key(n) == id)
}

pub fn current(doc: &Doc) -> &Workspace {
    doc.workspaces
        .iter()
        .find(|w| w.id == doc.active_workspace_id)
        .expect("validated active workspace")
}

pub fn current_mut(doc: &mut Doc) -> &mut Workspace {
    doc.workspaces
        .iter_mut()
        .find(|w| w.id == doc.active_workspace_id)
        .expect("validated active workspace")
}

pub fn block(doc: &Doc) -> &Node {
    let w = current(doc);
    all(&w.layout)
        .into_iter()
        .find(|b| key(b) == w.active_block_id)
        .expect("validated active block")
}

#[derive(Clone, Copy)]
#[cfg_attr(test, derive(serde::Deserialize), serde(rename_all = "lowercase"))]
pub enum CloseSide {
    Others,
    Left,
    Right,
}

pub fn close_targets(doc: &Doc, anchor: &str, side: CloseSide) -> Vec<String> {
    let Some(at) = doc.workspaces.iter().position(|w| w.id == anchor) else {
        return Vec::new();
    };
    doc.workspaces
        .iter()
        .enumerate()
        .filter(|(index, _)| match side {
            CloseSide::Others => *index != at,
            CloseSide::Left => *index < at,
            CloseSide::Right => *index > at,
        })
        .map(|(_, w)| w.id.clone())
        .collect()
}

#[derive(Clone)]
pub enum Action {
    Add,
    Switch(String),
    Rename(String, String),
    Reorder(String, String),
    CloseTab(String),
    CloseTabs {
        anchor: String,
        tabs: Vec<String>,
    },
    Focus(String),
    Cycle(isize),
    Split(Node, SplitDirection),
    Move {
        block: String,
        onto: String,
        direction: SplitDirection,
        before: bool,
    },
    Swap(String, String),
    MoveToTab {
        block: String,
        tab: String,
    },
    Resize(String, f64),
    Close(String),
    Replace(Node),
    /// Change one terminal without selecting its tab or moving focus.
    SetTerminalProfile(String, Option<String>),
    Directory(String, Option<String>),
}

pub fn apply(doc: &mut Doc, action: Action) -> Result<bool, &'static str> {
    let mut next = doc.clone();
    update(&mut next, action)?;
    if next == *doc {
        return Ok(false);
    }
    next.validate()
        .map_err(|_| "布局无效。每个工作区至少保留一个终端，名称最多 80 个字符")?;
    *doc = next;
    Ok(true)
}

fn update(doc: &mut Doc, action: Action) -> Result<(), &'static str> {
    let missing = "面板或工作区已关闭";
    match action {
        Action::Add => {
            if doc.workspaces.len() >= MAX_WORKSPACES {
                return Err("每个环境最多打开 20 个工作区");
            }
            let mut w = workspace(doc.workspaces.len() + 1);
            for n in 1..=MAX_WORKSPACES {
                let name = format!("工作区-{n}");
                if doc.workspaces.iter().all(|w| w.name != name) {
                    w.name = name;
                    break;
                }
            }
            doc.active_workspace_id = w.id.clone();
            doc.workspaces.push(w);
        }
        Action::Switch(id) => doc.active_workspace_id = id,
        Action::Rename(id, name) => {
            doc.workspaces
                .iter_mut()
                .find(|w| w.id == id)
                .ok_or(missing)?
                .name = name.trim().to_owned()
        }
        Action::Reorder(from, onto) => {
            let a = doc
                .workspaces
                .iter()
                .position(|w| w.id == from)
                .ok_or(missing)?;
            let b = doc
                .workspaces
                .iter()
                .position(|w| w.id == onto)
                .ok_or(missing)?;
            let item = doc.workspaces.remove(a);
            doc.workspaces.insert(b, item);
        }
        Action::CloseTab(tab) => {
            if doc.workspaces.len() == 1 {
                return Err("需要保留一个工作区");
            }
            let i = doc
                .workspaces
                .iter()
                .position(|w| w.id == tab)
                .ok_or(missing)?;
            doc.workspaces.remove(i);
            if doc.active_workspace_id == tab {
                doc.active_workspace_id =
                    doc.workspaces[i.min(doc.workspaces.len() - 1)].id.clone();
            }
        }
        Action::CloseTabs { anchor, tabs } => {
            if !doc.workspaces.iter().any(|w| w.id == anchor) {
                return Err(missing);
            }
            doc.workspaces
                .retain(|w| w.id == anchor || !tabs.contains(&w.id));
            if !doc
                .workspaces
                .iter()
                .any(|w| w.id == doc.active_workspace_id)
            {
                doc.active_workspace_id = anchor;
            }
        }
        Action::Focus(id) => current_mut(doc).active_block_id = id,
        Action::Cycle(n) => {
            let w = current_mut(doc);
            let nodes = all(&w.layout);
            let index = nodes
                .iter()
                .position(|b| key(b) == w.active_block_id)
                .ok_or(missing)?;
            w.active_block_id =
                key(nodes[(index as isize + n).rem_euclid(nodes.len() as isize) as usize])
                    .to_owned();
        }
        Action::Split(add, direction) => {
            let w = current_mut(doc);
            let node = find_mut(&mut w.layout, &w.active_block_id).ok_or(missing)?;
            w.active_block_id = key(&add).to_owned();
            split(node, add, direction, false);
        }
        Action::Move {
            block,
            onto,
            direction,
            before,
        } => {
            if block == onto {
                return Ok(());
            }
            let w = current_mut(doc);
            let moved = remove(&mut w.layout, &block).ok_or(missing)?;
            split(
                find_mut(&mut w.layout, &onto).ok_or(missing)?,
                moved,
                direction,
                before,
            );
            w.active_block_id = block;
        }
        Action::Swap(source, target) => {
            if source == target {
                return Ok(());
            }
            let w = current_mut(doc);
            let nodes = all(&w.layout);
            let get = |id: &str| {
                nodes
                    .iter()
                    .copied()
                    .find(|node| key(node) == id)
                    .cloned()
                    .ok_or(missing)
            };
            let (a, b) = (get(&source)?, get(&target)?);
            swap_leaves(&mut w.layout, &a, &b);
            w.active_block_id = source;
        }
        Action::MoveToTab { block, tab } => {
            if doc.active_workspace_id == tab {
                return Ok(());
            }
            let src = current_mut(doc);
            let moved = remove(&mut src.layout, &block).ok_or("不能移走唯一的面板")?;
            if src.active_block_id == block {
                src.active_block_id = key(all(&src.layout)[0]).to_owned()
            }
            let dest = doc
                .workspaces
                .iter_mut()
                .find(|w| w.id == tab)
                .ok_or(missing)?;
            split(
                find_mut(&mut dest.layout, &dest.active_block_id).ok_or(missing)?,
                moved,
                SplitDirection::Horizontal,
                false,
            );
            dest.active_block_id = block;
            doc.active_workspace_id = tab;
        }
        Action::Resize(id, new_ratio) => {
            if let Some(Node::Split { ratio, .. }) = find_mut(&mut current_mut(doc).layout, &id) {
                *ratio = new_ratio.clamp(0.15, 0.85)
            }
        }
        Action::Close(block) => {
            let w = current_mut(doc);
            let list = all(&w.layout);
            if list.len() == 1 {
                return Err("需要保留一个终端");
            }
            remove(&mut w.layout, &block).ok_or(missing)?;
            if w.active_block_id == block {
                w.active_block_id = key(all(&w.layout)[0]).to_owned();
            }
        }
        Action::Replace(node) => {
            let w = current_mut(doc);
            if key(&node) != w.active_block_id {
                return Err(missing);
            }
            let recent = if let Node::Terminal {
                profile_id: Some(p),
                ..
            } = &node
            {
                Some(p.clone())
            } else {
                None
            };
            *find_mut(&mut w.layout, &w.active_block_id).ok_or(missing)? = node;
            remember_profile(doc, recent);
        }
        Action::SetTerminalProfile(id, next) => {
            let Some(Node::Terminal {
                profile_id,
                restore_directory,
                ..
            }) = doc
                .workspaces
                .iter_mut()
                .find_map(|w| find_mut(&mut w.layout, &id))
            else {
                return Err(missing);
            };
            *profile_id = next.clone();
            *restore_directory = None;
            remember_profile(doc, next);
        }
        Action::Directory(id, path) => {
            for w in &mut doc.workspaces {
                if let Some(Node::Terminal {
                    restore_directory, ..
                }) = find_mut(&mut w.layout, &id)
                {
                    *restore_directory = path;
                    return Ok(());
                }
            }
            return Err(missing);
        }
    }
    Ok(())
}

fn remember_profile(doc: &mut Doc, profile: Option<String>) {
    if let Some(id) = profile {
        doc.recent_profile_ids.retain(|previous| *previous != id);
        doc.recent_profile_ids.insert(0, id);
        doc.recent_profile_ids.truncate(6);
    }
}
