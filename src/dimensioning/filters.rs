//! Planner rows dropped after planning: curved ends and thread drilling (stay); unknown
//! bottoms (joint list 1.1); faceless supports (1.6); depths repeated as locations, and hole
//! floors (1.4).
use std::collections::{BTreeMap, BTreeSet};

use quiddity::dimensioning::{Input, Kind, Required};
use serde_json::{Map, Value, json};

use crate::rules::Intent;

use super::baselines::depth_intervals;
use super::{DEPTH_NEAR, ids, overlaps};

pub(super) fn drop_curved_ends(required: &mut Vec<Required>) {
    // A curved end's tangent station (quiddity's `end:` support, which replaced the bounding-box
    // envelope in 0.7.0) cannot anchor semantic location PMI: on its cylinder, a location reads
    // as one to the cylinder's axis. Like the envelope's, these locations are left to a drawing.
    required.retain(|r| {
        !matches!(&r.kind, Kind::Location { from, to, .. }
            if from.feature.starts_with("end:") || to.feature.starts_with("end:"))
    });
}

pub(super) fn drop_thread_drilling(required: &mut Vec<Required>, input: &Input, intent: &Intent) {
    // The thread callout already carries these atomic drilling requirements.
    // Keep enlargements (counterbores, spotfaces, countersinks) independent.
    required.retain(|r| {
        !matches!(&r.kind, Kind::Size { role, .. }
        if matches!(role.as_str(), "bore.diameter" | "bore.depth")
        && r.covers.iter().all(|id| input.holes.iter().find(|h| &h.support.feature == id)
            .is_some_and(|h| intent.requirements.iter().any(|a|
                a.get("kind").and_then(Value::as_str) == Some("thread")
                && overlaps(&ids(a, "faces"), &h.support.faces)
                && a.get(if role == "bore.depth" { "drill_depth" } else { "drill_diameter" })
                    .and_then(Value::as_f64).is_some_and(|n| (n-r.nominal).abs()<1e-4)))))
    });
}

pub(super) fn drop_unknown_bottoms(
    required: &mut Vec<Required>,
    input: &Input,
    authorities: &BTreeMap<String, Map<String, Value>>,
    unresolved: &mut Vec<Map<String, Value>>,
) {
    required.retain(|r| {
        if !authorities.contains_key(&r.id)
            && matches!(&r.kind, Kind::Size { role,.. } if role == "bore.depth")
            && r.covers.iter().any(|id| input.holes.iter().any(|h|
                &h.support.feature == id && h.bottom == quiddity::features::holes::Bottom::Unknown))
        {
            unresolved.push(json!({"kind":"size", "feature":r.covers.join(","),
                "faces":[], "nominal":r.nominal,
                "not_written_reason":format!("shared planner {}: bottom is unknown; bore extent is not an established blind drilling depth",r.id)})
                .as_object().unwrap().clone());
            false
        } else { true }
    });
}

pub(super) fn drop_faceless_supports(required: &mut Vec<Required>) {
    // Synthetic envelope supports are useful to a drawing, but cannot anchor our
    // semantic location PMI. Keep the recognition deferrals and never invent faces.
    required.retain(|r| {
        !matches!(&r.kind, Kind::Location { from, to, .. }
        if from.faces.is_empty() || to.faces.is_empty())
    });
}

pub(super) fn drop_supplemental_depths(
    required: &mut Vec<Required>,
    input: &Input,
    authorities: &BTreeMap<String, Map<String, Value>>,
) {
    // A new level can sit on the floor of an enlargement, whose faces the
    // hole consults without claiming. Keep the existing depth callout when it
    // measures the same two stations, as on CTC-02's 8 mm counterbore.
    let supplemental: BTreeSet<_> = input
        .steps
        .shoulders
        .iter()
        .filter(|p| p.support.feature.starts_with("plane:"))
        .map(|p| p.support.feature.as_str())
        .collect();
    if !supplemental.is_empty() {
        let depths: Vec<_> = required
            .iter()
            .flat_map(|r| depth_intervals(input, authorities, r))
            .collect();
        required.retain(|r| {
            let Kind::Location { from, to, .. } = &r.kind else {
                return true;
            };
            let Some(ref axis) = r.kind.axis() else {
                return true;
            };
            authorities.contains_key(&r.id)
                || !supplemental.contains(to.feature.as_str())
                || !from.plane
                || !depths.iter().any(|&(body, k, entry, end)| {
                    from.body == body
                        && to.body == body
                        && *axis == k
                        && (from.at[k] - entry).abs() < DEPTH_NEAR
                        && (to.at[k] - end).abs() < DEPTH_NEAR
                })
        });
    }
}

// A deferred owner does not license a second statement of a planned span.
// Hole floors belong to the drilling callout, including floors absent from
// the legacy recogniser's defining-face list (notably the pin's flat floor).
pub(super) fn hole_floor(input: &Input, row: &Map<String, Value>) -> bool {
    input.planes.iter().any(|p| {
        overlaps(&p.support.faces, &ids(row, "faces"))
            && input.holes.iter().any(|h| {
                h.bottom != quiddity::features::holes::Bottom::Unknown
                    && h.support.body == p.support.body
                    && h.depth.is_some_and(|depth| {
                        h.direction[p.axis].abs() > 0.999
                            && (p.support.at[p.axis]
                                - h.support.at[p.axis]
                                - h.direction[p.axis] * depth)
                                .abs()
                                < DEPTH_NEAR
                    })
            })
    })
}
