//! Datums: which are proposed and asked, what the answers make of them, how datum B and C are
//! held to the datums before them, and the frames a position may be measured from.

// Coordinate indexing uses [f64; 3] (or a bounded 0..3 loop), never variable-length JSON arrays.
use std::collections::HashSet;

use serde_json::{Map, Value};

use haecceity::measure::{self, Axis, Plane};

use super::py;
use super::records::{
    AxisCandidate, Ctx, Datum, DatumCandidates, DatumKind, Datums, DefaultDatums, Face, Faces,
    PlaneCandidate,
};
use super::{Characteristic, EXTRA_DATUMS, Error, NONE, Question, Result, invalid};
use crate::rule_sources::{self as sources, Rule};

/// The letters A to C, then the extra datums.
pub(crate) const LETTERS: [char; 8] = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H'];

/// `datum_kind`: `plane` for coplanar faces, `axis` for the coaxial cylinders of one hole or
/// boss; anything else cannot be a datum here (Python's `ValueError`, with its message).
pub fn datum_kind(face_ids: &[i64], faces: &Faces) -> Result<DatumKind> {
    let shown: Vec<Value> = face_ids.iter().map(|&i| Value::from(i)).collect();
    kind_of(face_ids, &shown, faces)
}

/// `datum_kind` on faces already read as ids; `shown` is the list as given, for the message.
pub(crate) fn kind_of(face_ids: &[i64], shown: &[Value], faces: &Faces) -> Result<DatumKind> {
    classify(face_ids, faces)?.ok_or_else(|| {
        Error::Invalid(format!(
            "faces {} are neither coplanar faces nor one hole or boss, so they cannot form one \
             datum",
            py::repr(&Value::Array(shown.to_vec()))
        ))
    })
}

/// What `face_ids` form: a plane, an axis, or neither (None: Python's `ValueError`, which
/// callers may catch). A face that is not there, or lacks what the test needs, is an error
/// (Python's `KeyError`, which no caller catches).
pub(crate) fn classify(face_ids: &[i64], faces: &Faces) -> Result<Option<DatumKind>> {
    let chosen: Vec<&Face> = face_ids
        .iter()
        .map(|&i| faces.at(i))
        .collect::<Result<_>>()?;
    let Some(first) = chosen.first() else {
        // Python's chosen[0] raises IndexError; no caller passes an empty datum.
        return invalid("a datum needs at least one face");
    };
    if chosen.iter().all(|f| f.plane.is_some()) && all(&chosen, |f| coplanar(f, first))? {
        return Ok(Some(DatumKind::Plane));
    }
    if chosen.iter().all(|f| f.axis.is_some()) && all(&chosen, |f| coaxial(f, first))? {
        return Ok(Some(DatumKind::Axis));
    }
    Ok(None)
}

/// Python's `all(test(f) for f in faces)`, stopping at the first false.
fn all(faces: &[&Face], test: impl Fn(&Face) -> Result<bool>) -> Result<bool> {
    for f in faces {
        if !test(f)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A flat face's exact plane, as the analysis carries it (`haecceity::measure::plane`).
fn plane_of(f: &Face) -> Result<Plane> {
    f.plane
        .ok_or_else(|| Error::Invalid(format!("face {} has no 'plane'", f.id)))
}

/// A cylindrical face's exact axis and radius (`haecceity::measure::axis`).
fn axis_of(f: &Face) -> Result<Axis> {
    f.axis
        .ok_or_else(|| Error::Invalid(format!("face {} has no 'axis'", f.id)))
}

/// A face's direction: a flat face's outward normal, a cylinder's axis direction.
pub(crate) fn direction(f: &Face) -> Result<[f64; 3]> {
    match (f.plane, f.axis) {
        (Some(p), _) => Ok(p.normal),
        (None, Some(a)) => Ok(a.direction),
        (None, None) => invalid(format!("face {} has no 'plane' or 'axis'", f.id)),
    }
}

/// `_coplanar`: facing the same way at one level (haecceity's test).
pub(crate) fn coplanar(f: &Face, g: &Face) -> Result<bool> {
    Ok(measure::coplanar(&plane_of(f)?, &plane_of(g)?))
}

/// `_coaxial`: one diameter on one axis (faces of one hole or boss; haecceity's test).
pub(crate) fn coaxial(f: &Face, g: &Face) -> Result<bool> {
    Ok(measure::coaxial(&axis_of(f)?, &axis_of(g)?))
}

/// One axis, whatever the diameters and direction sign (haecceity's test).
pub(crate) fn same_axis(f: &Face, g: &Face) -> Result<bool> {
    Ok(measure::same_axis(&axis_of(f)?, &axis_of(g)?))
}

/// Whether area `a` exceeds `b` by more than integration noise (1e-6 mm², or 1e-6 of the
/// larger): noise must not choose between equal faces.
fn larger(a: f64, b: f64) -> bool {
    a - b > 1e-6_f64.max(1e-6 * a.abs().max(b.abs()))
}

/// A flat face of quiddity's plane candidates, with its area and its coplanar group.
#[derive(Clone, Copy)]
struct Flat<'c> {
    id: i64,
    area: f64,
    group: &'c PlaneCandidate,
}

/// Every candidate flat face, in face order.
fn flats(candidates: &DatumCandidates) -> Vec<Flat<'_>> {
    let mut out: Vec<Flat<'_>> = candidates
        .planes
        .iter()
        .flat_map(|group| {
            group
                .faces
                .iter()
                .zip(&group.face_areas)
                .map(move |(&id, &area)| Flat { id, area, group })
        })
        .collect();
    out.sort_by_key(|f| f.id);
    out
}

