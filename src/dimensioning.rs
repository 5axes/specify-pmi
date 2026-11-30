//! Boundary to quiddity's shared requirement planner (#75). Shared rules select
//! holes, patterns and plane levels; this adapter reconciles intent, existing
//! thread carriers, physical PMI supports and retained later-slice dimensions.
//!
//! Analyses carry the typed recognition input so rules can plan without reopening geometry.
//! Older snapshots are upgraded at the writer boundary using the loaded part. Legacy rows
//! survive only for explicitly deferred owners (including round Cartesian envelopes).
mod contracts;
mod deferred;
mod filters;
mod lower;
mod positioned;
mod specified;
mod stated;
mod upgrade;

pub(crate) use stated::stated;
pub(crate) use upgrade::upgrade;

use std::collections::{BTreeMap, BTreeSet};

use quiddity::dimensioning::{
    self as shared, Datum, Input, Kind, Policy, Required, Support, Tolerance,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::rules::Intent;

// quiddity's hole/enlargement depths are published to 0.01 mm. Ownership and
// reference checks must account for that quantisation, not invent a new floor.
pub(crate) const DEPTH_NEAR: f64 = 0.0051;

pub(crate) fn is_straight_depth(kind: &Kind) -> bool {
    matches!(kind, Kind::Size { kind: shared::SizeKind::Length, role, .. }
        if role.ends_with(".depth"))
}

/// A depth's endpoints can be planes or points. Its plan records the holes
/// being measured, even when neither endpoint is supported by a bore face.
pub(crate) fn depth_supports(pmi: &haecceity::pmi::PartPmi) -> BTreeMap<usize, BTreeSet<usize>> {
    use haecceity::pmi::{AttributeValue, NoteOwner};

    let mut depths = BTreeMap::<usize, BTreeSet<usize>>::new();
    for attribute in &pmi.attributes {
        let Some(NoteOwner::Dimension(id)) = attribute.on else {
            continue;
        };
        if attribute.name != "specify dimension plan" {
            continue;
        }
        let Some(Planned {
            required, supports, ..
        }) = attribute.items.iter().find_map(|(key, value)| match value {
            AttributeValue::Text(text) if key == "requirement" => serde_json::from_str(text).ok(),
            _ => None,
        })
        else {
            continue;
        };
        if is_straight_depth(&required.kind) {
            depths.entry(id.0).or_default().extend(
                supports
                    .into_iter()
                    .filter(|s| required.covers.contains(&s.feature))
                    .flat_map(|s| s.faces),
            );
        }
    }
    depths
}

pub(crate) fn input(part: &haecceity::Part) -> Result<Input, String> {
    Input::from_recognition(part, vec![], Policy::default())
}

/// Tell the planner which holes are threaded (`Input::threaded`): each hole whose faces an
/// internal thread's faces overlap (a thread requirement's, or a thread callout the file
/// states). quiddity then states a threaded blind hole's bore depth as its drilling depth
/// (`Hole::drill`).
pub(crate) fn mark_threaded(input: &mut Input, threads: impl IntoIterator<Item = Vec<usize>>) {
    for faces in threads {
        for h in &input.holes {
            if overlaps(&faces, &h.support.faces) && !input.threaded.contains(&h.support.feature) {
                input.threaded.push(h.support.feature.clone());
            }
        }
    }
}

/// The faces of each internal thread among `rows`: thread requirements (`kind` thread, not
/// external) and the file's internal thread callouts as stated rows (`existing`).
pub(crate) fn internal_threads<'r>(
    rows: impl IntoIterator<Item = &'r Map<String, Value>>,
) -> impl Iterator<Item = Vec<usize>> {
    rows.into_iter()
        .filter(|r| {
            let text = |k| r.get(k).and_then(Value::as_str);
            (text("kind") == Some("thread") && text("side") != Some("external"))
                || (text("kind") == Some("note") && text("type") == Some("internal thread"))
        })
        .map(|r| ids(r, "faces"))
}

/// The faces of each internal thread the file's PMI states.
pub(crate) fn file_threads(p: &haecceity::pmi::PartPmi) -> impl Iterator<Item = Vec<usize>> {
    p.threads
        .iter()
        .filter(|t| t.side == haecceity::pmi::ThreadSide::Internal)
        .map(|t| crate::existing::faces_of(p, &[t.feature]))
}

