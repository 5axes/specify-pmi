//! Planner rows dropped after planning: curved ends and thread drilling (stay);
//! faceless supports (joint list 1.6).
use quiddity::dimensioning::{Input, Kind, Required};
use serde_json::Value;

use crate::rules::Intent;

use super::{ids, overlaps};

pub(super) fn drop_tangentless_ends(required: &mut Vec<Required>) {
    // A curved end is written at quiddity's tangent point (#314). A bound no cylinder touches
    // (reached only by inclined faces) has none: a location to it could only read as one to an
    // axis, so, like the bounding-box envelope's, it is left to a drawing.
    required.retain(|r| {
        !matches!(&r.kind, Kind::Location { from, to, .. }
            if [from, to].into_iter().any(|s| s.feature.starts_with("end:") && s.tangent.is_none()))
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

pub(super) fn drop_faceless_supports(required: &mut Vec<Required>) {
    // Synthetic envelope supports are useful to a drawing, but cannot anchor our
    // semantic location PMI. Keep the recognition deferrals and never invent faces.
    required.retain(|r| {
        !matches!(&r.kind, Kind::Location { from, to, .. }
        if from.faces.is_empty() || to.faces.is_empty())
    });
}
