//! A dimension drawn from its stored picture block (`*D`, as a file brings it)
//! keeps the block's lines, and those run to the arrow tips. Selected, a filled
//! arrowhead is see-through, so the line shows through it. The same rule as
//! the rebuilt geometry applies here: a line that ends at a filled arrowhead's
//! tip and runs back through its body stops at the arrow's base.

use crate::scene::model::wire_model::WireModel;
use glam::DVec3;

/// A filled arrowhead found in the block's fills: its tip and the middle of
/// its base, in world coordinates.
struct Arrow {
    tip: DVec3,
    base: DVec3,
}

fn join(high: [f32; 3], low: Option<[f32; 3]>) -> DVec3 {
    let low = low.unwrap_or([0.0; 3]);
    DVec3::new(
        high[0] as f64 + low[0] as f64,
        high[1] as f64 + low[1] as f64,
        high[2] as f64 + low[2] as f64,
    )
}

/// A slim triangle is an arrowhead: its tip is the corner opposite the
/// shortest side, which is clearly shorter than the other two.
fn arrow_of(corners: [DVec3; 3]) -> Option<Arrow> {
    let side = |i: usize| (corners[(i + 1) % 3] - corners[(i + 2) % 3]).length();
    let sides = [side(0), side(1), side(2)];
    let short = (0..3).min_by(|a, b| sides[*a].total_cmp(&sides[*b]))?;
    let others = [sides[(short + 1) % 3], sides[(short + 2) % 3]];
    if sides[short] <= 1e-12 || sides[short] > 0.75 * others[0].min(others[1]) {
        return None;
    }
    let tip = corners[short];
    let base = (corners[(short + 1) % 3] + corners[(short + 2) % 3]) * 0.5;
    ((base - tip).length() > 1e-12).then_some(Arrow { tip, base })
}

fn arrows(wires: &[WireModel]) -> Vec<Arrow> {
    let mut found = Vec::new();
    for wire in wires {
        let tris = &wire.fill_tris;
        let low = &wire.fill_tris_low;
        for (t, tri) in tris.chunks_exact(3).enumerate() {
            let corner = |k: usize| join(tri[k], low.get(t * 3 + k).copied());
            if let Some(arrow) = arrow_of([corner(0), corner(1), corner(2)]) {
                found.push(arrow);
            }
        }
    }
    found
}

/// The base to cut a run end `p` (next point `q`) at, if it starts at an
/// arrow's tip and runs back through the arrow's body past its base.
/// A run that leaves an arrow's tip along the arrow is cut where it crosses
/// the arrow's base: `order` walks the run from that end inward. A straight
/// line is cut at the base itself; an arc (a run of short chords, as an
/// angular dimension's block stores it) at the chord that crosses the base
/// line. Returns the points to move and where to.
fn cut_run(at: &dyn Fn(usize) -> DVec3, order: &[usize], arrows: &[Arrow]) -> Option<(Vec<usize>, DVec3)> {
    let p0 = at(*order.first()?);
    let p1 = at(*order.get(1)?);
    arrows.iter().find_map(|arrow| {
        let body = arrow.base - arrow.tip;
        let len = body.length();
        if (p0 - arrow.tip).length() > len * 1e-3 {
            return None;
        }
        let dir = body / len;
        let first = p1 - p0;
        let first_len = first.length();
        if first_len <= 1e-12 || first.dot(dir) < 0.95 * first_len {
            return None;
        }
        let mut before = (p0 - arrow.tip).dot(dir);
        for k in 1..order.len() {
            let q = at(order[k]);
            let along = (q - arrow.tip).dot(dir);
            if along < before - len * 1e-6 {
                // Turning back before the base: not a line under this arrow.
                return None;
            }
            if along >= len {
                if k == 1 && along <= len * (1.0 + 1e-9) {
                    // Ends at the base already: nothing to cut.
                    return None;
                }
                let prev = at(order[k - 1]);
                let t = ((len - before) / (along - before)).clamp(0.0, 1.0);
                let cut = if k == 1 { arrow.base } else { prev + (q - prev) * t };
                return Some((order[..k].to_vec(), cut));
            }
            before = along;
        }
        None
    })
}