/// quiddity's reason for no planner frame when a face's area cannot be computed (the solid's
/// volume needs every face).
const UNMEASURED_FRAME: &str = "dimensioning frame: unmeasured-face";

/// Whether `reason` (an [`input`] error) is only that.
pub(crate) fn is_unmeasured_frame(reason: &str) -> bool {
    reason == UNMEASURED_FRAME
}

/// What the report and the review say when dimensions are not planned for that reason.
pub(crate) fn unplanned_note(loaded: &crate::part::LoadedPart) -> String {
    unplanned_text(&crate::features::unmeasured_faces(loaded))
}

/// [`unplanned_note`] for the unmeasured `faces`.
pub(crate) fn unplanned_text(faces: &[usize]) -> String {
    let faces: Vec<String> = faces.iter().map(usize::to_string).collect();
    format!(
        "dimensions not planned: the part frame needs every face's area (face {} cannot be \
         measured)",
        faces.join(", ")
    )
}

/// The [`unplanned_note`] of an analysis whose dimensions are not planned because a face
/// cannot be measured; None where they are planned, or not planned for another reason.
pub(crate) fn unplanned_in(analysis: &Map<String, Value>) -> Option<String> {
    let reason = analysis.get("dimensioning")?.get("reason")?.as_str()?;
    if !is_unmeasured_frame(reason) {
        return None;
    }
    let faces: Vec<usize> = analysis
        .get("unmeasured_faces")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|f| f["face"].as_u64().and_then(|n| usize::try_from(n).ok()))
        .collect();
    Some(unplanned_text(&faces))
}

fn ids(r: &Map<String, Value>, key: &str) -> Vec<usize> {
    r.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_u64().and_then(|n| usize::try_from(n).ok()))
        .collect()
}
fn overlaps(a: &[usize], b: &[usize]) -> bool {
    a.iter().any(|i| b.contains(i))
}
fn on_holes(input: &Input, faces: &[usize]) -> bool {
    input
        .holes
        .iter()
        .any(|h| overlaps(faces, &h.support.faces))
}

fn contract(r: &Map<String, Value>) -> Tolerance {
    if r.get("basic") == Some(&json!(true)) {
        Tolerance::Basic
    } else if r.get("general") == Some(&json!(true)) {
        Tolerance::General
    } else {
        let mut fields = vec![
            r.get("fit"),
            r.get("upper"),
            r.get("lower"),
            r.get("stored_tolerance"),
        ];
        if r.contains_key("limits") {
            fields.push(r.get("limits"));
        }
        Tolerance::Explicit(json!(fields).to_string())
    }
}
// A position frame defines its pattern geometry with Basic dimensions, even
// when an axial datum supplies no Cartesian plane-location witness.
fn location_contract(row: &Map<String, Value>) -> Map<String, Value> {
    if row.get("kind").and_then(Value::as_str) != Some("position") {
        return row.clone();
    }
    json!({"kind":"location", "feature":row.get("feature"),
        "faces":row.get("faces"), "question":row.get("question"), "basic":true})
    .as_object()
    .unwrap()
    .clone()
}

fn support(input: &Input, faces: &[usize], groups: &[Support]) -> Option<Support> {
    input
        .holes
        .iter()
        .map(|h| &h.support)
        .chain(input.planes.iter().map(|p| &p.support))
        .chain(input.inclined.iter().map(|p| &p.support))
        .find(|s| !faces.is_empty() && faces.iter().all(|i| s.faces.contains(i)))
        .or_else(|| {
            // A step shoulder at one station (CTC-04's 394 with 400 at x 130): its face spans
            // several stations, so only the station's exact faces, as the writer writes them.
            let mut sorted = faces.to_vec();
            sorted.sort_unstable();
            input
                .steps
                .shoulders
                .iter()
                .map(|p| &p.support)
                .find(|s| !sorted.is_empty() && s.faces == sorted)
        })
        .cloned()
        .or_else(|| {
            let members: BTreeSet<_> = input
                .holes
                .iter()
                .filter(|h| overlaps(faces, &h.support.faces))
                .map(|h| h.support.feature.as_str())
                .collect();
            let pattern = input.patterns.iter().find(|p| {
                !members.is_empty()
                    && p.members
                        .iter()
                        .map(String::as_str)
                        .collect::<BTreeSet<_>>()
                        == members
            })?;
            groups.iter().find(|s| s.feature == pattern.id()).cloned()
        })
}