/// The largest single face of `flats`, the first in face order of near-equal ones.
fn largest<'c>(flats: impl IntoIterator<Item = Flat<'c>>) -> Option<Flat<'c>> {
    flats.into_iter().fold(None, |best, f| match best {
        Some(b) if !larger(f.area, b.area) => Some(b),
        _ => Some(f),
    })
}

/// The faces of `flats` in `chosen`'s coplanar group, ascending.
fn group_ids(flats: &[Flat<'_>], chosen: Flat<'_>) -> Vec<i64> {
    let mut ids: Vec<i64> = flats
        .iter()
        .filter(|f| std::ptr::eq(f.group, chosen.group))
        .map(|f| f.id)
        .collect();
    ids.sort_unstable();
    ids
}

/// Default datums, chosen from quiddity's datum candidates. With `turned`, A is the greatest
/// coaxial seat (its every split face); B is a perpendicular locating face, preferring assembly
/// contact, otherwise the largest. C is empty: a surface of revolution has no clocking datum.
/// Without `turned`, A is the resting (else the largest) face's coplanar group, B and C the
/// largest square faces. Callers with recognised features use `turned_seat` to establish
/// whether the part is turned.
pub fn default_datums(
    candidates: &DatumCandidates,
    faces: &Faces,
    turned: bool,
) -> Result<DefaultDatums> {
    if turned && let Some(axis) = candidates.axes.first() {
        return turned_datums(candidates, faces, axis, &HashSet::new());
    }
    plane_datums(candidates, faces)
}

fn plane_datums(candidates: &DatumCandidates, faces: &Faces) -> Result<DefaultDatums> {
    let flats = flats(candidates);
    let Some(biggest) = largest(flats.iter().copied()) else {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    };
    let a = resting_face(&flats, faces)?.unwrap_or(biggest);
    let a_ids = group_ids(&flats, a);
    let normal = a.group.normal;
    let square: Vec<Flat<'_>> = flats
        .iter()
        .copied()
        .filter(|p| measure::perpendicular(p.group.normal, normal))
        .collect();
    let Some(b) = largest(square.iter().copied()) else {
        return Ok((a_ids, Vec::new(), Vec::new()));
    };
    let c = largest(
        square
            .iter()
            .copied()
            .filter(|p| p.id != b.id && measure::perpendicular(p.group.normal, b.group.normal)),
    );
    Ok((a_ids, vec![b.id], c.map(|p| p.id).into_iter().collect()))
}

/// The turned part's datum seat: quiddity's turned seats, largest first, less any seat with a
/// thread or knurl on it (rough surfaces are evidence the part is turned, never a seat). None
/// when the part is not turned or every seat is rough.
pub(crate) fn turned_seat<'c>(
    ctx: &'c Ctx<'_>,
    answers: &Map<String, Value>,
) -> Result<Option<&'c AxisCandidate>> {
    let Some(turned) = &ctx.candidates.turned else {
        return Ok(None);
    };
    let rough = rough_cylinders(ctx, answers)?;
    Ok(turned
        .seats
        .iter()
        .filter_map(|&k| ctx.candidates.axes.get(k))
        .find(|seat| !seat.faces.iter().any(|f| rough.contains(f))))
}

/// Known threads/knurls, from semantic PMI, recognition, or the effective diameter answer.
/// Resolve grouped and typed answers exactly as the diameter questions do. An explicit
/// plain answer cannot erase a thread or knurl already recorded in the file.
fn rough_cylinders(ctx: &Ctx<'_>, answers: &Map<String, Value>) -> Result<HashSet<i64>> {
    let mut excluded = HashSet::new();
    if let Some(items) = ctx.analysis.get("existing").and_then(Value::as_array) {
        for e in items {
            if e["kind"] == "note"
                && matches!(
                    e["type"].as_str(),
                    Some("knurl" | "external thread" | "internal thread")
                )
                && let Some(ids) = e["faces"].as_array()
            {
                excluded.extend(ids.iter().filter_map(Value::as_i64));
            }
        }
    }
    for f in &ctx.features {
        if matches!(
            f.family,
            "knurls"
                | "turned_knurls"
                | "threads"
                | "external_threads"
                | "internal_threads"
                | "modelled_threads"
        ) {
            excluded.extend(f.faces()?);
        }
    }
    let mut consider = |q: Question| -> Result<()> {
        let value = answers.get(&q.id).or(q.default.as_ref());
        if let Some(Value::String(value)) = value {
            let canonical =
                crate::choices::interpret(&q.id, value, &q.options, q.diameter, q.depth)
                    .map_err(|e| Error::Invalid(e.to_string()))?;
            if canonical.starts_with("thread:") || canonical.starts_with("knurl:") {
                excluded.extend(q.faces);
            }
        }
        Ok(())
    };
    let mut turned = Vec::new();
    for f in ctx.features.iter().filter(|f| f.family == "turned_steps") {
        // Retained answers still describe the surface when PMI coverage hides its
        // question, or changes which feature leads a same-diameter question group.
        if answers.contains_key(&format!("diameter.fit:{}", f.id)) {
            consider(super::turned::turned_question(&[f], ctx)?)?;
        }
        if !f.faces()?.iter().any(|id| ctx.covered.contains(id)) {
            turned.push(f);
        }
    }
    let diameters = turned
        .iter()
        .map(|f| Ok(py::round(f.number("diameter")?, 6)))
        .collect::<Result<Vec<_>>>()?;
    for group in super::same(&turned, &diameters) {
        let group: Vec<_> = group.into_iter().copied().collect();
        consider(super::turned::turned_question(&group, ctx)?)?;
    }
    Ok(excluded)
}

