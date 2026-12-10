use solidcore_record::Vec2;

use crate::tests::v;
use crate::*;

fn fails(sk: &Sketch) -> bool {
    let mut c = sk.clone();
    solve(&mut c).status == SolveStatus::Failed
}

/// The sketch without the constraints named.
fn without(sk: &Sketch, ids: &[&str]) -> Sketch {
    let mut c = sk.clone();
    c.constraints.retain(|k| !ids.contains(&k.id.as_str()));
    c
}

fn two_lengths_on_one_line() -> (Sketch, String, String) {
    let mut sk = Sketch::new();
    let l = sk.add_line(v(0.0, 0.0), v(10.0, 0.0), None, None, Some("l")).unwrap();
    let a = sk.add_constraint(ConstraintKind::Length { l, value: 10.0 }, None).unwrap();
    let b = sk.add_constraint(ConstraintKind::Length { l, value: 12.0 }, None).unwrap();
    (sk, a, b)
}

#[test]
fn a_sketch_that_solves_has_no_conflict() {
    let mut sk = Sketch::new();
    let l = sk.add_line(v(0.0, 0.0), v(10.0, 0.0), None, None, Some("l")).unwrap();
    sk.add_constraint(ConstraintKind::Length { l, value: 10.0 }, None).unwrap();
    assert_eq!(conflicting_set(&sk), None);
}

#[test]
fn two_lengths_on_one_line_are_the_conflict() {
    let (sk, a, b) = two_lengths_on_one_line();
    let c = conflicting_set(&sk).expect("the lengths disagree");
    assert_eq!(c.constraints, vec![a, b]);
    assert!(c.minimal);
}

#[test]
fn unrelated_constraints_are_left_out() {
    let (mut sk, a, b) = two_lengths_on_one_line();
    let m = sk.add_line(v(0.0, 20.0), v(8.0, 21.0), None, None, Some("m")).unwrap();
    sk.add_constraint(ConstraintKind::Horizontal { l: m }, None).unwrap();
    sk.add_constraint(ConstraintKind::Length { l: m, value: 8.0 }, None).unwrap();
    let c = conflicting_set(&sk).expect("the lengths disagree");
    assert_eq!(c.constraints, vec![a, b]);
}

/// Three lengths 3, 4 and 10 on a closed triangle (the lines share their end points): no
/// triangle has those sides, so all three lengths are in the set.
#[test]
fn a_triangle_that_cannot_close_names_its_three_sides() {
    let mut sk = Sketch::new();
    let p: Vec<usize> = [(0.0, 0.0), (4.0, 0.0), (1.0, 3.0)].iter().map(|&(x, y)| sk.add_point(Vec2::new(x, y), None).unwrap()).collect();
    let ls: Vec<usize> = (0..3).map(|i| sk.add_line_pts(p[i], p[(i + 1) % 3], None).unwrap()).collect();
    let mut ids = Vec::new();
    for (l, value) in ls.iter().zip([3.0, 4.0, 10.0]) {
        ids.push(sk.add_constraint(ConstraintKind::Length { l: *l, value }, None).unwrap());
    }
    let c = conflicting_set(&sk).expect("no such triangle");
    assert!(c.minimal);
    assert_eq!(c.constraints, ids);
}

#[test]
fn the_set_is_minimal_and_every_member_is_needed() {
    let (mut sk, _, _) = two_lengths_on_one_line();
    let l = 0;
    sk.add_constraint(ConstraintKind::Horizontal { l }, None).unwrap();
    let c = conflicting_set(&sk).expect("conflict");
    let ids: Vec<&str> = c.constraints.iter().map(String::as_str).collect();
    // The set fails by itself ...
    let only = {
        let mut s = sk.clone();
        s.constraints.retain(|k| ids.contains(&k.id.as_str()));
        s
    };
    assert!(fails(&only));
    // ... and loses the failure when any one member goes.
    for id in &ids {
        assert!(!fails(&without(&only, &[id])), "{id} is not needed");
    }
}