pub fn trim_block_lines_at_arrow_bases(wires: &mut [WireModel]) {
    if crate::display::dim_geom::keeps_lines_to_tip() {
        return;
    }
    let arrows = arrows(wires);
    if arrows.is_empty() {
        return;
    }
    for wire in wires.iter_mut() {
        if wire.points.len() < 2 {
            continue;
        }
        let mut cuts: Vec<(usize, DVec3)> = Vec::new();
        {
            let points = &wire.points;
            let low = &wire.points_low;
            let at = |i: usize| join(points[i], low.get(i));
            let n = points.len();
            let mut i = 0;
            while i < n {
                if points[i][0].is_nan() {
                    i += 1;
                    continue;
                }
                let start = i;
                while i < n && !points[i][0].is_nan() {
                    i += 1;
                }
                let end = i - 1;
                if end > start {
                    let forward: Vec<usize> = (start..=end).collect();
                    let backward: Vec<usize> = (start..=end).rev().collect();
                    let head = cut_run(&at, &forward, &arrows);
                    let tail = cut_run(&at, &backward, &arrows);
                    let head_len = head.as_ref().map_or(0, |(moved, _)| moved.len());
                    let tail_len = tail.as_ref().map_or(0, |(moved, _)| moved.len());
                    // Both ends cut only while the cuts leave the run between them.
                    if head_len + tail_len < forward.len() {
                        for (moved, cut) in head.into_iter().chain(tail) {
                            cuts.extend(moved.into_iter().map(|index| (index, cut)));
                        }
                    }
                }
            }
        }
        if cuts.is_empty() {
            continue;
        }
        let geom = wire.geom_mut();
        let n = geom.points.len();
        let had_low = !geom.points_low.is_empty();
        for (index, base) in cuts {
            let (hx, lx) = WireModel::split_ds(base.x);
            let (hy, ly) = WireModel::split_ds(base.y);
            let (hz, lz) = WireModel::split_ds(base.z);
            geom.points[index] = [hx, hy, hz];
            if had_low || lx != 0.0 || ly != 0.0 || lz != 0.0 {
                let low = geom.points_low.dense_mut();
                if low.len() < n {
                    low.resize(n, [0.0; 3]);
                }
                low[index] = [lx, ly, lz];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use document::entities::{Dimension, DimensionLinear};
    use document::types::Vector3;
    use document::{Document, EntityType};
    use std::collections::HashSet;

    fn tessellate(document: &Document, handle: document::Handle) -> Vec<WireModel> {
        let entity = document.get_entity(handle).unwrap().clone();
        crate::scene::tessellate_entity(
            document,
            &HashSet::default(),
            None,
            [0.0, 0.0, 0.0, 1.0],
            1.0,
            None,
            &entity,
            None,
            None,
            None,
            None,
            &HashSet::default(),
        )
    }

    /// Every line point of the wires, as world segments.
    fn segments(wires: &[WireModel]) -> Vec<(DVec3, DVec3)> {
        let mut out = Vec::new();
        for wire in wires {
            for i in 1..wire.points.len() {
                if wire.points[i - 1][0].is_nan() || wire.points[i][0].is_nan() {
                    continue;
                }
                out.push((
                    join(wire.points[i - 1], wire.points_low.get(i - 1)),
                    join(wire.points[i], wire.points_low.get(i)),
                ));
            }
        }
        out
    }

    fn runs_inside(segment: (DVec3, DVec3), arrow: &Arrow) -> bool {
        let axis = arrow.base - arrow.tip;
        let len = axis.length();
        let dir = axis / len;
        [segment.0, segment.1].iter().any(|p| {
            let along = (*p - arrow.tip).dot(dir);
            let off = (*p - arrow.tip - dir * along).length();
            along < len * 0.99 && along > -len * 0.01 && off < len * 0.01
        }) && (segment.1 - segment.0).normalize().dot(dir).abs() > 0.999
    }

    fn check(origin: Vector3) {
        let mut document = Document::new();
        let p = |x: f64, y: f64| Vector3::new(origin.x + x, origin.y + y, 0.0);
        let mut dim = DimensionLinear::new(p(0.0, 0.0), p(100.0, 0.0));
        dim.definition_point = p(100.0, 20.0);
        dim.base.text_middle_point = p(50.0, 20.0);
        let handle = document
            .add_entity(EntityType::Dimension(Box::new(Dimension::Linear(dim))))
            .unwrap();
        // A stored picture block, as a file brings it: its lines run to the tips.
        crate::scene::explode::bake_dimension_blocks(&mut document);
        let block_name = match document.get_entity(handle) {
            Some(EntityType::Dimension(d)) => d.base().block_name.clone(),
            _ => panic!("dimension missing"),
        };
        assert!(document.block_records.get(&block_name).is_some(), "baked *D block");
        let wires = tessellate(&document, handle);
        let arrows = arrows(&wires);
        assert_eq!(arrows.len(), 2, "two filled arrowheads in the block");
        let lines = segments(&wires);
        assert!(!lines.is_empty(), "the block draws lines");
        for arrow in &arrows {
            for s in &lines {
                assert!(
                    !runs_inside(*s, arrow),
                    "line {s:?} runs under the arrow at {:?}",
                    arrow.tip
                );
            }
        }
        // The dimension line still reaches both arrow bases.
        for arrow in &arrows {
            assert!(
                lines.iter().any(|s| (s.0 - arrow.base).length() < 1e-6
                    || (s.1 - arrow.base).length() < 1e-6),
                "a line ends at the base {:?}",
                arrow.base
            );
        }
    }

    /// An angular dimension's stored arc (short chords) stops at the base of
    /// each arrowhead instead of running on to the tip.
    #[test]
    fn a_stored_angular_dimension_arc_stops_at_the_arrow_base() {
        use document::entities::DimensionAngular3Pt;
        for origin in [Vector3::ZERO, Vector3::new(500_000.0, 4_800_000.0, 0.0)] {
            let mut document = Document::new();
            let p = |x: f64, y: f64| Vector3::new(origin.x + x, origin.y + y, 0.0);
            let (s, c) = 45f64.to_radians().sin_cos();
            let dim = DimensionAngular3Pt {
                angle_vertex: p(0.0, 0.0),
                // A small arc: its chords are shorter than the arrows.
                first_point: p(4.0, 0.0),
                second_point: p(0.0, 4.0),
                definition_point: p(2.0 * c, 2.0 * s),
                ..Default::default()
            };
            let handle = document
                .add_entity(EntityType::Dimension(Box::new(Dimension::Angular3Pt(dim))))
                .unwrap();
            crate::scene::explode::bake_dimension_blocks(&mut document);
            let wires = tessellate(&document, handle);
            let arrows = arrows(&wires);
            assert_eq!(arrows.len(), 2, "two filled arrowheads in the block");
            let lines = segments(&wires);
            for arrow in &arrows {
                let axis = arrow.base - arrow.tip;
                let len = axis.length();
                let dir = axis / len;
                for s in &lines {
                    // Extension lines meet the tip across the arrow: only
                    // runs along it count.
                    let run = s.1 - s.0;
                    if run.length() <= 1e-12 || run.dot(dir).abs() < 0.5 * run.length() {
                        continue;
                    }
                    // The arrowhead's own outline stays within it.
                    if (s.0 - arrow.tip).length() < len * 1.1 && (s.1 - arrow.tip).length() < len * 1.1 {
                        continue;
                    }
                    for q in [s.0, s.1] {
                        let along = (q - arrow.tip).dot(dir);
                        let off = (q - arrow.tip - dir * along).length();
                        assert!(
                            !(along < len * 0.97 && along > -len * 0.01 && off < len * 0.2),
                            "the arc has a point {q:?} under the arrow at {:?}",
                            arrow.tip
                        );
                    }
                }
                assert!(
                    lines.iter().any(|s| [s.0, s.1].iter().any(|q| (*q - arrow.base).length() < len * 0.05)),
                    "the arc reaches the base {:?}",
                    arrow.base
                );
            }
        }
    }

    #[test]
    fn a_stored_dimension_block_line_stops_at_the_arrow_base() {
        check(Vector3::ZERO);
    }

    #[test]
    fn a_stored_dimension_block_line_stops_at_the_arrow_base_far_from_the_origin() {
        check(Vector3::new(500_000.0, 4_800_000.0, 0.0));
    }
}