pub(crate) fn defaults_with(ctx: &Ctx<'_>, answers: &Map<String, Value>) -> Result<DefaultDatums> {
    match turned_seat(ctx, answers)? {
        Some(axis) => turned_datums(&ctx.candidates, &ctx.faces, axis, &poor_stops(ctx)),
        None => plane_datums(&ctx.candidates, &ctx.faces),
    }
}

/// Poor axial stops: quiddity's recess faces (a recess's floors and walls, a slot's closed end
/// walls, a blind hole's flat bottom) and the faces a slot or channel opens through, on its end
/// plane.
fn poor_stops(ctx: &Ctx<'_>) -> HashSet<i64> {
    ctx.candidates
        .planes
        .iter()
        .flat_map(|g| g.recess_faces.iter().chain(&g.at_open_end).copied())
        .collect()
}

fn turned_datums(
    candidates: &DatumCandidates,
    faces: &Faces,
    axis: &AxisCandidate,
    poor: &HashSet<i64>,
) -> Result<DefaultDatums> {
    let mut a = axis.faces.clone();
    a.sort_unstable();
    let shoulders: Vec<Flat<'_>> = flats(candidates)
        .into_iter()
        .filter(|f| measure::parallel(f.group.normal, axis.direction))
        .collect();
    let seats: Vec<Flat<'_>> = shoulders
        .iter()
        .copied()
        .filter(|f| !poor.contains(&f.id))
        .collect();
    let seats = if seats.is_empty() && shoulders.len() == 1 {
        shoulders
    } else {
        seats
    };
    let b = match largest(seats.iter().copied()) {
        Some(biggest) => group_ids(&seats, resting_face(&seats, faces)?.unwrap_or(biggest)),
        None => Vec::new(),
    };
    Ok((a, b, Vec::new()))
}

/// A primary axis locates a coaxial hole without a transverse datum or a shoulder. Require
/// every bore face to lie on it, so an offset/parallel or cross hole receives no exemption.
pub(crate) fn axis_locates(bores: &[i64], datums: &Datums, faces: &Faces) -> Result<bool> {
    let Some(a) = datums.get('A').filter(|d| d.kind == DatumKind::Axis) else {
        return Ok(false);
    };
    if bores.is_empty() {
        return Ok(false);
    }
    let first = a
        .faces
        .first()
        .ok_or_else(|| Error::Invalid("datum A needs at least one face".into()))?;
    let axis = faces.at(*first)?;
    for &id in bores {
        let face = faces.at(id)?;
        if face.axis.is_none() || !same_axis(face, axis)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `_resting_face`: in an assembly, the face where the part meets another, the one whose
/// coplanar group among `flats` has the most contact area (the largest of equals); None where
/// no face touches anything.
fn resting_face<'c>(flats: &[Flat<'c>], faces: &Faces) -> Result<Option<Flat<'c>>> {
    let touching: Vec<Flat<'c>> = flats
        .iter()
        .copied()
        .filter(|f| {
            faces
                .get(f.id)
                .is_some_and(|face| py::truthy_opt(face.contact.as_ref()))
        })
        .collect();
    let mut totals = Vec::with_capacity(touching.len());
    for plane in &touching {
        let mut area = 0.0;
        for p in touching
            .iter()
            .filter(|p| std::ptr::eq(p.group, plane.group))
        {
            area += contact_area(faces.at(p.id)?)?;
        }
        totals.push(area);
    }
    let Some(most) = totals.iter().copied().reduce(f64::max) else {
        return Ok(None);
    };
    Ok(largest(
        touching
            .iter()
            .zip(&totals)
            .filter(|&(_, &total)| total == most)
            .map(|(&f, _)| f),
    ))
}

fn contact_area(face: &Face) -> Result<f64> {
    face.contact
        .as_ref()
        .and_then(|c| c.get("area"))
        .and_then(Value::as_f64)
        .ok_or_else(|| Error::Invalid(format!("face {}: its 'contact' has no 'area'", face.id)))
}

/// `_datum_a_doubt`: why the largest plane may not be the primary datum, when another plane
/// (quiddity's coplanar group), facing elsewhere, is nearly as large. Each is named by its
/// largest face.
pub(crate) fn datum_a_doubt(candidates: &DatumCandidates) -> String {
    let [first, second, ..] = candidates.planes.as_slice() else {
        return String::new();
    };
    if second.area < 0.8 * first.area {
        return String::new();
    }
    let lead = |group: &PlaneCandidate| {
        largest(
            group
                .faces
                .iter()
                .zip(&group.face_areas)
                .map(|(&id, &area)| Flat { id, area, group }),
        )
        .map_or(-1, |f| f.id)
    };
    format!(
        "face {} is nearly as large as face {}; the primary datum is whichever the part is \
         mounted on",
        lead(second),
        lead(first)
    )
}

/// The faces a person gave datum `letter`, when they gave any.
fn given_faces(answers: &Map<String, Value>, letter: char) -> Option<Vec<i64>> {
    let ids: Vec<i64> = answers
        .get(&format!("datum.{letter}"))?
        .as_array()?
        .iter()
        .filter_map(Value::as_i64)
        .collect();
    (!ids.is_empty()).then_some(ids)
}