/// The supports a stated side lies on: the one support that holds all its faces, else the
/// planner's planes that together hold exactly those faces (a file location to a group of
/// faces quiddity keeps as separate planes, CTC-04's 381 to 423, 429 and 517). Empty when
/// neither.
fn sides(input: &Input, faces: &[usize], groups: &[Support]) -> Vec<Support> {
    if let Some(s) = support(input, faces, groups) {
        return vec![s];
    }
    let mut parts: Vec<Support> = Vec::new();
    for s in input.planes.iter().map(|p| &p.support) {
        if !s.faces.is_empty() && s.faces.iter().all(|f| faces.contains(f)) && !parts.contains(s) {
            parts.push(s.clone());
        }
    }
    let covered = faces
        .iter()
        .all(|f| parts.iter().any(|s| s.faces.contains(f)));
    if parts.len() > 1 && covered {
        parts
    } else {
        Vec::new()
    }
}

/// A stated location from `from` to `to`, named as the planner names its own
/// (`dim:<from>/to/<to>/<axis or normal>`), along the direction the planner's rule gives
/// (`Input::location_direction`); `None` when it gives none.
fn location(
    input: &Input,
    from: Support,
    to: Support,
    nominal: f64,
    tolerance: Tolerance,
) -> Option<Required> {
    let direction = input.location_direction(&from, &to)?;
    let label = (0..3)
        .find(|&k| direction == shared::axis_direction(k))
        .map_or_else(|| "normal".to_owned(), |k| k.to_string());
    let mut required = Required::new(
        format!("dim:{}/to/{}/{label}", from.feature, to.feature),
        Kind::Location {
            from,
            to: to.clone(),
            direction,
        },
        nominal,
        1,
        tolerance,
    );
    required.covers = vec![to.feature];
    Some(required)
}

/// Complete lowering information travels with a row, including support coordinates and the
/// planner's count, pattern role, reference proof and covers. Arena indices never cross JSON.
///
/// Shape (stage 3): `required` is quiddity's [`Required`] as planned (a location's
/// `Kind::Location { from, to, direction }`, a unit direction; older text with an integer
/// `axis` still reads; a depth's `start`); `supports` are every support its features and groups
/// name; `groups` its pattern, `multiple[...]` and `coincident:<id>` members; `frame` the part
/// frame; `witnesses` the aligned real members of a projected pitch. A depth's stage and ends
/// are not copied here: they are the planned hole's (`Input::holes[].stage/ends`, a detail's
/// `Size::stage/ends`, a feature size's), looked up by `required`'s feature and role.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Planned {
    pub required: Required,
    pub supports: Vec<Support>,
    pub groups: BTreeMap<String, Vec<String>>,
    pub frame: quiddity::frames::PartFrame,
    /// Aligned pitch witnesses Specify chose before quiddity aligned them itself (joint list
    /// 1.2); never set now, read from older rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub witnesses: Option<[Support; 2]>,
}

