//! Binary split-tree operations for one tab (M4).
//!
//! The tree is the single source of truth for pane placement (ARCHITECTURE D7); the UI
//! only renders it. Ratios are the share of the first child and stay in `[0.1, 0.9]`.

use crate::{LayoutNode, PaneId, SplitAxis};

/// Direction of a focus move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusDirection {
    Left,
    Right,
    Up,
    Down,
}

impl FocusDirection {
    fn axis(self) -> SplitAxis {
        match self {
            Self::Left | Self::Right => SplitAxis::Horizontal,
            Self::Up | Self::Down => SplitAxis::Vertical,
        }
    }

    fn forward(self) -> bool {
        matches!(self, Self::Right | Self::Down)
    }
}

/// Smallest and largest split ratio the UI may produce.
pub const MIN_RATIO: f32 = 0.1;
pub const MAX_RATIO: f32 = 0.9;

/// True when `id` is a leaf of `node`.
pub fn contains(node: &LayoutNode, id: PaneId) -> bool {
    match node {
        LayoutNode::Leaf(leaf) => *leaf == id,
        LayoutNode::Split { first, second, .. } => contains(first, id) || contains(second, id),
    }
}

/// First leaf in reading order.
pub fn first_leaf(node: &LayoutNode) -> Option<PaneId> {
    match node {
        LayoutNode::Leaf(id) => Some(*id),
        LayoutNode::Split { first, .. } => first_leaf(first),
    }
}

/// Last leaf in reading order.
pub fn last_leaf(node: &LayoutNode) -> Option<PaneId> {
    match node {
        LayoutNode::Leaf(id) => Some(*id),
        LayoutNode::Split { second, .. } => last_leaf(second),
    }
}

/// All leaves in reading order.
pub fn leaves(node: &LayoutNode) -> Vec<PaneId> {
    let mut out = Vec::new();
    collect_leaves(node, &mut out);
    out
}

fn collect_leaves(node: &LayoutNode, out: &mut Vec<PaneId>) {
    match node {
        LayoutNode::Leaf(id) => out.push(*id),
        LayoutNode::Split { first, second, .. } => {
            collect_leaves(first, out);
            collect_leaves(second, out);
        }
    }
}

/// Replace the leaf `target` with a split holding `target` and `new_pane`.
pub fn split_leaf(
    node: &mut LayoutNode,
    target: PaneId,
    new_pane: PaneId,
    axis: SplitAxis,
    ratio: f32,
) -> bool {
    match node {
        LayoutNode::Leaf(id) if *id == target => {
            let old = *id;
            *node = LayoutNode::Split {
                axis,
                ratio: ratio.clamp(MIN_RATIO, MAX_RATIO),
                first: Box::new(LayoutNode::Leaf(old)),
                second: Box::new(LayoutNode::Leaf(new_pane)),
            };
            true
        }
        LayoutNode::Leaf(_) => false,
        LayoutNode::Split { first, second, .. } => {
            split_leaf(first, target, new_pane, axis, ratio)
                || split_leaf(second, target, new_pane, axis, ratio)
        }
    }
}

/// Remove `target`, collapsing its parent split into the surviving sibling.
///
/// Returns the replacement node, or `None` when the tree becomes empty.
pub fn remove_leaf(node: LayoutNode, target: PaneId) -> Option<LayoutNode> {
    match node {
        LayoutNode::Leaf(id) if id == target => None,
        LayoutNode::Leaf(id) => Some(LayoutNode::Leaf(id)),
        LayoutNode::Split {
            axis,
            ratio,
            first,
            second,
        } => match (remove_leaf(*first, target), remove_leaf(*second, target)) {
            (Some(first), Some(second)) => Some(LayoutNode::Split {
                axis,
                ratio,
                first: Box::new(first),
                second: Box::new(second),
            }),
            (Some(survivor), None) | (None, Some(survivor)) => Some(survivor),
            (None, None) => None,
        },
    }
}

