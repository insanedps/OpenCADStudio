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
fn cut_at(p: DVec3, q: DVec3, arrows: &[Arrow]) -> Option<DVec3> {
    arrows.iter().find_map(|arrow| {
        let body = arrow.base - arrow.tip;
        let len = body.length();
        if (p - arrow.tip).length() > len * 1e-3 {
            return None;
        }
        let run = q - p;
        let run_len = run.length();
        (run_len > len && run.dot(body) >= 0.999 * run_len * len).then_some(arrow.base)
    })
}

/// Cuts the lines of an expanded dimension picture block at the bases of its
/// filled arrowheads (see the module doc).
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
                    if let Some(base) = cut_at(at(start), at(start + 1), &arrows) {
                        cuts.push((start, base));
                    }
                    if let Some(base) = cut_at(at(end), at(end - 1), &arrows) {
                        cuts.push((end, base));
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

    #[test]
    fn a_stored_dimension_block_line_stops_at_the_arrow_base() {
        check(Vector3::ZERO);
    }

    #[test]
    fn a_stored_dimension_block_line_stops_at_the_arrow_base_far_from_the_origin() {
        check(Vector3::new(500_000.0, 4_800_000.0, 0.0));
    }
}