/// Lower the shared slice-one requirements, accounting for existing carriers and
/// reporting quantities that cannot be reconciled. The answers become the planner's input:
/// answered hole locations are location contracts (`Input::contracts`), positioned holes
/// `Input::positioned`, and other answered or stored sizes and locations are specified
/// requirements, which win over generated General ones (`Input::specified`). One plan is then
/// lowered. Explicit face-picked dimensions remain authorities.
pub(crate) fn apply(
    mut input: Input,
    intent: &mut Intent,
    feature_table: bool,
) -> Result<(), String> {
    mark_threaded(&mut input, internal_threads(&intent.requirements));
    let frame = input.frame;
    input.datums = intent
        .datums
        .iter()
        .filter_map(|r| {
            let label: String = r.get("letter")?.as_str()?.into();
            let faces = ids(r, "faces");
            // A datum the file states by its plane (haecceity's simulated datum of its
            // targets), given in part coordinates: measured in the planning frame, as
            // `Input::from_recognition` measures a stated plane.
            let point = |key: &str| -> Option<[f64; 3]> {
                let v = r.get("plane")?.get(key)?.as_array()?;
                match v.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>()?[..] {
                    [x, y, z] => Some([x, y, z]),
                    _ => None,
                }
            };
            Some(match (point("point"), point("normal")) {
                (Some(at), Some(normal)) => {
                    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
                    let local = [frame.x, frame.y, frame.z].map(|axis| dot(normal, axis));
                    let mut d = Datum::with_plane(label, faces, frame.to_local(at), local);
                    if let Some(p) = &mut d.plane {
                        p.body = r
                            .get("plane")
                            .and_then(|p| p.get("body"))
                            .and_then(Value::as_u64)
                            .and_then(|b| usize::try_from(b).ok());
                    }
                    d
                }
                _ => Datum::new(label, faces),
            })
        })
        .collect();
    // Owned, so the stages below can take the intent mutably.
    let general = intent
        .part
        .get("general_tolerance")
        .and_then(Value::as_str)
        .map(str::to_owned);
    input.policy.general_tolerance = general.is_some();
    input.specified.clear();
    let mut authorities = BTreeMap::new();

    // The hole grammar alone: the group a stated size answers (its planner identity and
    // count), and the pattern origins a stated location may name.
    let mut holes = input.clone();
    holes.steps = Default::default();
    holes.cartesian_envelope = false;
    let (hole_requirements, _) = shared::plan(&holes);
    // Resolve an already-stated pattern origin through the shared planner, including
    // origins that its all-General pass conveyed through a coincident neighbouring hole.
    let group_supports = shared::pattern_origins(&holes);
    let answered = contracts::contracts(&input, intent);
    input.contracts = answered.iter().map(|a| a.contract.clone()).collect();
    if feature_table {
        input.positioned = positioned::positioned(&input, &intent.requirements);
    }
    // A step level's shoulder (a `plane:` support the planner locates itself) does not defer
    // a row on its plane: a stated location there joins its stations for the planner (rc.3
    // conveys a planned interval a stated chain already joins, e.g. FTC-09's 0.14 in, 88 to 90).
    let mut without_levels = input.clone();
    without_levels
        .steps
        .shoulders
        .retain(|p| !p.support.feature.starts_with("plane:"));
    // Sizes stated to the planner only to retire its General size there; not written from
    // the plan (the answer row, or the thread or knurl, states them).
    let mut told = BTreeSet::new();
    let undirected = specified::specified_rows(
        &mut input,
        intent,
        &without_levels,
        &hole_requirements,
        &group_supports,
        &mut authorities,
        &mut told,
    );
    let (retained, kept) = specified::retained_rows(&mut input, intent, &without_levels);
    specified::carried_sizes(&mut input, intent, &mut told);
    let (mut required, _) = shared::plan(&input);
    required.retain(|r| !retained.contains(&r.id) && !told.contains(&r.id));
    // A contract's claims are written as the answer they come from.
    for r in &required {
        if r.id.starts_with("contract:")
            && let Some(row) = contracts::authority(&input, &answered, r)
        {
            authorities.insert(r.id.clone(), row);
        }
    }
    let tangentless = filters::tangentless_ends(&required);
    filters::drop_thread_drilling(&mut required, &input, intent);
    let mut unresolved = Vec::new();
    contracts::drop_general_conflicts(
        &mut required,
        &input,
        intent,
        &group_supports,
        &mut unresolved,
    );
    let (supports, groups) = lower::supports_and_groups(&input, &required, &group_supports);
    let old = intent.requirements.clone();
    let is_authority = |r: &Map<String, Value>| authorities.values().any(|a| a == r);
    // Answered hole locations are replaced by their contracts' claims.
    intent.requirements.retain(|r| {
        let kind = r.get("kind").and_then(Value::as_str).unwrap_or("");
        !matches!(kind, "size" | "location")
            || (!contracts::answered_location(r)
                && (deferred::deferred(&input, r) || !is_authority(r)))
    });
    let diameter_faces: BTreeSet<_> = required
        .iter()
        .filter(|r| matches!(&r.kind, Kind::Size { role, .. } if role == "bore.diameter"))
        .flat_map(|r| &r.covers)
        .filter_map(|id| input.holes.iter().find(|h| h.support.feature == *id))
        .flat_map(|h| h.support.faces.iter().copied())
        .collect();
    // A plane row on a planned step level stays only when retained above or when the plan
    // does not locate the plane it measures; otherwise the planner's own location replaces it, rather
    // than a second baseline to the same station.
    let planned_planes: BTreeSet<usize> = required
        .iter()
        .filter_map(|r| match &r.kind {
            Kind::Location { from, to, .. } => Some([from, to]),
            _ => None,
        })
        .flatten()
        .filter(|s| s.plane)
        .flat_map(|s| s.faces.iter().copied())
        .collect();
    intent.general.retain(|r| {
        deferred::deferred(&without_levels, r)
            || kept.contains(r)
            || (deferred::deferred(&input, r)
                && !ids(r, "faces").iter().any(|f| planned_planes.contains(f)))
            || (feature_table
                && r.get("kind").and_then(Value::as_str) == Some("size")
                && !ids(r, "faces").iter().any(|f| diameter_faces.contains(f)))
    });
    lower::lower(
        required,
        &input,
        intent,
        general.as_deref(),
        &authorities,
        &old,
        &groups,
        &supports,
        &mut unresolved,
    )?;
    intent.requirements.extend(unresolved);
    // A location to a tangent-less curved end is reported, not written and not asked: it leaves
    // the rows the interview offers or approves for the not-written list, with its reason.
    if !tangentless.is_empty() {
        let planned_id = |r: &Map<String, Value>| {
            r.get("planner")
                .and_then(|p| p["required"]["id"].as_str())
                .is_some_and(|id| tangentless.contains(id))
        };
        let mut dropped: Vec<_> = intent
            .requirements
            .extract_if(.., |r| planned_id(r))
            .chain(intent.general.extract_if(.., |r| planned_id(r)))
            .collect();
        for r in &mut dropped {
            r.insert("not_written_reason".into(), json!(filters::TANGENTLESS_END));
        }
        intent.general.extend(dropped);
    }
    // A stated location the planner gives no direction is reported, not written by guess.
    intent.requirements.retain(|r| !undirected.contains(r));
    intent.general.extend(undirected.into_iter().map(|mut r| {
        r.insert(
            "not_written_reason".into(),
            json!("the shared planner gives this location no direction (its ends are off one principal axis)"),
        );
        r
    }));
    Ok(())
}

