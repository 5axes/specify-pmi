//! Rows the planner does not own, kept as they are rather than stated to it: rows with no
//! faces, sizes off holes (a turned fit), locations on a part whose envelope is a later-slice
//! owner's or without a plane the planner locates at each end (a draft face). These are
//! answered, stored and extra rows, and an old intent's General rows at the writer's upgrade.
use quiddity::dimensioning::Input;
use serde_json::{Map, Value};

use super::{ids, on_holes};

pub(super) fn deferred(input: &Input, r: &Map<String, Value>) -> bool {
    let faces = ids(r, "faces");
    // An unanchored legacy requirement remains a diagnostic, never an invented support.
    if faces.is_empty() {
        return true;
    }
    // The planner locates every hole, inclined ones along their own normal.
    if on_holes(input, &faces) {
        return false;
    }
    if r.get("kind").and_then(Value::as_str) == Some("size") {
        return true;
    }
    if !input.cartesian_envelope {
        return true;
    }
    // A plane row needs a plane the planner locates at both ends: a principal plane, or an
    // inclined one steeper than a draft face (`plan` defers those).
    let physical = |faces: &[usize]| {
        !faces.is_empty()
            && input
                .planes
                .iter()
                .map(|p| &p.support)
                .chain(
                    input
                        .inclined
                        .iter()
                        .filter(|p| {
                            p.inclination_deg
                                .is_none_or(|d| d > input.policy.draft_angle_max_deg)
                        })
                        .map(|p| &p.support),
                )
                .any(|s| faces.iter().all(|f| s.faces.contains(f)))
    };
    if r.get("kind").and_then(Value::as_str) == Some("location")
        && (!physical(&faces) || !physical(&ids(r, "reference")))
    {
        return true;
    }
    // A deferred family's planes are not deferred levels: quiddity locates every interior
    // principal plane level at its station (stage 2), so a location between two physical
    // principal planes is the planner's whatever family owns them (a stored 3 from a channel
    // plane on the spindle reaches it as stated, and joins its chain).
    false
}
