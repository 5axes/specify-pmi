//! Reference proofs over legacy and planned plane spans, and the legacy spans the plan
//! repeats (joint list 2.1-2.4).
use std::collections::BTreeMap;

use quiddity::dimensioning::{Input, Kind, Required, Support};
use serde_json::{Map, Value, json};

use crate::rules::Intent;

use super::deferred::deferred;
use super::{DEPTH_NEAR, ids, is_straight_depth, support};

fn station_path(
    edges: &[(String, usize, Support, Support)],
    body: Option<usize>,
    axis: usize,
    start: f64,
    end: f64,
    near: f64,
) -> Option<Vec<String>> {
    let mut reached = vec![(start, Vec::<String>::new())];
    let mut cursor = 0;
    while cursor < reached.len() {
        let (station, proof) = reached[cursor].clone();
        cursor += 1;
        if !proof.is_empty() && (station - end).abs() < near {
            return Some(proof);
        }
        for (id, k, a, b) in edges {
            if *k != axis || a.body != body || b.body != body {
                continue;
            }
            let next = if (a.at[axis] - station).abs() < 1e-4 {
                Some(b.at[axis])
            } else if (b.at[axis] - station).abs() < 1e-4 {
                Some(a.at[axis])
            } else {
                None
            };
            if let Some(next) = next
                && !reached.iter().any(|(at, _)| (at - next).abs() < 1e-4)
            {
                let mut by = proof.clone();
                by.push(id.clone());
                reached.push((next, by));
            }
        }
    }
    None
}

pub(super) fn depth_intervals(
    input: &Input,
    authorities: &BTreeMap<String, Map<String, Value>>,
    r: &Required,
) -> Vec<(Option<usize>, usize, f64, f64)> {
    let mut spans = Vec::new();
    if is_straight_depth(&r.kind) && !authorities.contains_key(&r.id) {
        for h in input
            .holes
            .iter()
            .filter(|h| r.covers.contains(&h.support.feature))
        {
            for axis in 0..3 {
                if h.direction[axis].abs() > 0.999 {
                    let entry = h.support.at[axis];
                    let end = entry + h.direction[axis] * r.nominal;
                    spans.push((h.support.body, axis, entry, end));
                }
            }
        }
    }
    spans
}

pub(super) fn same_span(
    input: &Input,
    required: &[Required],
    group_supports: &[Support],
    row: &Map<String, Value>,
) -> bool {
    let from = support(input, &ids(row, "reference"), group_supports);
    let to = support(input, &ids(row, "faces"), group_supports);
    match (from, to) {
        (Some(a), Some(b)) => required.iter().any(|r| {
            matches!((&r.kind, r.kind.axis().as_ref()),
                (Kind::Location { from, to, .. }, Some(axis)) if
                ((a.at[*axis]-from.at[*axis]).abs()<1e-4 && (b.at[*axis]-to.at[*axis]).abs()<1e-4
                || (a.at[*axis]-to.at[*axis]).abs()<1e-4 && (b.at[*axis]-from.at[*axis]).abs()<1e-4)
                && (a.at[*axis]-b.at[*axis]).abs()>1e-4
                && a.plane && b.plane && from.plane && to.plane
                && a.body == from.body && b.body == to.body)
        }),
        _ => false,
    }
}

pub(super) fn reference_proofs(
    input: &Input,
    intent: &Intent,
    authorities: &BTreeMap<String, Map<String, Value>>,
    required: &mut [Required],
) {
    // Check depth references against both the planner and retained legacy spans.
    // This is boundary validation, not another selection pass: all independent
    // hole/plane requirements still come from the shared planner.
    let stored_dimensions = authorities
        .values()
        .any(|r| r.get("stored") == Some(&json!(true)));
    let mut baselines: Vec<_> = intent
        .general
        .iter()
        .filter(|row| !stored_dimensions && deferred(input, row))
        .filter_map(|row| {
            let a = support(input, &ids(row, "reference"), &[])?;
            let b = support(input, &ids(row, "faces"), &[])?;
            let axis = input.planes.iter().find(|p| p.support == a)?.axis;
            (a.plane && b.plane)
                .then(|| (format!("legacy:{}/to/{}", a.feature, b.feature), axis, a, b))
        })
        .chain(required.iter().filter_map(|r| {
            let Kind::Location { from, to, .. } = &r.kind else {
                return None;
            };
            let axis = &r.kind.axis()?;
            if !from.plane || r.reference.is_some() {
                return None;
            }
            // A coincident point survivor can carry a physical-plane interval.
            // Its covered plane still owns an edge, just as in the shared lint.
            let plane = if to.plane {
                Some(to)
            } else {
                input
                    .planes
                    .iter()
                    .map(|p| &p.support)
                    .chain(input.steps.heights.iter())
                    .find(|s| {
                        r.covers.contains(&s.feature)
                            && s.body == to.body
                            && (s.at[*axis] - to.at[*axis]).abs() < 1e-4
                    })
            }?;
            Some((r.id.clone(), *axis, from.clone(), plane.clone()))
        }))
        .collect();
    // Keep legacy and authored edges first, then admit each planned plane span
    // only if independent. Determined generated spans remain reference quantities.
    let all_planes = baselines.clone();
    baselines.retain(|(id, _, _, _)| id.starts_with("legacy:") || authorities.contains_key(id));
    for r in required.iter_mut() {
        if authorities.contains_key(&r.id) {
            continue;
        }
        if let Some((id, axis, from, to)) = all_planes.iter().find(|(id, _, _, _)| id == &r.id) {
            if let Some(by) = station_path(
                &baselines,
                from.body,
                *axis,
                from.at[*axis],
                to.at[*axis],
                1e-4,
            ) {
                r.reference = Some(by);
            } else {
                baselines.push((id.clone(), *axis, from.clone(), to.clone()));
            }
        }
    }
    for r in required.iter_mut() {
        for (body, axis, entry, end) in depth_intervals(input, authorities, r) {
            if let Some(by) = station_path(&baselines, body, axis, entry, end, DEPTH_NEAR) {
                r.reference = Some(by);
            }
        }
    }
}