/// Persistent metadata is text, so canonicalize insignificant floating-point frame noise
/// before it crosses native/WASM boundaries. Selection, IDs, roles and counts are unchanged.
pub(crate) fn metadata(planned: &Planned) -> Result<String, serde_json::Error> {
    fn canonical(value: &mut Value) {
        match value {
            Value::Number(n) if n.is_f64() => {
                if let Some(x) = n.as_f64() {
                    *value = json!(crate::rules::round(x, 9) + 0.0);
                }
            }
            Value::Array(a) => a.iter_mut().for_each(canonical),
            Value::Object(m) => m.values_mut().for_each(canonical),
            _ => {}
        }
    }
    let mut value = serde_json::to_value(planned)?;
    canonical(&mut value);
    serde_json::to_string(&value)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    /// A thread row on CTC-04's counterbored ⌀12 holes marks each of them threaded, so the plan
    /// states their drilling depth from the counterbore floor (20), not the depth from the face
    /// (40); a turned (external) thread marks nothing.
    #[test]
    fn a_thread_on_counterbored_holes_marks_them_threaded() {
        let Some(corpus) = ["QUIDDITY_CORPUS", "SPECIFY_CORPUS"]
            .iter()
            .find_map(std::env::var_os)
            .map(std::path::PathBuf::from)
        else {
            return;
        };
        let loaded =
            crate::part::load(&corpus.join("nist/nist_ctc_04_asme1_rd.stp"), None).unwrap();
        let mut input = super::input(&loaded.part).unwrap();
        let drilled: Vec<_> = input
            .holes
            .iter()
            .filter(|h| h.drill.is_some())
            .map(|h| (h.support.feature.clone(), h.support.faces.clone()))
            .collect();
        assert_eq!(drilled.len(), 4);
        let faces: Vec<usize> = drilled.iter().flat_map(|d| d.1.clone()).collect();
        let row = |side: &str| {
            json!({"kind": "thread", "side": side, "faces": faces})
                .as_object()
                .cloned()
                .unwrap()
        };
        let external = [row("external")];
        super::mark_threaded(&mut input, super::internal_threads(&external));
        assert!(input.threaded.is_empty());
        let internal = [row("internal")];
        super::mark_threaded(&mut input, super::internal_threads(&internal));
        for (id, _) in &drilled {
            assert!(input.threaded.contains(id), "{id}");
            let h = input
                .holes
                .iter()
                .find(|h| &h.support.feature == id)
                .unwrap();
            assert_eq!(
                (h.depth, input.bore_depth(h).map(|d| d.0)),
                (Some(40.), Some(20.))
            );
        }
        assert_eq!(input.threaded.len(), 4);
    }
}
