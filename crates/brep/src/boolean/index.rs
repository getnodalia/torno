// SPDX-License-Identifier: MIT OR Apache-2.0
//! A tree of boxes, so that a question about one place does not go through a whole part.
//!
//! The boxes are split at the middle one along their longest spread until at most [`LEAF`] are left together, which makes
//! a tree of logarithmic depth whatever the boxes are. A question goes down only into nodes whose box it
//! meets. The answers come in the order the boxes were given in, so that nothing depends on the shape of the tree.

use super::scene::Bounds;
use crate::math::{Point3, Vec3};

/// Boxes that are kept together.
const LEAF: usize = 4;

#[derive(Debug)]
struct Node {
    bounds: Bounds,
    /// The items below, as a range of [`Tree::order`].
    first: usize,
    last: usize,
    /// The second child; the first is the next node. None for a leaf.
    second: Option<usize>,
}

/// An index of boxes, which are known by their numbers.
#[derive(Debug, Default)]
pub(super) struct Tree {
    nodes: Vec<Node>,
    order: Vec<usize>,
    boxes: Vec<Bounds>,
}

impl Tree {
    pub fn new(boxes: Vec<Bounds>) -> Tree {
        let mut tree = Tree { nodes: Vec::new(), order: (0..boxes.len()).collect(), boxes };
        // Ranges still to be made into nodes, with the parent that waits for its second child.
        let mut open = vec![(0, tree.order.len(), None)];
        while let Some((first, last, parent)) = open.pop() {
            let number = tree.nodes.len();
            if let Some(parent) = parent.and_then(|p: usize| tree.nodes.get_mut(p)) {
                parent.second = Some(number);
            }
            let boxes = &tree.boxes;
            let Some(items) = tree.order.get_mut(first..last).filter(|items| !items.is_empty()) else { continue };
            let bounds = items.iter().fold(Bounds::of(std::iter::empty()), |all, &i| all.join(&boxes[i]));
            tree.nodes.push(Node { bounds, first, last, second: None });
            if items.len() <= LEAF {
                continue;
            }
            let spread = Bounds::of(items.iter().map(|&i| boxes[i].middle())).sides();
            let along = |v: Vec3| {
                if spread.x >= spread.y.max(spread.z) {
                    v.x
                } else if spread.y >= spread.z {
                    v.y
                } else {
                    v.z
                }
            };
            let half = items.len() / 2;
            items.select_nth_unstable_by(half, |&a, &b| along(boxes[a].middle()).total_cmp(&along(boxes[b].middle())).then(a.cmp(&b)));
            open.push((first + half, last, Some(number)));
            open.push((first, first + half, None));
        }
        tree
    }

    /// The boxes that `meets` says yes to, provided that it says yes to every box around one of those.
    fn find(&self, meets: impl Fn(&Bounds) -> bool) -> Vec<usize> {
        let mut out = Vec::new();
        let mut open = if self.nodes.is_empty() { Vec::new() } else { vec![0] };
        while let Some(n) = open.pop() {
            let node = &self.nodes[n];
            if !meets(&node.bounds) {
                continue;
            }
            match node.second {
                Some(second) => open.extend([second, n + 1]),
                None => out.extend(self.order[node.first..node.last].iter().filter(|&&i| meets(&self.boxes[i]))),
            }
        }
        out.sort_unstable();
        out
    }

    /// The boxes within `gap` of `b`.
    pub fn near(&self, b: &Bounds, gap: f64) -> Vec<usize> {
        self.find(|x| x.near(b, gap))
    }

    /// The boxes within `gap` of the plane through `o` with the unit normal `m`.
    pub fn across(&self, o: Point3, m: Vec3, gap: f64) -> Vec<usize> {
        self.find(|x| {
            let half = x.sides() * 0.5;
            (x.middle() - o).dot(m).abs() <= half.x * m.x.abs() + half.y * m.y.abs() + half.z * m.z.abs() + gap
        })
    }

    /// The boxes that the ray from `p` in the direction `d` comes within `gap` of.
    pub fn ahead(&self, p: Point3, d: Vec3, gap: f64) -> Vec<usize> {
        self.find(|x| x.is_met(p, d, gap))
    }