/// The defaults again, around the datums the person gave, by the rule the questions state: A
/// the default A unless a given datum holds one of its faces, then the largest flat group free
/// of them; B the largest free flat face square to A (and to a given C); C the largest free flat
/// face square to A and B. A face another datum was given is never a default (one datum per
/// face). A datum given as an axis, or a face no flat candidate holds, constrains nothing: the
/// letters after it keep their defaults unless those take a given face, which they then lose.
fn respecting_given(
    ctx: &Ctx<'_>,
    answers: &Map<String, Value>,
    (a, b, c): DefaultDatums,
) -> Result<DefaultDatums> {
    let given: Vec<(char, Vec<i64>)> = ['A', 'B', 'C']
        .into_iter()
        .filter_map(|x| given_faces(answers, x).map(|f| (x, f)))
        .collect();
    if given.is_empty() {
        return Ok((a, b, c));
    }
    let of = |x: char| given.iter().find(|(y, _)| *y == x).map(|(_, f)| f.clone());
    let taken: HashSet<i64> = given.iter().flat_map(|(_, f)| f.iter().copied()).collect();
    let flats = flats(&ctx.candidates);
    // A datum's flat group, by any of its faces: None for an axis or a face no flat holds.
    let group = |ids: &[i64]| flats.iter().find(|f| ids.contains(&f.id)).map(|f| f.group);
    let clear = |d: &[i64]| !d.iter().any(|id| taken.contains(id));
    if turned_seat(ctx, answers)?.is_some() {
        // A turned part's datums are its seat axis and a shoulder. A letter whose default the
        // person gave the other letter takes that letter's default instead (the seat given to B
        // makes the shoulder A); a default no letter can take is left out.
        let pool = [a.clone(), b.clone()];
        let mut used: Vec<Vec<i64>> = given.iter().map(|(_, f)| f.clone()).collect();
        let mut pick = |x: char, own: Vec<i64>| -> Vec<i64> {
            if of(x).is_some() {
                return own;
            }
            let choice = std::iter::once(own)
                .chain(pool.iter().cloned())
                .find(|d| !d.is_empty() && clear(d) && !used.contains(d))
                .unwrap_or_default();
            used.push(choice.clone());
            choice
        };
        let a = pick('A', a);
        let b = pick('B', b);
        let c = if of('C').is_some() || clear(&c) {
            c
        } else {
            Vec::new()
        };
        return Ok((a, b, c));
    }
    let a = match of('A') {
        Some(_) => a,
        None if clear(&a) => a,
        // Square to every datum given as a flat face (B is square to A, and C to both).
        None => largest(flats.iter().copied().filter(|p| {
            !taken.contains(&p.id)
                && given
                    .iter()
                    .filter_map(|(_, f)| group(f))
                    .all(|g| measure::perpendicular(p.group.normal, g.normal))
        }))
        .map(|p| group_ids(&flats, p))
        .filter(|ids| clear(ids))
        .unwrap_or_default(),
    };
    let a_faces = of('A').unwrap_or_else(|| a.clone());
    let ga = group(&a_faces);
    let gc = of('C').and_then(|f| group(&f));
    let b = match (of('B'), ga) {
        (Some(_), _) => b,
        (None, Some(ga)) => largest(flats.iter().copied().filter(|p| {
            !taken.contains(&p.id)
                && !a_faces.contains(&p.id)
                && measure::perpendicular(p.group.normal, ga.normal)
                && gc.is_none_or(|gc| measure::perpendicular(p.group.normal, gc.normal))
        }))
        .map(|p| vec![p.id])
        .unwrap_or_default(),
        (None, None) if clear(&b) => b,
        (None, None) => Vec::new(),
    };
    let b_faces = of('B').unwrap_or_else(|| b.clone());
    let c = match (of('C'), ga, group(&b_faces)) {
        (Some(_), _, _) => c,
        (None, Some(ga), Some(gb)) => largest(flats.iter().copied().filter(|p| {
            !taken.contains(&p.id)
                && !a_faces.contains(&p.id)
                && !b_faces.contains(&p.id)
                && measure::perpendicular(p.group.normal, ga.normal)
                && measure::perpendicular(p.group.normal, gb.normal)
        }))
        .map(|p| vec![p.id])
        .unwrap_or_default(),
        (None, _, _) if clear(&c) => c,
        (None, _, _) => Vec::new(),
    };
    Ok((a, b, c))
}

