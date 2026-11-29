//! Answered location contracts stated to the planner (joint list 3.1). Which answers are
//! contracts, their tolerance and their datums are Specify's; the locations a contract states
//! are quiddity's (`Input::contracts`, claims `contract:<generated id>`).
use std::collections::{BTreeMap, BTreeSet};

use quiddity::dimensioning::{self as shared, Contract, Input, Kind, Required, Support, Tolerance};
use serde_json::{Map, Value, json};

use crate::rules::Intent;

use super::{contract, ids, location_contract, overlaps, support};

/// A rounded legacy radius comparison in the rules may leave an answered bore faceless: give it
/// its hole's faces back by stable recognition identity, so the answer is not lost. Goes with
/// quiddity's exact bore faces (`HoleRecord::bore_faces`, joint list 1.10).
pub(super) fn recover_faceless(input: &Input, intent: &mut Intent) {
    for row in &mut intent.requirements {
        if !ids(row, "faces").is_empty() {
            continue;
        }
        let Some(feature) = row.get("feature").and_then(Value::as_str) else {
            continue;
        };
        let recovered = input
            .holes
            .iter()
            .find(|h| h.support.feature.replacen("hole:", "holes:", 1) == feature)
            .map(|h| h.support.faces.clone())
            .or_else(|| {
                if !feature.starts_with("hole_patterns.") {
                    return None;
                }
                let named: BTreeSet<usize> = feature
                    .rsplit(':')
                    .next()?
                    .split('.')
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .ok()?;
                input.patterns.iter().find_map(|p| {
                    let faces: BTreeSet<_> = input
                        .holes
                        .iter()
                        .filter(|h| p.members.contains(&h.support.feature))
                        .flat_map(|h| h.support.faces.iter().copied())
                        .collect();
                    (faces == named && !faces.is_empty()).then(|| faces.into_iter().collect())
                })
            });
        if let Some(faces) = recovered {
            row.insert("faces".into(), json!(faces));
        }
    }
}

/// An answered hole location: a `hole.location` row (a contract, or an old snapshot's
/// per-member row) or a `hole.position` row's Basic locations.
pub(super) fn answered_location(r: &Map<String, Value>) -> bool {
    r.get("kind").and_then(Value::as_str) == Some("location")
        && r.get("question")
            .and_then(Value::as_str)
            .is_some_and(|q| q.starts_with("hole.position:") || q.starts_with("hole.location:"))
}

fn answered(r: &Map<String, Value>) -> bool {
    answered_location(r)
        || r.get("kind").and_then(Value::as_str) == Some("position")
            && r.get("question")
                .and_then(Value::as_str)
                .is_some_and(|q| q.starts_with("hole.position:"))
}

/// One contract and the answered rows it comes from (as location contracts, in intent order).
pub(super) struct Answered {
    pub contract: Contract,
    rows: Vec<Map<String, Value>>,
}

/// The contracts the answers make. A hole belongs to the first answer that names it; answers
/// with the same tolerance from the same datum planes make one contract.
pub(super) fn contracts(input: &Input, intent: &Intent) -> Vec<Answered> {
    // Plane datums only: a location measures from a datum plane, never a datum axis.
    let planes: Vec<(String, Vec<usize>)> = intent
        .datums
        .iter()
        .filter_map(|d| Some((d.get("letter")?.as_str()?.to_owned(), ids(d, "faces"))))
        .filter(|(_, faces)| {
            !faces.is_empty()
                && input
                    .planes
                    .iter()
                    .any(|p| faces.iter().all(|f| p.support.faces.contains(f)))
        })
        .collect();
    let answers: Vec<&Map<String, Value>> =
        intent.requirements.iter().filter(|r| answered(r)).collect();
    // The datum planes of each question: those a row names (a contract's `datums`, a
    // position's frame), or, for an old snapshot's per-member rows, those it measures from.
    let mut datums: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for r in &answers {
        let question = r.get("question").and_then(Value::as_str).unwrap_or("");
        let named: Vec<&str> = r
            .get("datums")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        // A position whose file already states its locations (a frame change in place)
        // locates from no datums.
        if r.get("locations_stated") == Some(&json!(true)) {
            datums.entry(question).or_default();
            continue;
        }
        let mut reference = ids(r, "reference");
        reference.sort_unstable();
        let entry = datums.entry(question).or_default();
        for (letter, faces) in &planes {
            let mut sorted = faces.clone();
            sorted.sort_unstable();
            if named.contains(&letter.as_str())
                || (answered_location(r) && !reference.is_empty() && reference == sorted)
            {
                entry.insert(letter.clone());
            }
        }
    }
    let mut out: BTreeMap<String, Answered> = BTreeMap::new();
    for h in &input.holes {
        let Some(r) = answers
            .iter()
            .find(|r| overlaps(&ids(r, "faces"), &h.support.faces))
        else {
            continue;
        };
        let answer = location_contract(r);
        let question = answer.get("question").and_then(Value::as_str).unwrap_or("");
        let labels: Vec<String> = datums
            .get(question)
            .into_iter()
            .flatten()
            .cloned()
            .collect();
        let tolerance = contract(&answer);
        let entry = out
            .entry(json!([tolerance, labels]).to_string())
            .or_insert_with(|| Answered {
                contract: Contract::new(vec![], tolerance, labels),
                rows: vec![],
            });
        entry.contract.members.push(h.support.feature.clone());
    }
    for a in out.values_mut() {
        let members: Vec<&[usize]> = input
            .holes
            .iter()
            .filter(|h| a.contract.members.contains(&h.support.feature))
            .map(|h| h.support.faces.as_slice())
            .collect();
        a.rows = answers
            .iter()
            .filter(|r| members.iter().any(|m| overlaps(&ids(r, "faces"), m)))
            .map(|r| location_contract(r))
            .collect();
    }
    out.into_values().collect()
}