#[test]
fn the_sketch_itself_is_left_as_it_was() {
    let (sk, _, _) = two_lengths_on_one_line();
    let before = sk.clone();
    let _ = conflicting_set(&sk);
    assert_eq!(sk.points.len(), before.points.len());
    assert_eq!(sk.constraints.len(), before.constraints.len());
    for (a, b) in sk.points.iter().zip(&before.points) {
        assert_eq!((a.pos.x, a.pos.y), (b.pos.x, b.pos.y));
    }
}

#[test]
fn a_big_sketch_with_one_bad_pair_stays_cheap() {
    // Thirty independent segments, each horizontal with a length; one gets a second length.
    let mut sk = Sketch::new();
    let mut bad = (String::new(), String::new());
    for i in 0..30 {
        let y = i as f64 * 5.0;
        let l = sk.add_line(v(0.0, y), v(10.0, y), None, None, None).unwrap();
        sk.add_constraint(ConstraintKind::Horizontal { l }, None).unwrap();
        let a = sk.add_constraint(ConstraintKind::Length { l, value: 10.0 }, None).unwrap();
        if i == 17 {
            let b = sk.add_constraint(ConstraintKind::Length { l, value: 11.0 }, None).unwrap();
            bad = (a, b);
        }
    }
    let c = conflicting_set(&sk).expect("one line has two lengths");
    assert_eq!(c.constraints, vec![bad.0, bad.1]);
    assert!(c.minimal);
}

