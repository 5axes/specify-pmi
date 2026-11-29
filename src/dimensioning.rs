//! Boundary to quiddity's shared requirement planner (#75). Shared rules select
//! holes, patterns and plane levels; this adapter reconciles intent, existing
//! thread carriers, physical PMI supports and retained later-slice dimensions.
//!
//! Analyses carry the typed recognition input so rules can plan without reopening geometry.
//! Older snapshots are upgraded at the writer boundary using the loaded part. Legacy rows
//! survive only for explicitly deferred owners (including round Cartesian envelopes).
mod baselines;
mod bores;
mod contracts;
mod deferred;
mod filters;
mod lower;
mod origins;
mod positioned;
mod specified;
mod stated;
mod supporting;
mod upgrade;

pub(crate) use stated::stated;
pub(crate) use supporting::general_plane_rows;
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

/// quiddity's reason for no planner frame when a face's area cannot be computed (the solid's
/// volume needs every face).
const UNMEASURED_FRAME: &str = "dimensioning frame: unmeasured-face";

/// Whether `reason` (an [`input`] error) is only that.
pub(crate) fn is_unmeasured_frame(reason: &str) -> bool {
    reason == UNMEASURED_FRAME
}

/// What the report and the review say when dimensions are not planned for that reason.
pub(crate) fn unplanned_note(loaded: &crate::part::LoadedPart) -> String {
    let faces: Vec<String> = crate::features::unmeasured_faces(loaded)
        .iter()
        .map(usize::to_string)
        .collect();
    format!(
        "dimensions not planned: the part frame needs every face's area (face {} cannot be \
         measured)",
        faces.join(", ")
    )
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
        .find(|s| !faces.is_empty() && faces.iter().all(|i| s.faces.contains(i)))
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

/// Complete lowering information travels with a row, including support coordinates and the
/// planner's count, pattern role, reference proof and covers. Arena indices never cross JSON.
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
/// reporting quantities that cannot be reconciled. Answered location *contracts*
/// apply to the pattern's own origin and pitch; old per-member basics are generated witnesses,
/// not independently authored dimensions. Explicit face-picked dimensions remain authorities.
pub(crate) fn apply(
    mut input: Input,
    intent: &mut Intent,
    feature_table: bool,
) -> Result<(), String> {
    input.datums = intent
        .datums
        .iter()
        .filter_map(|r| {
            Some(Datum::new(
                r.get("letter")?.as_str()?.into(),
                ids(r, "faces"),
            ))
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
    // A rounded legacy radius comparison may leave an answered bore faceless.
    // Reconcile it by stable recognition identity, preserving the answered contract.
    contracts::recover_faceless(&input, intent);
    let mut authorities = BTreeMap::new();

    // Ask the planner for hole grammar independently of plane consolidation so a Basic
    // hole origin cannot first disappear into an equal General plane interval.
    let mut holes = input.clone();
    holes.steps = Default::default();
    holes.cartesian_envelope = false;
    let (hole_requirements, _) = shared::plan(&holes);
    // Resolve an already-stated pattern origin through the shared planner, including
    // origins that its all-General pass conveyed through a coincident neighbouring hole.
    let group_supports = origins::pattern_origins(&input, &holes);
    let covered_locations =
        contracts::answered_contracts(&mut input, intent, &holes, &mut authorities);
    // A step level's shoulder (a `plane:` support the planner locates itself) does not defer
    // a row on its plane: a stated location there joins its stations for the planner (rc.3
    // conveys a planned interval a stated chain already joins, e.g. FTC-09's 0.14 in, 88 to 90).
    let mut without_levels = input.clone();
    without_levels
        .steps
        .shoulders
        .retain(|p| !p.support.feature.starts_with("plane:"));
    specified::specified_rows(
        &mut input,
        intent,
        &without_levels,
        &covered_locations,
        &hole_requirements,
        &group_supports,
        &mut authorities,
    );
    let (retained, kept) = specified::retained_rows(&mut input, intent, &without_levels);
    let (mut required, _) = shared::plan(&input);
    required.retain(|r| !retained.contains(&r.id));
    filters::drop_tangentless_ends(&mut required);
    filters::drop_thread_drilling(&mut required, &input, intent);
    let mut unresolved = Vec::new();
    deferred::drop_shoulder_stations(&mut required, &mut unresolved);
    deferred::drop_plane_mismatches(&mut required, &input, &mut unresolved);
    // An answered fit/location is never replaced by a General guess when the
    // principal-plane grammar cannot represent its support or complete group.
    if feature_table {
        positioned::retain_unpositioned_targets(&mut required, &input, &intent.requirements);
    }
    contracts::drop_general_conflicts(
        &mut required,
        &input,
        intent,
        &group_supports,
        &mut unresolved,
    );
    filters::drop_faceless_supports(&mut required);
    filters::drop_supplemental_depths(&mut required, &input, &authorities);
    intent.general.retain(|r| {
        !baselines::same_span(&input, &required, &group_supports, r)
            && !filters::hole_floor(&input, r)
    });

    baselines::reference_proofs(&input, intent, &authorities, &mut required);

    let (supports, groups) = lower::supports_and_groups(&input, &required, &group_supports);
    let old = intent.requirements.clone();
    let is_authority = |r: &Map<String, Value>| authorities.values().any(|a| a == r);
    intent.requirements.retain(|r| {
        let kind = r.get("kind").and_then(Value::as_str).unwrap_or("");
        !matches!(kind, "size" | "location")
            || deferred::deferred(&input, r)
            || (!contracts::generation_covered(&input, &covered_locations, r) && !is_authority(r))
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
