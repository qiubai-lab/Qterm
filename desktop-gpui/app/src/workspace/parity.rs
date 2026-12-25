//! Replay the steps also consumed by src/workspace/nativeParity.test.ts.
use super::{drag::Zone, model::*};
use qterm_core::domain::workspace::{LayoutNode as Node, SplitDirection, WorkspaceDocument};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Operation {
    Split(String, String),
    Resize(f64),
    Move(String, String, Zone),
    Close(String),
    Connect(String),
    Reorder(usize, usize),
    Add(bool),
    Select(usize),
    Batch(usize, CloseSide),
}

#[derive(Deserialize)]
struct Step {
    action: Operation,
    layout: Option<Value>,
    focus: Option<String>,
    recent: Option<Vec<String>>,
    tabs: Option<Vec<usize>>,
    active: Option<usize>,
    #[serde(default)]
    unchanged: bool,
}

fn shape(node: &Node) -> Value {
    if let Node::Split {
        direction,
        ratio,
        first,
        second,
        ..
    } = node
    {
        let axis = match direction {
            SplitDirection::Horizontal => "horizontal",
            SplitDirection::Vertical => "vertical",
        };
        json!([axis, ratio, shape(first), shape(second)])
    } else {
        json!(key(node))
    }
}

fn leaf(block_id: String, profile_id: Option<String>) -> Node {
    Node::Terminal {
        block_id,
        profile_id,
        restore_directory: None,
    }
}

fn action(doc: &WorkspaceDocument, op: Operation) -> Action {
    let tab = |n: usize| {
        doc.workspaces
            .iter()
            .find(|w| w.name == format!("工作区-{n}"))
            .unwrap()
            .id
            .clone()
    };
    match op {
        Operation::Split(id, axis) => Action::Split(
            leaf(id, None),
            match axis.as_str() {
                "horizontal" => SplitDirection::Horizontal,
                "vertical" => SplitDirection::Vertical,
                _ => panic!("unexpected axis"),
            },
        ),
        Operation::Resize(ratio) => Action::Resize(key(&current(doc).layout).to_owned(), ratio),
        Operation::Move(id, onto, zone) => zone.action(id, onto),
        Operation::Close(id) => Action::Close(id),
        Operation::Connect(profile) => {
            Action::Replace(leaf(current(doc).active_block_id.clone(), Some(profile)))
        }
        Operation::Reorder(from, to) => Action::Reorder(tab(from), tab(to)),
        Operation::Add(create) => {
            assert!(create);
            Action::Add
        }
        Operation::Select(n) => Action::Switch(tab(n)),
        Operation::Batch(n, side) => {
            let anchor = tab(n);
            let tabs = close_targets(doc, &anchor, side);
            Action::CloseTabs { anchor, tabs }
        }
    }
}

#[test]
fn native_reducer_matches_the_shared_workspace_contract_after_every_step() {
    let steps: Vec<Step> = serde_json::from_str(include_str!(
        "../../../../scripts/fixtures/workspace-actions.json"
    ))
    .unwrap();
    let mut doc = initial();
    doc.workspaces[0].layout = leaf("a".into(), None);
    doc.workspaces[0].active_block_id = "a".into();
    for (i, step) in steps.into_iter().enumerate() {
        let before = doc.clone();
        let change = action(&doc, step.action);
        let result = apply(&mut doc, change);
        if step.unchanged {
            assert_ne!(result, Ok(true), "step {i}");
            assert_eq!(doc, before, "step {i}");
        } else {
            assert_eq!(result, Ok(true), "step {i}");
        }
        doc.validate().unwrap();
        let active = current(&doc);
        if let Some(layout) = step.layout {
            assert_eq!(shape(&active.layout), layout, "step {i}");
        }
        if let Some(id) = step.focus {
            assert_eq!(active.active_block_id, id, "step {i}");
        }
        if let Some(recent) = step.recent {
            assert_eq!(doc.recent_profile_ids, recent, "step {i}");
        }
        if let Some(n) = step.active {
            assert_eq!(active.name, format!("工作区-{n}"), "step {i}");
        }
        if let Some(tabs) = step.tabs {
            let expected: Vec<_> = tabs.iter().map(|n| format!("工作区-{n}")).collect();
            let names: Vec<_> = doc.workspaces.iter().map(|w| w.name.as_str()).collect();
            assert_eq!(names, expected, "step {i}");
        }
    }
}