/// Adjust the deepest split on the path to `target` whose axis matches.
///
/// Returns false when no ancestor split uses `axis`.
pub fn adjust_ratio(node: &mut LayoutNode, target: PaneId, axis: SplitAxis, delta: f32) -> bool {
    match node {
        LayoutNode::Leaf(_) => false,
        LayoutNode::Split {
            axis: split_axis,
            ratio,
            first,
            second,
        } => {
            let on_path = contains(first, target) || contains(second, target);
            if !on_path {
                return false;
            }
            if *split_axis == axis {
                if adjust_ratio(first, target, axis, delta)
                    || adjust_ratio(second, target, axis, delta)
                {
                    return true;
                }
                *ratio = (*ratio + delta).clamp(MIN_RATIO, MAX_RATIO);
                return true;
            }
            adjust_ratio(first, target, axis, delta) || adjust_ratio(second, target, axis, delta)
        }
    }
}

/// Set the ratio of the split whose first child subtree starts with
/// `first_leaf` (the identity a divider drag carries). Clamped to
/// [MIN_RATIO, MAX_RATIO]. False when no split matches.
pub fn set_ratio(node: &mut LayoutNode, marker: PaneId, ratio: f32) -> bool {
    match node {
        LayoutNode::Leaf(_) => false,
        LayoutNode::Split {
            ratio: current,
            first,
            second,
            ..
        } => {
            if first_leaf(first) == Some(marker) {
                *current = ratio.clamp(MIN_RATIO, MAX_RATIO);
                true
            } else {
                set_ratio(first, marker, ratio) || set_ratio(second, marker, ratio)
            }
        }
    }
}

/// Nearest pane in `direction` from `target`, walking the split tree.
pub fn neighbor(node: &LayoutNode, target: PaneId, direction: FocusDirection) -> Option<PaneId> {
    match node {
        LayoutNode::Leaf(_) => None,
        LayoutNode::Split {
            axis,
            first,
            second,
            ..
        } => {
            let in_first = contains(first, target);
            let in_second = contains(second, target);
            if !in_first && !in_second {
                return None;
            }
            if in_first {
                if let Some(found) = neighbor(first, target, direction) {
                    return Some(found);
                }
                if *axis == direction.axis() && direction.forward() {
                    return first_leaf(second);
                }
            } else {
                if let Some(found) = neighbor(second, target, direction) {
                    return Some(found);
                }
                if *axis == direction.axis() && !direction.forward() {
                    return last_leaf(first);
                }
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(id: u64) -> LayoutNode {
        LayoutNode::Leaf(PaneId::new(id))
    }

    fn split(axis: SplitAxis, ratio: f32, first: LayoutNode, second: LayoutNode) -> LayoutNode {
        LayoutNode::Split {
            axis,
            ratio,
            first: Box::new(first),
            second: Box::new(second),
        }
    }

    #[test]
    fn split_replaces_leaf_and_keeps_order() {
        let mut tree = leaf(1);
        assert!(split_leaf(
            &mut tree,
            PaneId::new(1),
            PaneId::new(2),
            SplitAxis::Horizontal,
            0.5
        ));
        assert_eq!(leaves(&tree), vec![PaneId::new(1), PaneId::new(2)]);
        assert_eq!(first_leaf(&tree), Some(PaneId::new(1)));
        assert_eq!(last_leaf(&tree), Some(PaneId::new(2)));
    }

    #[test]
    fn remove_collapses_to_sibling() {
        let tree = split(SplitAxis::Horizontal, 0.5, leaf(1), leaf(2));
        let collapsed = remove_leaf(tree, PaneId::new(2)).unwrap();
        assert_eq!(collapsed, leaf(1));
        assert_eq!(remove_leaf(leaf(1), PaneId::new(1)), None);
    }

    #[test]
    fn ratio_is_clamped() {
        let mut tree = split(SplitAxis::Vertical, 0.5, leaf(1), leaf(2));
        assert!(adjust_ratio(
            &mut tree,
            PaneId::new(2),
            SplitAxis::Vertical,
            0.9
        ));
        match tree {
            LayoutNode::Split { ratio, .. } => assert!((ratio - MAX_RATIO).abs() < f32::EPSILON),
            _ => panic!("expected split"),
        }
    }

    #[test]
    fn neighbor_respects_axis() {
        let tree = split(SplitAxis::Horizontal, 0.5, leaf(1), leaf(2));
        assert_eq!(
            neighbor(&tree, PaneId::new(1), FocusDirection::Right),
            Some(PaneId::new(2))
        );
        assert_eq!(
            neighbor(&tree, PaneId::new(2), FocusDirection::Left),
            Some(PaneId::new(1))
        );
        assert_eq!(neighbor(&tree, PaneId::new(1), FocusDirection::Down), None);
    }
}
