//! How the parts of an assembly fit together, as answers to suggest (port of `mates.py`).
//!
//! A part on its own says only what its holes could be: a Ø4.2 hole is an M5 tap drill or just a
//! hole. In an assembly the part next to it says more. Every cylindrical face of every part is
//! placed where each of its instances is, and two that share an axis and meet along it, in
//! different parts (or different instances of one), are a mate:
//!
//! * a tap drill under a clearance hole for the same screw: tapped, and clearance;
//! * two clearance holes for the same bolt: clearance, a bolt through both;
//! * a shaft in a bore of its own size: a fit, H7 in the bore and h6 on the shaft;
//! * a shaft at a thread's size in its tap drill: a thread, and tapped.
//!
//! Each is a suggestion with its reason, by face index of the part analysed ([`mates`]). A face
//! whose mates disagree gets none. The rules offer a suggestion as the default, to be checked;
//! nothing is decided from an assembly alone. (`mates.suggestion`, which the rules use to read
//! these, is ported with the rules.)
//!
//! A flat face against another part's -- the two facing each other in one plane, overlapping --
//! is a contact ([`contacts`]): what locates the part there, and so its likely primary datum.
//!
//! Finding them is quiddity's: [`quiddity::mates::cylinder_mates`] (cylinders on one axis
//! meeting along it, bore or shaft from quiddity's cylinder evidence) and
//! [`quiddity::mates::planar_contacts`] (facing flat faces in one plane, with their exact common
//! area, or the kernel's reason it could not be measured). What a mate means, which face's mates
//! disagree, and the largest contact of a face are chosen here.

// Assembly geometry paths are unreachable from Session::open, which refuses multiple parts/placements.
use std::collections::BTreeSet;

use quiddity::mates::{FaceRef, Placed};
use serde_json::{Map, Value, json};

use crate::part::LoadedPart;
use crate::pyfmt;
use crate::standards;

/// How far a shaft and a bore may differ in diameter and still be one size.
pub const SAME_SIZE: f64 = 0.05;

/// One side of a mate: whether it is a bore (the material outside it), and its diameter.
#[derive(Clone, Copy, Debug)]
struct Round {
    bore: bool,
    diameter: f64,
}

/// Every part with the placements of its instances, as quiddity takes them.
fn placed(parts: &[LoadedPart]) -> Vec<Placed<'_>> {
    parts
        .iter()
        .map(|p| (&p.part, p.placements.as_slice()))
        .collect()
}

/// Where a pair is seen from one part: (its instance, the other part, the other's instance,
/// its face, the other's face).
type Seen = (usize, usize, usize, usize, usize);

/// A pair found by quiddity (each instance pair once, `a` the earlier), seen from the `part`-th
/// part: (its instance, the other part, the other's instance, its face, the other's face), for
/// each side that is of `part` (both, for two instances of one part).
fn from_part(part: usize, a: FaceRef, b: FaceRef) -> Vec<(Seen, bool)> {
    let mut out = Vec::new();
    if a.part == part {
        out.push(((a.instance, b.part, b.instance, a.face, b.face), true));
    }
    if b.part == part {
        out.push(((b.instance, a.part, a.instance, b.face, a.face), false));
    }
    out
}