/// Whether a turned part's proposed shoulder B is cited by nothing, so is not proposed. A datum
/// is identified only where a tolerance refers to it (ISO 5459, ASME Y14.5): B is needed when
/// a tolerance's datum frame names it (a position from A|B, a runout from an A|B frame, an
/// added requirement citing B), or a tertiary C is given. A tolerance on the shoulder itself
/// (its perpendicularity or axial runout to A) refers to A only, and a length measured from
/// the shoulder is a dimension origin, not a datum reference: neither needs B. `qs` are the
/// questions asked with B proposed, so the answers decide it each time: an answer that comes
/// to cite B brings B back. Only a planar default B, in position mode, with no datum B given
/// (an empty one is none) and none in the file; in ± mode the datums are where the part is
/// measured from.
pub(crate) fn shoulder_uncited(
    ctx: &Ctx<'_>,
    answers: &Map<String, Value>,
    qs: &[Question],
) -> Result<bool> {
    // A B given empty (removed, or a settled default) is no B: its suggestion still follows
    // the rule, so the default shown agrees with the plan.
    if !(ctx.in_file.is_empty() || seat_only_file(ctx, answers)?)
        || answers.get("datum.B").is_some_and(py::truthy)
        || answers.get("datum.C").is_some_and(py::truthy)
        || py::is_str(
            super::answer(answers, qs, "part.locating"),
            super::LOCATING[1],
        )
        || turned_seat(ctx, answers)?.is_none()
    {
        return Ok(false);
    }
    let b: Vec<i64> = qs
        .iter()
        .find(|q| q.id == "datum.B")
        .and_then(|q| q.default.as_ref())
        .and_then(Value::as_array)
        .map(|ids| ids.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default();
    if b.is_empty() || classify(&b, &ctx.faces)? != Some(DatumKind::Plane) {
        return Ok(false);
    }
    if crate::extras::cited(answers)?.contains("B") {
        return Ok(false);
    }
    let cites = qs.iter().any(|q| {
        q.frame
            .as_deref()
            .is_some_and(|f| f.split('|').any(|x| x == "B"))
            && super::answer(answers, qs, &q.id)
                .is_some_and(|v| py::truthy(v) && !py::is_str(Some(v), NONE))
    });
    Ok(!cites)
}

/// Datum B's basis while a turned part's shoulder is cited by nothing ([`shoulder_uncited`]):
/// it is asked empty. That suggestion is not an answer: taking the defaults does not store it
/// (`rules::with_defaults`), so B comes back once something cites the shoulder, while a B the
/// person empties stays none.
pub(crate) const UNCITED_SHOULDER: &str = "No tolerance refers to a shoulder datum: a datum is \
     identified only where a tolerance is measured from it. B is proposed once one is.";

/// `_datum_questions`: the letters in `propose`, A to C with their defaults (a letter beyond C
/// asked empty); any letter the person has given or removed, always. A file with datums has its
/// frame: only the letters it lacks are asked, and none is proposed. With `uncited_shoulder`
/// ([`shoulder_uncited`]) B is asked empty.
pub(crate) fn datum_questions(
    ctx: &Ctx<'_>,
    answers: &Map<String, Value>,
    propose: &str,
    uncited_shoulder: bool,
) -> Result<Vec<Question>> {
    let by_dimensions = py::is_str(answers.get("part.locating"), super::LOCATING[1]);
    let why = if by_dimensions {
        "Datums: the part is measured from these faces or axes. Choose one face, several \
         coplanar faces, or a hole or boss (its axis); leave empty to remove a datum."
    } else {
        "Datums fix the part for measurement; tolerances refer to them. A datum is one \
         face, several coplanar faces, or a hole or boss (its axis)."
    };
    let turned = turned_seat(ctx, answers)?.is_some();
    let mut basis_a = if turned {
        "The axis of the plain turned seat with the greatest total cylindrical area; \
         diameter breaks ties. Threads and knurls are excluded from locating seats."
    } else {
        "The largest flat face: usually what the part sits on or is clamped by."
    }
    .to_string();
    let basis_b = if turned {
        "The locating face perpendicular to A: assembly contact first, otherwise the largest \
         area, excluding recess walls unless the only perpendicular face."
    } else {
        "The largest flat face square to A."
    };
    let basis_c = "The largest flat face square to A and B.";
    let (mut source_a, source_b): (&'static Rule, &'static Rule) = if turned {
        (&sources::DATUM_A_TURNED, &sources::DATUM_B_TURNED)
    } else {
        (&sources::DATUM_A_PRISMATIC, &sources::DATUM_B_PRISMATIC)
    };
    // Which letters have a default, and what it is.
    let mut defaults: Vec<(char, Vec<i64>)> = Vec::new();
    let mut resting = String::new();
    // A turned part whose file states only A, on its seat axis (as Specify writes one whose
    // shoulder nothing cited), is still offered the shoulder as B once something cites it: never
    // on a face the file's A is on. A file whose A is anything else proposes no letter.
    let seat_only = seat_only_file(ctx, answers)?;
    // The datums a default must keep clear of: those given, and the file's own.
    let mut held = answers.clone();
    for (letter, faces) in &ctx.in_file {
        held.entry(format!("datum.{letter}"))
            .or_insert_with(|| Value::from(faces.clone()));
    }
    // A secondary or tertiary default never lands on the faces of an added requirement that
    // cites it: that letter is asked empty, saying why, and the requirement waits for the person
    // to choose it.
    let mut on_toleranced: Vec<(char, String)> = Vec::new();
    if !propose.is_empty() && (ctx.in_file.is_empty() || seat_only) {
        let (a, b, c) = &respecting_given(ctx, &held, ctx.default_datums_with(answers)?)?;
        for (x, d) in [('A', a), ('B', b), ('C', c)] {
            if propose.contains(x) && (ctx.in_file.is_empty() || x == 'B') {
                let mut d = if x == 'B' && uncited_shoulder {
                    Vec::new()
                } else {
                    d.clone()
                };
                // Not the primary: A asked empty would take every frame with it; a requirement
                // on A's own face is warned as measured from itself (problems: circular).
                if x != 'A'
                    && let Some(key) = toleranced_by(answers, x, &d)
                {
                    on_toleranced.push((x, key));
                    d = Vec::new();
                }
                defaults.push((x, d));
            }
        }
        let mut contact = None;
        for &i in a {
            let face = ctx.faces.at(i)?;
            if py::truthy_opt(face.contact.as_ref()) {
                contact = face.contact.as_ref();
                break;
            }
        }
        if let Some(contact) = contact.filter(|_| !turned) {
            let part = contact
                .get("part")
                .ok_or_else(|| Error::Invalid("a face's 'contact' has no 'part'".to_string()))?;
            resting = format!(
                "it is where the part meets {}: what locates it there",
                py::str_of(part)
            );
            basis_a = py::sentence(&resting);
            source_a = &sources::DATUM_A_CONTACT;
        }
        for x in propose.chars() {
            if !"ABC".contains(x) && !defaults.iter().any(|(y, _)| *y == x) {
                defaults.push((x, Vec::new()));
            }
        }
    }
    let mut out = Vec::new();
    for letter in LETTERS {
        let known = defaults.iter().find(|(x, _)| *x == letter);
        let given = answers.contains_key(&format!("datum.{letter}"));
        if ctx.file_datum(letter).is_some()
            || (!given && (known.is_none() || after_none(ctx, answers, letter)))
        {
            continue;
        }
        let default = known.map(|(_, d)| d.clone()).unwrap_or_default();
        let prompt = if by_dimensions {
            format!(
                "Datums: where is the part measured from? Choose datum {letter}{} (empty for none)",
                if letter == 'A' { " (primary)" } else { "" }
            )
        } else if letter == 'A' {
            "Which face(s), hole or boss is datum A (primary)?".to_string()
        } else {
            format!("Which face(s), hole or boss is datum {letter}? (empty for none)")
        };
        let (basis, source) = match letter {
            // Removed by the person: nothing is measured from it because it is gone, which an
            // off-axis position would otherwise be.
            _ if on_toleranced.iter().any(|(x, _)| *x == letter) => {
                (toleranced_basis(letter), &sources::DATUM_NONE)
            }
            'B' if turned && answers.get("datum.B").is_some_and(|v| !py::truthy(v)) => (
                "Datum B was removed, so positions and other tolerances are measured from A \
                 alone. Choose a face to measure them from B again."
                    .to_string(),
                &sources::DATUM_NONE,
            ),
            'B' if uncited_shoulder => (UNCITED_SHOULDER.to_string(), &sources::DATUM_NONE),
            _ if default.is_empty() => (String::new(), &sources::DATUM_NONE),
            'A' => (basis_a.clone(), source_a),
            'B' => (basis_b.to_string(), source_b),
            'C' => (basis_c.to_string(), &sources::DATUM_C_PRISMATIC),
            _ => (String::new(), &sources::DATUM_NONE),
        };
        out.push(Question {
            default: Some(Value::from(default.clone())),
            why: if "ABC".contains(letter) {
                why.to_string()
            } else {
                "An extra datum, for features located from something other than A.".to_string()
            },
            basis,
            source: Some(source),
            mate: if letter == 'A' {
                resting.clone()
            } else {
                String::new()
            },
            ..Question::new(format!("datum.{letter}"), "faces", prompt, default)
        });
    }
    Ok(out)
}

/// Whether the file's only datum is A on a turned part's seat axis, its own default (as Specify
/// writes a part whose shoulder nothing cited): B may still be proposed for it.
fn seat_only_file(ctx: &Ctx<'_>, answers: &Map<String, Value>) -> Result<bool> {
    let Some(file_a) = ctx.file_datum('A') else {
        return Ok(false);
    };
    if ctx.in_file.len() != 1 || turned_seat(ctx, answers)?.is_none() {
        return Ok(false);
    }
    let (mut seat, _, _) = ctx.default_datums_with(answers)?;
    let mut file_a = file_a.to_vec();
    seat.sort_unstable();
    file_a.sort_unstable();
    Ok(!seat.is_empty() && seat == file_a)
}

/// The added requirement (its key) citing `letter` whose faces `faces` would take: a datum
/// cannot be the face toleranced from it.
pub(crate) fn toleranced_by(
    answers: &Map<String, Value>,
    letter: char,
    faces: &[i64],
) -> Option<String> {
    if faces.is_empty() {
        return None;
    }
    crate::extras::given(answers)
        .into_iter()
        .find_map(|(key, extra)| {
            let cites = extra
                .get("datums")
                .and_then(Value::as_array)
                .is_some_and(|ds| ds.iter().any(|d| d.as_str() == Some(&letter.to_string())));
            let on = extra
                .get("faces")
                .and_then(Value::as_array)
                .is_some_and(|fs| {
                    fs.iter()
                        .filter_map(Value::as_i64)
                        .any(|f| faces.contains(&f))
                });
            (cites && on).then(|| key.clone())
        })
}

/// The marker in the basis of a datum asked empty because its default face is the face an
/// added requirement citing it tolerances.
pub(crate) const TOLERANCED_FACE: &str = "default face is the face being toleranced";

fn toleranced_basis(letter: char) -> String {
    format!(
        "Datum {letter}'s {TOLERANCED_FACE} by a requirement measured from it, and a datum cannot \
         be the face toleranced from it. Choose datum {letter}."
    )
}

/// A datum asked empty as a suggestion, not a choice (nothing cites the shoulder; its default
/// is the face being toleranced): taking the defaults or accepting it stores nothing, so the
/// letter stays free to be proposed or chosen.
pub(crate) fn unstored_suggestion(q: &Question) -> bool {
    q.id.starts_with("datum.")
        && q.default
            .as_ref()
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty)
        && (q.basis == UNCITED_SHOULDER || q.basis.contains(TOLERANCED_FACE))
}

