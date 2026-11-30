//! Legacy rows the planner does not yet own, and the planner rows dropped for the same
//! reasons (joint list 1.5, 3.2, 3.5).
use quiddity::dimensioning::{Input, Kind, Required, Support};
use serde_json::{Map, Value, json};

use super::{ids, on_holes, overlaps};

pub(super) fn deferred(input: &Input, r: &Map<String, Value>) -> bool {
    let faces = ids(r, "faces");
    // An unanchored legacy requirement remains a diagnostic, never an invented support.
    if faces.is_empty() {
        return true;
    }
    if on_holes(input, &faces) {
        // Slice one's location grammar requires principal drilling directions.
        // Oblique hole locations keep their existing physical reference path.
        return r.get("kind").and_then(Value::as_str) == Some("location")
            && input
                .holes
                .iter()
                .filter(|h| overlaps(&faces, &h.support.faces))
                .any(|h| h.direction.iter().filter(|v| v.abs() >= 1e-6).count() != 1);
    }
    if r.get("kind").and_then(Value::as_str) == Some("size") {
        return true;
    }
    if !input.cartesian_envelope {
        return true;
    }
    // Nonprincipal plane directions are outside the shared Cartesian ladder.
    let physical_principal = |faces: &[usize]| {
        !faces.is_empty()
            && input
                .planes
                .iter()
                .any(|p| faces.iter().all(|f| p.support.faces.contains(f)))
    };
    if r.get("kind").and_then(Value::as_str) == Some("location")
        && (!physical_principal(&faces) || !physical_principal(&ids(r, "reference")))
    {
        return true;
    }
    // A deferred family's planes are not deferred levels: quiddity locates every interior
    // principal plane level at its station (stage 2), so a location between two physical
    // principal planes is the planner's whatever family owns them (a stored 3 from a channel
    // plane on the spindle reaches it as stated, and joins its chain).
    // Bounded shoulder stations need a point/edge-specific PMI aspect. Keep
    // their old physical-plane witnesses until that lowering is supported.
    input.planes.iter().any(|p| {
        overlaps(&faces, &p.support.faces)
            && input.steps.shoulders.iter().any(|s| {
                s.axis == p.axis
                    && s.body == p.body
                    && (s.support.at[p.axis] - p.support.at[p.axis]).abs() <= 0.00051
            })
    }) || input
        .steps
        .heights
        .iter()
        .any(|s| overlaps(&faces, &s.faces) && plane_mismatch(input, s, input.steps.axis))
}
fn plane_mismatch(input: &Input, s: &Support, axis: usize) -> bool {
    if !s.plane || s.faces.is_empty() {
        return false;
    }
    let physical = input.planes.iter().find(|p| {
        p.axis == axis
            && p.support.body == s.body
            && s.faces.iter().all(|f| p.support.faces.contains(f))
    });
    physical.is_none_or(|p| (p.support.at[axis] - s.at[axis]).abs() > 1e-4)
}

pub(super) fn drop_shoulder_stations(
    required: &mut Vec<Required>,
    unresolved: &mut Vec<Map<String, Value>>,
) {
    required.retain(|r| {
        if matches!(&r.kind, Kind::Location { from,to,.. }
            if from.feature.starts_with("shoulder:") || to.feature.starts_with("shoulder:"))
        {
            unresolved.push(json!({"kind":"location", "feature":r.covers.join(","),
                "faces":[], "nominal":r.nominal,
                "not_written_reason":format!("shared planner {}: bounded shoulder station needs point/edge-specific PMI; not written; legacy physical-plane path retained where available",r.id)})
                .as_object().unwrap().clone());
            false
        } else { true }
    });
}

pub(super) fn drop_plane_mismatches(
    required: &mut Vec<Required>,
    input: &Input,
    unresolved: &mut Vec<Map<String, Value>>,
) {
    required.retain(|r| {
        if matches!((&r.kind, r.kind.axis()),(Kind::Location {from,to,..}, Some(axis))
            if plane_mismatch(input,from,axis) || plane_mismatch(input,to,axis)) {
            unresolved.push(json!({"kind":"location","feature":r.covers.join(","),"faces":[],
                "not_written_reason":format!("shared planner {}: support has no matching physical principal-plane station; retained legacy measured plane dimension",r.id)})
                .as_object().unwrap().clone());
            false
        } else {true}
    });
}