/// Suggested answers for the `part`-th of `parts` (all of one assembly, as
/// [`crate::part::load_all`] gives them), from its mates: face index (as a string) ->
/// `{"value": answer, "reason": why}`, in the order the faces were first found mated, as
/// Python's dict is.
pub fn mates(parts: &[LoadedPart], part: usize) -> Map<String, Value> {
    // Each mate seen from this part, in the order this part's instances, then the other parts
    // and their instances, then this part's faces meet them.
    let mut seen = Vec::new();
    for m in quiddity::mates::cylinder_mates(&placed(parts)) {
        let round_a = Round {
            bore: m.bore_a,
            diameter: m.diameters[0],
        };
        let round_b = Round {
            bore: m.bore_b,
            diameter: m.diameters[1],
        };
        for (key, a_is_mine) in from_part(part, m.a, m.b) {
            let (mine, theirs) = if a_is_mine {
                (round_a, round_b)
            } else {
                (round_b, round_a)
            };
            seen.push((key, mine, theirs));
        }
    }
    seen.sort_by_key(|(key, _, _)| *key);
    // Face -> its suggestions, in the order faces were first found (Python's dict of sets).
    let mut found: Vec<(usize, BTreeSet<(String, String)>)> = Vec::new();
    for ((_, other, _, face, _), mine, theirs) in seen {
        let name = display_name(&parts[other], other);
        let Some(suggestion) = suggest(&mine, &theirs, &name) else {
            continue;
        };
        match found.iter_mut().find(|(f, _)| *f == face) {
            Some((_, set)) => {
                set.insert(suggestion);
            }
            None => found.push((face, BTreeSet::from([suggestion]))),
        }
    }
    let mut out = Map::new();
    for (face, suggestions) in found {
        let values: BTreeSet<&str> = suggestions.iter().map(|(v, _)| v.as_str()).collect();
        if values.len() == 1 {
            // Python's min() of the (value, reason) tuples: the first in the ordered set.
            // values.len() == 1 proves suggestions contains at least one tuple.
            let (value, reason) = suggestions.into_iter().next().expect("one suggestion");
            out.insert(face.to_string(), json!({"value": value, "reason": reason}));
        }
    }
    out
}

/// The flat faces of the `part`-th of `parts` against another part's: face index (as a string)
/// -> `{"part": its name, "area": how much of the two overlap, rounded to 3 decimals}`, the
/// largest where a face meets several. A pair whose overlap cannot be measured is left out; use
/// [`contacts_with_refusals`] to report them.
pub fn contacts(parts: &[LoadedPart], part: usize) -> Map<String, Value> {
    contacts_with_refusals(parts, part).0
}

/// [`contacts`], and why each pair of facing, coplanar, overlapping faces that could not be
/// measured was left out (one line per pair and instance, in the order met).
pub fn contacts_with_refusals(
    parts: &[LoadedPart],
    part: usize,
) -> (Map<String, Value>, Vec<String>) {
    let (contacts, refused) = quiddity::mates::planar_contacts(&placed(parts));
    // Each seen from this part, in the order its instances, then the other parts and their
    // instances, then the other's faces, then this part's, meet.
    let order = |(i, other, j, mine, theirs): Seen| (i, other, j, theirs, mine);
    let mut areas = Vec::new();
    for c in contacts {
        for (key, _) in from_part(part, c.a, c.b) {
            areas.push((order(key), c.area));
        }
    }
    areas.sort_by_key(|(key, _)| *key);
    let mut out = Map::new();
    for ((_, other, _, _, face), area) in areas {
        let key = face.to_string();
        // Python compares with the area already stored, which is rounded.
        let best = out
            .get(&key)
            .and_then(|c: &Value| c["area"].as_f64())
            .unwrap_or(0.0);
        if area > 0.0 && area > best {
            let name = display_name(&parts[other], other);
            out.insert(
                key,
                json!({"part": name, "area": pyfmt::round_half_even(area, 3)}),
            );
        }
    }
    let mut refusals = Vec::new();
    for r in refused {
        for (key, _) in from_part(part, r.a, r.b) {
            refusals.push((order(key), r.reason.clone()));
        }
    }
    refusals.sort_by_key(|(key, _)| *key);
    let refusals = refusals
        .into_iter()
        .map(|((i, other, j, theirs, mine), why)| {
            format!(
                "face {mine} (instance {i}) against face {theirs} of {} (instance {j}): {why}",
                display_name(&parts[other], other)
            )
        })
        .collect();
    (out, refusals)
}

/// Python's `parts[other].name or f"part {other}"`.
fn display_name(part: &LoadedPart, index: usize) -> String {
    if part.name.is_empty() {
        format!("part {index}")
    } else {
        part.name.clone()
    }
}

