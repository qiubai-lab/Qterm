//! Six-lane Git commit graph layout matching src/git/gitGraph.ts.
use qterm_protocol::git::GitCommitDto;
use std::collections::{HashMap, HashSet};

const PALETTE_SIZE: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentKind {
    Through,
    Parent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub from: usize,
    pub to: usize,
    pub kind: SegmentKind,
    pub color: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphRow {
    pub current_lane: usize,
    pub current_color: usize,
    pub lane_count: usize,
    pub incoming: bool,
    pub segments: Vec<Segment>,
    pub continuing_lanes: Vec<(usize, usize)>,
}

#[derive(Clone)]
struct ActiveLane {
    oid: String,
    color: usize,
}

fn allocate_color(active: &[ActiveLane], insert_at: usize, next_color: &mut usize) -> usize {
    let used: HashSet<usize> = active.iter().map(|lane| lane.color).collect();
    for offset in 0..PALETTE_SIZE {
        let color = (*next_color + offset) % PALETTE_SIZE;
        if !used.contains(&color) {
            *next_color = (color + 1) % PALETTE_SIZE;
            return color;
        }
    }
    let mut adjacent = HashSet::new();
    if insert_at > 0
        && let Some(prev) = active.get(insert_at - 1)
    {
        adjacent.insert(prev.color);
    }
    if let Some(curr) = active.get(insert_at) {
        adjacent.insert(curr.color);
    }
    for offset in 0..PALETTE_SIZE {
        let color = (*next_color + offset) % PALETTE_SIZE;
        if !adjacent.contains(&color) {
            *next_color = (color + 1) % PALETTE_SIZE;
            return color;
        }
    }
    let color = *next_color;
    *next_color = (color + 1) % PALETTE_SIZE;
    color
}

pub fn build_graph_rows(commits: &[GitCommitDto]) -> Vec<GraphRow> {
    let mut lanes: Vec<ActiveLane> = Vec::new();
    let mut next_color: usize = 0;

    commits
        .iter()
        .map(|commit| {
            let incoming = lanes.iter().any(|l| l.oid == commit.oid);
            let mut before = lanes.clone();
            if !incoming {
                let color = allocate_color(&lanes, lanes.len(), &mut next_color);
                before.push(ActiveLane {
                    oid: commit.oid.clone(),
                    color,
                });
            }
            let current_lane = before.iter().position(|l| l.oid == commit.oid).unwrap_or(0);
            let current_color = before[current_lane].color;

            let mut after: Vec<ActiveLane> = before
                .iter()
                .filter(|l| l.oid != commit.oid)
                .cloned()
                .collect();
            let mut parent_colors: HashMap<&str, usize> = HashMap::new();

            for (parent_index, parent) in commit.parents.iter().enumerate() {
                if after.iter().any(|l| l.oid == *parent) {
                    parent_colors.insert(parent.as_str(), current_color);
                    continue;
                }
                let insertion = (current_lane + parent_index).min(after.len());
                let color = if parent_index == 0 {
                    current_color
                } else {
                    allocate_color(&after, insertion, &mut next_color)
                };
                after.insert(
                    insertion,
                    ActiveLane {
                        oid: parent.clone(),
                        color,
                    },
                );
                parent_colors.insert(parent.as_str(), color);
            }

            let mut segments = Vec::new();
            for (from, lane) in before.iter().enumerate() {
                if lane.oid == commit.oid {
                    continue;
                }
                if let Some(to) = after.iter().position(|next| next.oid == lane.oid) {
                    segments.push(Segment {
                        from,
                        to,
                        kind: SegmentKind::Through,
                        color: lane.color,
                    });
                }
            }
            for parent in &commit.parents {
                if let Some(to) = after.iter().position(|next| next.oid == *parent) {
                    let color = parent_colors
                        .get(parent.as_str())
                        .copied()
                        .unwrap_or(current_color);
                    segments.push(Segment {
                        from: current_lane,
                        to,
                        kind: SegmentKind::Parent,
                        color,
                    });
                }
            }

            let lane_count = before.len().max(after.len()).max(1);
            let continuing_lanes = after
                .iter()
                .enumerate()
                .map(|(lane, active)| (lane, active.color))
                .collect();
            lanes = after;
            GraphRow {
                current_lane,
                current_color,
                lane_count,
                incoming,
                segments,
                continuing_lanes,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(oid: &str, parents: &[&str]) -> GitCommitDto {
        GitCommitDto {
            oid: oid.into(),
            parents: parents.iter().map(|s| (*s).to_owned()).collect(),
            decorations: Vec::new(),
            subject: oid.into(),
            body: String::new(),
            author: "dev".into(),
            timestamp: 0,
        }
    }

    #[test]
    fn builds_linear_and_merge_commit_lanes() {
        let commits = vec![
            commit("c4", &["c3", "b1"]),
            commit("b1", &["c2"]),
            commit("c3", &["c2"]),
            commit("c2", &["c1"]),
            commit("c1", &[]),
        ];
        let rows = build_graph_rows(&commits);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].current_lane, 0);
        assert_eq!(rows[0].lane_count, 2);
        assert_eq!(rows[0].segments.len(), 2);
        assert_eq!(rows[1].current_lane, 1);
        assert!(rows[1].incoming);
        assert_eq!(rows[2].current_lane, 0);
        assert_eq!(rows[3].current_lane, 0);
        assert_eq!(rows[4].segments.len(), 0);
    }
}