/// Whether an earlier datum the file lacks was decided none (#217): a datum without the one
/// before it makes no sense, so C is not proposed once B is none, nor B once A is. A letter
/// the person has given stays asked, so its answer is still shown and can be removed.
fn after_none(ctx: &Ctx<'_>, answers: &Map<String, Value>, letter: char) -> bool {
    LETTERS.iter().take_while(|&&l| l != letter).any(|&l| {
        ctx.file_datum(l).is_none()
            && answers
                .get(&format!("datum.{l}"))
                .is_some_and(|v| !py::truthy(v))
    })
}

/// `_datums`: each datum in letter order, the file's own first (one whose faces cannot be read
/// cannot be cited), then those the answers (or the questions' defaults) choose.
pub(crate) fn chosen_datums(
    ctx: &Ctx<'_>,
    answers: &Map<String, Value>,
    qs: &[Question],
) -> Result<Datums> {
    let mut out = Vec::new();
    for letter in LETTERS {
        if let Some(ids) = ctx.file_datum(letter) {
            if !ids.is_empty() {
                for &i in ids {
                    if !ctx.faces.contains(i) {
                        // Python's KeyError: the file's datum names a face the part lacks.
                        return invalid(format!(
                            "the file's datum {letter} is on face {i}, which the part does not have"
                        ));
                    }
                }
                // A datum whose faces form neither a plane nor an axis is not citable, unless
                // the file states its plane (a datum set up by targets on several faces).
                if let Some(kind) = classify(ids, &ctx.faces)? {
                    out.push((
                        letter,
                        Datum {
                            faces: ids.to_vec(),
                            kind,
                            existing: true,
                            normal: None,
                        },
                    ));
                } else if let Some(normal) = ctx.file_plane_normal(letter, ids) {
                    out.push((
                        letter,
                        Datum {
                            faces: ids.to_vec(),
                            kind: DatumKind::Plane,
                            existing: true,
                            normal: Some(normal),
                        },
                    ));
                }
            }
            continue;
        }
        let qid = format!("datum.{letter}");
        let Some(chosen) = super::answer(answers, qs, &qid) else {
            continue;
        };
        if !py::truthy(chosen) {
            continue;
        }
        let Some(items) = py::iter_of(chosen) else {
            // Python's TypeError: a number is not a list of faces.
            return invalid(format!(
                "datum {letter}: {} is not a list of faces",
                py::repr(chosen)
            ));
        };
        let mut ids = Vec::with_capacity(items.len());
        for item in &items {
            let id = py::int_of(item)
                .map_err(|e| Error::Invalid(format!("datum {letter}: {}", e.message())))?;
            if !ctx.faces.contains(id) {
                return invalid(format!(
                    "datum {letter}: face {} does not exist",
                    py::str_of(item)
                ));
            }
            ids.push(id);
        }
        // The file's datum stated by its plane, given on its faces (the feature table's plan).
        if let Some(normal) = ctx.file_plane_normal(letter, &ids) {
            ids.sort_unstable();
            out.push((
                letter,
                Datum {
                    faces: ids,
                    kind: DatumKind::Plane,
                    existing: false,
                    normal: Some(normal),
                },
            ));
            continue;
        }
        let kind = kind_of(&ids, &items, &ctx.faces).map_err(|e| match e {
            Error::Invalid(m) => Error::Invalid(format!("datum {letter}: {m}")),
            other => other,
        })?;
        ids.sort_unstable();
        out.push((
            letter,
            Datum {
                faces: ids,
                kind,
                existing: false,
                normal: None,
            },
        ));
    }
    Ok(Datums(out))
}

