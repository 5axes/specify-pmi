//! Planner rows dropped after planning: curved ends and thread drilling.
use quiddity::dimensioning::{Input, Kind, Required};
use serde_json::Value;
use std::collections::BTreeSet;

use crate::rules::Intent;

use super::{ids, overlaps};

/// The planned locations to a curved end quiddity gives no tangent (a bound no cylinder touches,
/// reached only by inclined faces: CTC-04's 130.604). Such a location could only read as one to
/// an axis, so it is not written; `apply` reports it, rather than dropping it silently.
pub(super) fn tangentless_ends(required: &[Required]) -> BTreeSet<String> {
    required
        .iter()
        .filter(|r| {
            matches!(&r.kind, Kind::Location { from, to, .. }
            if [from, to].into_iter().any(|s| s.feature.starts_with("end:") && s.tangent.is_none()))
        })
        .map(|r| r.id.clone())
        .collect()
}

/// Why a location to a tangent-less curved end is not written.
pub(super) const TANGENTLESS_END: &str = "measures to a curved end no cylinder touches at the part's \
     bound (it is reached only by inclined faces), so it could only read as a distance to an axis: \
     left to a drawing";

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
