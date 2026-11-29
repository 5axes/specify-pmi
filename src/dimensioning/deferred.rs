//! Legacy rows the planner does not own: rows with no faces, sizes off holes, rows on a part
//! whose envelope is a later-slice owner's, and rows on faces quiddity defers.
use quiddity::dimensioning::Input;
use serde_json::{Map, Value};

use super::{ids, on_holes, overlaps};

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
    // A plane row needs a recognised plane at both ends.
    let physical = |faces: &[usize]| {
        !faces.is_empty()
            && input
                .planes
                .iter()
                .map(|p| &p.support)
                .chain(input.inclined.iter().map(|p| &p.support))
                .any(|s| faces.iter().all(|f| s.faces.contains(f)))
    };
    if r.get("kind").and_then(Value::as_str) == Some("location")
        && (!physical(&faces) || !physical(&ids(r, "reference")))
    {
        return true;
    }
    // Parallel inclined planes are located from one another along their normal (a line's
    // origin plane is deferred only for its own position).
    let inclined = |faces: &[usize]| {
        input
            .inclined
            .iter()
            .find(|p| faces.iter().all(|f| p.support.faces.contains(f)))
            .map(|p| p.direction)
    };
    if r.get("kind").and_then(Value::as_str) == Some("location")
        && inclined(&faces).is_some()
        && inclined(&faces) == inclined(&ids(r, "reference"))
    {
        return false;
    }
    input.deferred.iter().any(|d| overlaps(&faces, &d.faces))
}