/// What `a` is, from `b` (of the part `name`) on its axis: (value, reason), the reason text
/// exactly Python's.
fn suggest(a: &Round, b: &Round, name: &str) -> Option<(String, String)> {
    let db = pyfmt::fmt3(b.diameter);
    if a.bore && b.bore {
        let tapped = standards::match_size(a.diameter, &standards::TAP_DRILL);
        if let Some(tapped) = tapped
            && standards::clearance_bolts(b.diameter).contains(&tapped)
        {
            return Some((
                format!("tapped:{tapped}"),
                format!(
                    "it lines up with the ⌀{db} {tapped} clearance hole in {name}: \
                     a screw through that threads in here"
                ),
            ));
        }
        let screw = standards::match_size(b.diameter, &standards::TAP_DRILL);
        if let Some(screw) = screw
            && standards::clearance_bolts(a.diameter).contains(&screw)
        {
            return Some((
                format!("clearance:{screw}"),
                format!(
                    "it lines up with the {screw} tap drill in {name}: \
                     a screw passes through it into that"
                ),
            ));
        }
        let theirs = standards::clearance_bolts(b.diameter);
        // Python's max() over the set of bolts both clear; bolt diameters are distinct, so the
        // set's order does not matter.
        let bolt = standards::clearance_bolts(a.diameter)
            .into_iter()
            .filter(|bolt| theirs.contains(bolt))
            .max_by(|x, y| standards::bolt_diameter(x).total_cmp(&standards::bolt_diameter(y)))?;
        return Some((
            format!("clearance:{bolt}"),
            format!("it lines up with the ⌀{db} hole in {name}: a {bolt} bolt passes through both"),
        ));
    }
    if a.bore {
        // b is a shaft in it.
        if (a.diameter - b.diameter).abs() <= SAME_SIZE {
            return Some((
                "fit:H7".into(),
                format!("the ⌀{db} shaft of {name} fits in it: H7 assumed, with h6 on the shaft"),
            ));
        }
        let thread = standards::thread_size(b.diameter)?;
        if standards::match_size(a.diameter, &standards::TAP_DRILL) == Some(thread) {
            return Some((
                format!("tapped:{thread}"),
                format!("the {thread} shaft of {name} screws into it"),
            ));
        }
        if standards::clearance_bolts(a.diameter).contains(&thread) {
            return Some((
                format!("clearance:{thread}"),
                format!("the ⌀{db} shaft of {name} passes through it"),
            ));
        }
        return None;
    }
    if b.bore {
        // a is a shaft in b.
        if (a.diameter - b.diameter).abs() <= SAME_SIZE {
            return Some((
                "h6".into(),
                format!("it fits the ⌀{db} bore in {name}: h6 assumed, with H7 in the bore"),
            ));
        }
        let thread = standards::thread_size(a.diameter)?;
        if standards::match_size(b.diameter, &standards::TAP_DRILL) == Some(thread) {
            return Some((
                format!("thread:{thread}"),
                format!("it screws into the {thread} tap drill in {name}"),
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(bore: bool, diameter: f64) -> Round {
        Round { bore, diameter }
    }

    #[test]
    fn suggestions_read_as_python_writes_them() {
        let tap = round(true, 4.2);
        let clearance = round(true, 5.5);
        assert_eq!(
            suggest(&tap, &clearance, "cover"),
            Some((
                "tapped:M5".into(),
                "it lines up with the ⌀5.5 M5 clearance hole in cover: a screw through that \
                 threads in here"
                    .into()
            ))
        );
        let shaft = round(false, 5.0);
        assert_eq!(
            suggest(&shaft, &tap, "base"),
            Some((
                "thread:M5".into(),
                "it screws into the M5 tap drill in base".into()
            ))
        );
        // Two holes no bolt clears both of: nothing.
        let wide = round(true, 30.0);
        assert_eq!(suggest(&wide, &clearance, "x"), None);
    }
}
