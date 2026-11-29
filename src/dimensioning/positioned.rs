//! Positioned members of a shared offset (joint list 3.4).
use std::collections::BTreeSet;

use quiddity::dimensioning::{self as shared, Input, Kind, Required, Support, Tolerance};
use serde_json::{Map, Value};

use super::ids;

/// Preserve the unpositioned part of a shared offset when the planner's
/// representative is covered by a position tolerance in the same write.
pub(super) fn retain_unpositioned_targets(
    required: &mut [Required],
    input: &Input,
    answered: &[Map<String, Value>],
) {
    let position_faces: BTreeSet<_> = answered
        .iter()
        .filter(|r| r.get("kind").and_then(Value::as_str) == Some("position"))
        .flat_map(|r| ids(r, "faces"))
        .collect();
    if position_faces.is_empty() {
        return;
    }
    let positioned: BTreeSet<_> = input
        .holes
        .iter()
        .filter(|h| h.support.faces.iter().any(|f| position_faces.contains(f)))
        .map(|h| h.support.feature.as_str())
        .collect();
    for row in required {
        if row.tolerance != Tolerance::General
            || matches!(row.pattern, Some(shared::PatternRole::Pitch { .. }))
        {
            continue;
        }
        let Some(ref axis) = row.kind.axis() else {
            continue;
        };
        let Kind::Location { to, .. } = &mut row.kind else {
            continue;
        };
        if to.plane || !row.covers.iter().any(|id| positioned.contains(id.as_str())) {
            continue;
        }
        let shares_offset =
            |s: &Support| s.body == to.body && (s.at[*axis] - to.at[*axis]).abs() < 1e-4;
        let Some(remaining) = input.holes.iter().map(|h| &h.support).find(|s| {
            shares_offset(s)
                && row.covers.contains(&s.feature)
                && !positioned.contains(s.feature.as_str())
        }) else {
            // The conflict pass retains its established diagnostic for a wholly
            // positioned measurement.
            continue;
        };
        if to.faces.iter().any(|f| position_faces.contains(f)) {
            *to = remaining.clone();
        }
        row.covers.retain(|id| !positioned.contains(id.as_str()));
    }
}