/// The diagnosis corpus: each case is a sketch with the ids of the constraints that must be the
/// conflict, in the order added. A constraint of another kind that holds beside it must not
/// appear.
#[test]
fn the_diagnosis_corpus() {
    type Case = (&'static str, fn() -> (Sketch, Vec<String>));
    let cases: [Case; 5] = [
        ("two radii on one circle", || {
            let mut sk = Sketch::new();
            let c = sk.add_circle(v(0.0, 0.0), 5.0, None, Some("c")).unwrap();
            let a = sk.add_constraint(ConstraintKind::Radius { c, value: 5.0 }, None).unwrap();
            let b = sk.add_constraint(ConstraintKind::Radius { c, value: 6.0 }, None).unwrap();
            (sk, vec![a, b])
        }),
        ("a radius against a diameter", || {
            let mut sk = Sketch::new();
            let c = sk.add_circle(v(0.0, 0.0), 5.0, None, Some("c")).unwrap();
            let a = sk.add_constraint(ConstraintKind::Radius { c, value: 5.0 }, None).unwrap();
            let b = sk.add_constraint(ConstraintKind::Diameter { c, value: 12.0 }, None).unwrap();
            (sk, vec![a, b])
        }),
        ("parallel and perpendicular on the same two lines", || {
            let mut sk = Sketch::new();
            let a = sk.add_line(v(0.0, 0.0), v(10.0, 0.0), None, None, Some("a")).unwrap();
            let b = sk.add_line(v(0.0, 5.0), v(10.0, 6.0), None, None, Some("b")).unwrap();
            let k1 = sk.add_constraint(ConstraintKind::Parallel { a, b }, None).unwrap();
            let k2 = sk.add_constraint(ConstraintKind::Perpendicular { a, b }, None).unwrap();
            (sk, vec![k1, k2])
        }),
        ("a distance between two fixed points that is not theirs", || {
            let mut sk = Sketch::new();
            let p = sk.add_point(v(0.0, 0.0), None).unwrap();
            let q = sk.add_point(v(10.0, 0.0), None).unwrap();
            let f1 = sk.add_constraint(ConstraintKind::Fix { p }, None).unwrap();
            let f2 = sk.add_constraint(ConstraintKind::Fix { p: q }, None).unwrap();
            let d = sk.add_constraint(ConstraintKind::Distance { p, q, value: 7.0 }, None).unwrap();
            (sk, vec![f1, f2, d])
        }),
        ("equal lines of unequal lengths", || {
            let mut sk = Sketch::new();
            let a = sk.add_line(v(0.0, 0.0), v(10.0, 0.0), None, None, Some("a")).unwrap();
            let b = sk.add_line(v(0.0, 5.0), v(9.0, 5.0), None, None, Some("b")).unwrap();
            let l1 = sk.add_constraint(ConstraintKind::Length { l: a, value: 10.0 }, None).unwrap();
            let l2 = sk.add_constraint(ConstraintKind::Length { l: b, value: 8.0 }, None).unwrap();
            let e = sk.add_constraint(ConstraintKind::Equal { a, b }, None).unwrap();
            // A bystander that holds.
            sk.add_constraint(ConstraintKind::Horizontal { l: a }, None).unwrap();
            (sk, vec![l1, l2, e])
        }),
    ];
    for (name, build) in cases {
        let (sk, expected) = build();
        let got = conflicting_set(&sk).unwrap_or_else(|| panic!("{name}: no conflict found"));
        assert_eq!(got.constraints, expected, "{name}");
        assert!(got.minimal, "{name}");
    }
}

/// An n×n grid (origin corner fixed, rows horizontal, columns vertical, every edge a distance of
/// 10) and, on the edge from point `at` to the next one in its row, a second distance of 11.
/// Returns the sketch and the id of that second distance.
fn grid_with_one_bad_edge(n: usize, at: (usize, usize)) -> (Sketch, String) {
    let mut sk = Sketch::new();
    let id: Vec<Vec<usize>> =
        (0..n).map(|r| (0..n).map(|c| sk.add_point(Vec2::new(c as f64 * 10.0, r as f64 * 10.0), None).unwrap()).collect()).collect();
    sk.add_constraint(ConstraintKind::Fix { p: id[0][0] }, None).unwrap();
    let mut bad = String::new();
    for r in 0..n {
        for c in 0..n {
            for (dr, dc, horizontal) in [(0, 1, true), (1, 0, false)] {
                let (Some(&p), Some(&q)) = (id.get(r).and_then(|x| x.get(c)), id.get(r + dr).and_then(|x| x.get(c + dc))) else { continue };
                let l = sk.add_line_pts(p, q, None).unwrap();
                sk.add_constraint(if horizontal { ConstraintKind::Horizontal { l } } else { ConstraintKind::Vertical { l } }, None).unwrap();
                sk.add_constraint(ConstraintKind::Distance { p, q, value: 10.0 }, None).unwrap();
                if (r, c) == at && horizontal {
                    bad = sk.add_constraint(ConstraintKind::Distance { p, q, value: 11.0 }, None).unwrap();
                }
            }
        }
    }
    (sk, bad)
}

/// The 11 disagrees with its own edge's 10 and, around a cell, with the opposite edge too, so the
/// sketch has several minimal conflicts; the one found must hold the bad dimension (everything
/// else is consistent), stay small, fail alone, and recover when any member goes.
#[test]
fn a_grid_with_one_edge_dimensioned_twice_gives_a_small_set_holding_it() {
    for (n, at) in [(4, (1, 2)), (8, (5, 3)), (12, (11, 10))] {
        let (sk, bad) = grid_with_one_bad_edge(n, at);
        let c = conflicting_set(&sk).unwrap_or_else(|| panic!("{n}×{n}: no conflict found"));
        assert!(c.minimal, "{n}×{n}");
        assert!(c.constraints.contains(&bad), "{n}×{n}: {:?}", c.constraints);
        assert!(c.constraints.len() <= 8, "{n}×{n}: {:?}", c.constraints);
        let ids: Vec<&str> = c.constraints.iter().map(String::as_str).collect();
        let mut only = sk.clone();
        only.constraints.retain(|k| ids.contains(&k.id.as_str()));
        assert!(fails(&only), "{n}×{n}");
        for id in &ids {
            assert!(!fails(&without(&only, &[id])), "{n}×{n}: {id} is not needed");
        }
    }
}