/// The answered row a contract claim is written as, for one member hole: the first answer on
/// the claim's target hole, else the first answer on any hole it covers, named for that hole.
pub(super) fn authority(
    input: &Input,
    contracts: &[Answered],
    r: &Required,
) -> Option<Map<String, Value>> {
    let covered: Vec<&quiddity::dimensioning::Hole> = input
        .holes
        .iter()
        .filter(|h| r.covers.contains(&h.support.feature))
        .collect();
    let a = contracts.iter().find(|a| {
        covered
            .iter()
            .any(|h| a.contract.members.contains(&h.support.feature))
    })?;
    let target = match &r.kind {
        Kind::Location { to, .. } => covered.iter().find(|h| h.support.feature == to.feature),
        _ => None,
    };
    let (row, hole) = target
        .and_then(|h| {
            a.rows
                .iter()
                .find(|row| overlaps(&ids(row, "faces"), &h.support.faces))
                .map(|row| (row, *h))
        })
        .or_else(|| {
            a.rows.iter().find_map(|row| {
                let faces = ids(row, "faces");
                covered
                    .iter()
                    .find(|h| overlaps(&faces, &h.support.faces))
                    .map(|h| (row, *h))
            })
        })?;
    let mut row = row.clone();
    row.insert(
        "feature".into(),
        json!(hole.support.feature.replacen("hole:", "holes:", 1)),
    );
    Some(row)
}

/// Answers win over General where the planner cannot say so itself (D8 and a stated size on
/// part of a planned group): a General diameter on an answered hole, or a General location
/// of a hole a position or an answered location locates, is reported, not written.
pub(super) fn drop_general_conflicts(
    required: &mut Vec<Required>,
    input: &Input,
    intent: &Intent,
    group_supports: &[Support],
    unresolved: &mut Vec<Map<String, Value>>,
) {
    required.retain(|r| {
        if r.tolerance != Tolerance::General { return true; }
        let requested = match &r.kind {
            Kind::Size { role,.. } if role == "bore.diameter" => "size",
            Kind::Location { to,.. } if !to.plane => "location",
            _ => return true,
        };
        // A location contract's own lines are the planner's (`covered_by_contracts`).
        let conflict = intent.requirements.iter().filter(|row| !answered_location(row)).any(|row| {
            let kind = row.get("kind").and_then(Value::as_str);
            let position = requested == "location" && kind == Some("position")
                && matches!(&r.kind, Kind::Location { from, to, .. }
                    if !from.faces.is_empty() && !to.faces.is_empty());
            if (kind != Some(requested) && !position)
                || row.get("general") == Some(&json!(true)) { return false; }
            if requested == "size" && row.get("size_kind").and_then(Value::as_str)
                .is_some_and(|kind| kind != "diameter") { return false; }
            if let Kind::Location { direction,.. } = &r.kind
                && let Some(reference) = support(input,&ids(row,"reference"),group_supports)
                && let Some(plane) = input.planes.iter().find(|p| p.support == reference)
                && shared::axis_direction(plane.axis) != *direction { return false; }
            let mut faces = ids(row,"faces");
            if faces.is_empty() && let Some(feature) = row.get("feature").and_then(Value::as_str)
                && (feature.starts_with("holes:") || feature.starts_with("hole_patterns.")) {
                faces = feature.rsplit(':').next().unwrap_or("").split('.')
                    .filter_map(|n| n.parse().ok()).collect();
            }
            r.covers.iter().any(|id| input.holes.iter().any(|h|
                &h.support.feature == id && overlaps(&faces,&h.support.faces)
                && match &r.kind {
                    Kind::Location { to,.. } => overlaps(&to.faces,&h.support.faces),
                    _ => true,
                }))
        });
        if conflict {
            unresolved.push(json!({"kind":requested, "feature":r.covers.join(","),
                "faces":[], "nominal":r.nominal,
                "not_written_reason":format!("shared planner {}: General contract conflicts with an answered requirement; retained answered intent instead",r.id)})
                .as_object().unwrap().clone());
        }
        !conflict
    });
}