/// The selected planar measurement origins, in datum precedence order. Removed datums
/// contribute no origin; cylindrical datums are axes, not substitute edge planes.
pub(crate) fn planes(datums: &Datums) -> Vec<Vec<i64>> {
    datums
        .iter()
        .filter(|(_, d)| d.kind == DatumKind::Plane)
        .map(|(_, d)| d.faces.clone())
        .collect()
}

/// The tolerance that relates datum B or C to the datums before it (`_datum_control`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control {
    /// `perpendicularity` or `position`.
    pub kind: &'static str,
    pub datums: Vec<&'static str>,
    pub diametral: bool,
}

/// `_datum_control`: a tertiary hole is located from A|B; otherwise the feature is held square
/// to the earlier datums it is square to. None when there is no characteristic for the
/// geometry (a feature parallel to A would need parallelism).
pub fn datum_control(letter: char, datums: &Datums, faces: &Faces) -> Result<Option<Control>> {
    if !"BC".contains(letter) || !datums.contains(letter) || !datums.contains('A') {
        return Ok(None);
    }
    if letter == 'C' && !datums.contains('B') {
        return Ok(None);
    }
    // The entry checks datums.contains(letter), and datums is not mutated.
    let datum = datums.get(letter).expect("checked above");
    let axis = datum.kind == DatumKind::Axis;
    if letter == 'C' && axis {
        return Ok(Some(Control {
            kind: "position",
            datums: vec!["A", "B"],
            diametral: true,
        }));
    }
    let candidates: &[(char, &'static str)] = if letter == 'B' {
        &[('A', "A")]
    } else {
        &[('A', "A"), ('B', "B")]
    };
    let mut refs = Vec::new();
    for &(r, name) in candidates {
        // A is checked at entry; the C branch also checks B before selecting candidates.
        let other = datums.get(r).expect("checked above");
        if square(datum, other, faces)? {
            refs.push(name);
        }
    }
    if refs.first() != Some(&"A") {
        return Ok(None);
    }
    Ok(Some(Control {
        kind: "perpendicularity",
        datums: refs,
        diametral: axis,
    }))
}

/// `_square`: planes by their normals; an axis to a plane when it runs along the normal.
fn square(feature: &Datum, datum: &Datum, faces: &Faces) -> Result<bool> {
    let first = |d: &Datum| -> Result<[f64; 3]> {
        if let Some(normal) = d.normal {
            return Ok(normal);
        }
        let Some(&i) = d.faces.first() else {
            return invalid("a datum needs at least one face");
        };
        direction(faces.at(i)?)
    };
    let (u, v) = (first(feature)?, first(datum)?);
    Ok(if feature.kind == datum.kind {
        measure::perpendicular(u, v)
    } else {
        measure::parallel(u, v)
    })
}

/// `_datum_control_questions`: how well each datum feature must be made (flatness of A, the
/// control of B and C); not asked of a datum the file already tolerances.
pub(crate) fn datum_control_questions(ctx: &Ctx<'_>, datums: &Datums) -> Result<Vec<Question>> {
    let zones = || {
        [NONE, "0.01", "0.02", "0.05", "0.1"]
            .map(String::from)
            .to_vec()
    };
    let mut out = Vec::new();
    if let Some(a) = datums.get('A')
        && a.kind == DatumKind::Plane
        && !a.faces.iter().any(|i| ctx.toleranced.contains(i))
    {
        out.push(Question {
            default: Some(Value::from(NONE)),
            options: zones(),
            characteristic: Some(Characteristic::Flatness),
            source: Some(&sources::DATUM_CONTROL_NONE),
            why: "Datum A is usually the face the part is clamped or mounted on.".to_string(),
            ..Question::new(
                "datum.A.flatness".to_string(),
                "choice",
                "Flatness required on datum A?".to_string(),
                a.faces.clone(),
            )
        });
    }
    for letter in ['B', 'C'] {
        let Some(control) = datum_control(letter, datums, &ctx.faces)? else {
            continue;
        };
        // datum_control returned Some only after checking this datum exists; datums is immutable.
        let datum = datums.get(letter).expect("a control has its datum");
        if datum.faces.iter().any(|i| ctx.toleranced.contains(i)) {
            continue;
        }
        let prompt = format!(
            "{} {}required on datum {letter}, relative to {}?",
            capitalize(control.kind),
            if control.diametral { "(Ø) " } else { "" },
            control.datums.join("|")
        );
        out.push(Question {
            default: Some(Value::from(NONE)),
            options: zones(),
            characteristic: Some(if control.kind == "position" {
                Characteristic::Position
            } else {
                Characteristic::Perpendicularity
            }),
            source: Some(&sources::DATUM_CONTROL_NONE),
            why: "Orients (and for a tertiary hole, locates) the datum feature, so the frame it \
                  builds is repeatable."
                .to_string(),
            ..Question::new(
                format!("datum.{letter}.control"),
                "choice",
                prompt,
                datum.faces.clone(),
            )
        });
    }
    Ok(out)
}

/// Python's `str.capitalize` of an ASCII word.
fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => format!(
            "{}{}",
            first.to_ascii_uppercase(),
            chars.as_str().to_ascii_lowercase()
        ),
        None => String::new(),
    }
}