    /// The least of `reach` and of what `distance` says of the items, which must be no nearer to `p` than their
    /// boxes are, but for `slack`.
    pub fn nearest(&self, p: Point3, reach: f64, slack: f64, mut distance: impl FnMut(usize) -> f64) -> f64 {
        let mut best = reach;
        let mut open = Vec::new();
        if let Some(root) = self.nodes.first() {
            open.push((root.bounds.distance(p), 0));
        }
        while let Some((d, n)) = open.pop() {
            if d > best + slack {
                continue;
            }
            let node = &self.nodes[n];
            match node.second {
                Some(second) => {
                    let mut both = [n + 1, second].map(|k| (self.nodes[k].bounds.distance(p), k));
                    if both[0].0 < both[1].0 {
                        both.swap(0, 1);
                    }
                    open.extend(both); // the nearer one is looked at first
                }
                None => {
                    for &i in &self.order[node.first..node.last] {
                        if self.boxes[i].distance(p) <= best + slack {
                            best = best.min(distance(i));
                        }
                    }
                }
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers spread over `0..1`, the same on every run.
    fn numbers(seed: u64) -> impl FnMut() -> f64 {
        let mut state = seed;
        move || {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (state >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    fn boxes(n: usize, next: &mut impl FnMut() -> f64) -> Vec<Bounds> {
        let mut point = |size: f64| Vec3::new(next() - 0.5, next() - 0.5, next() - 0.5) * size;
        (0..n)
            .map(|i| {
                // Some are points, some are all in one place.
                let p = if i % 7 == 3 { Vec3::ZERO } else { point(100.0) };
                let q = if i % 5 == 0 { p } else { p + point(12.0) };
                Bounds::of([p, q].into_iter())
            })
            .collect()
    }

    #[test]
    fn answers_are_those_of_a_search_through_everything() {
        for n in [0, 1, 4, 5, 9, 200] {
            let mut next = numbers(17 + n as u64);
            let list = boxes(n, &mut next);
            let tree = Tree::new(list.clone());
            let all = |meets: &dyn Fn(&Bounds) -> bool| (0..n).filter(|&i| meets(&list[i])).collect::<Vec<_>>();
            for _ in 0..60 {
                let p = Vec3::new(next() - 0.5, next() - 0.5, next() - 0.5) * 120.0;
                let d = Vec3::new(next() - 0.5, next() - 0.5, next() - 0.5).normalized().unwrap();
                let gap = 3.0 * next();
                let b = Bounds::of([p, p + d * 9.0].into_iter());
                assert_eq!(tree.near(&b, gap), all(&|x| x.near(&b, gap)));
                assert_eq!(tree.ahead(p, d, gap), all(&|x| x.is_met(p, d, gap)));
                // A box is met by a plane when it has corners on both sides or one near it.
                let met = all(&|x| {
                    let (m, h) = (x.middle(), x.sides() * 0.5);
                    let corner =
                        |k: u32| m + Vec3::new(h.x * f64::from(k & 1) * 2.0 - h.x, h.y * f64::from(k & 2) - h.y, h.z * f64::from(k & 4) * 0.5 - h.z);
                    let g: Vec<f64> = (0..8).map(|k| (corner(k) - p).dot(d)).collect();
                    g.iter().copied().fold(f64::MAX, f64::min) <= gap && g.iter().copied().fold(f64::MIN, f64::max) >= -gap
                });
                assert_eq!(tree.across(p, d, gap), met);
                let nearest = list.iter().map(|x| x.distance(p)).fold(40.0, f64::min);
                assert_eq!(tree.nearest(p, 40.0, 0.0, |i| list[i].distance(p)), nearest);
            }
        }
    }

    #[test]
    fn a_question_about_one_place_looks_at_few_boxes() {
        let list: Vec<Bounds> = (0..4096).map(|i| Bounds::of(std::iter::once(Vec3::new(f64::from(i % 64), f64::from(i / 64), 0.0)))).collect();
        let tree = Tree::new(list.clone());
        let mut asked = 0;
        let p = Vec3::new(20.3, 40.4, 0.0);
        let d = tree.nearest(p, f64::INFINITY, 0.0, |i| {
            asked += 1;
            list[i].distance(p)
        });
        assert!((d - 0.5).abs() < 1.0e-12, "{d}");
        assert!(asked <= 32, "{asked} of 4096");
    }

    #[test]
    fn a_ray_does_not_meet_what_is_behind_it() {
        let b = Bounds::of([Vec3::new(1.0, -1.0, -1.0), Vec3::new(2.0, 1.0, 1.0)].into_iter());
        assert!(b.is_met(Vec3::ZERO, Vec3::X, 0.0));
        assert!(!b.is_met(Vec3::ZERO, -Vec3::X, 0.0));
        assert!(b.is_met(Vec3::new(1.5, 0.0, 0.0), -Vec3::X, 0.0));
        assert!(!b.is_met(Vec3::new(0.0, 1.5, 0.0), Vec3::X, 0.4));
        assert!(b.is_met(Vec3::new(0.0, 1.5, 0.0), Vec3::X, 0.6));
    }
}