/// `_frames`: the frames to offer, the primary frame then each extra datum in A's place; none
/// without A (a position needs a primary datum).
pub(crate) fn frames(letters: &[char]) -> Vec<String> {
    if !letters.contains(&'A') {
        return Vec::new();
    }
    let primary: Vec<char> = letters
        .iter()
        .copied()
        .filter(|x| "ABC".contains(*x))
        .collect();
    let join = |xs: &[char]| xs.iter().map(char::to_string).collect::<Vec<_>>().join("|");
    let mut out = vec![join(&primary)];
    for &x in letters {
        if EXTRA_DATUMS.contains(x) {
            let mut frame = vec![x];
            frame.extend_from_slice(&primary[1..]);
            out.push(join(&frame));
        }
    }
    out
}

/// `_datum_of`: the axis datum `bores` form, if the hole was chosen as one.
pub(crate) fn datum_of(bores: &[i64], datums: &Datums) -> Option<char> {
    if bores.is_empty() {
        return None;
    }
    datums
        .iter()
        .find(|(_, d)| d.kind == DatumKind::Axis && bores.iter().all(|i| d.faces.contains(i)))
        .map(|(x, _)| *x)
}

/// `_hole_frames`: the frames a hole can be positioned from. A datum hole whose control
/// locates or orients it gets none; one without a control keeps its position, from the frames
/// with its own letter taken out.
pub(crate) fn hole_frames(
    bores: &[i64],
    datums: &Datums,
    controls: &[char],
    frames: &[String],
) -> Vec<String> {
    let Some(letter) = datum_of(bores, datums) else {
        return frames.to_vec();
    };
    if controls.contains(&letter) {
        return Vec::new();
    }
    let own = letter.to_string();
    let mut out: Vec<String> = Vec::new();
    for frame in frames {
        let kept: Vec<&str> = frame.split('|').filter(|x| *x != own).collect();
        let kept = kept.join("|");
        if !kept.is_empty() && !out.contains(&kept) {
            out.push(kept);
        }
    }
    out
}
