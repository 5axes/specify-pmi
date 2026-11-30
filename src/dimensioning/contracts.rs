//! Answered location contracts fed to the planner, and the rows they cover (joint list 3.1).
use std::collections::{BTreeMap, BTreeSet};

use quiddity::dimensioning::{self as shared, Input, Kind, Required, Support, Tolerance};
use serde_json::{Map, Value, json};

use crate::rules::Intent;

use super::{contract, ids, location_contract, overlaps, support};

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

pub(super) fn generated_location(r: &Map<String, Value>) -> bool {
    r.get("kind").and_then(Value::as_str) == Some("location")
        && r.get("question")
            .and_then(Value::as_str)
            .is_some_and(|q| q.starts_with("hole.position:") || q.starts_with("hole.location:"))
}

pub(super) fn answered_contracts(
    input: &mut Input,
    intent: &Intent,
    holes: &Input,
    authorities: &mut BTreeMap<String, Map<String, Value>>,
) -> BTreeSet<(String, usize)> {
    let mut covered_locations = BTreeSet::new();
    // Index support witnesses once: corpus parts can contain hundreds of locations.
    let mut witnesses_by_hole: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut planes_by_question: BTreeMap<String, BTreeSet<Vec<usize>>> = BTreeMap::new();
    for (index, r) in intent.requirements.iter().enumerate().filter(|(_, r)| {
        generated_location(r)
            || r.get("kind").and_then(Value::as_str) == Some("position")
                && r.get("question")
                    .and_then(Value::as_str)
                    .is_some_and(|q| q.starts_with("hole.position:"))
    }) {
        let faces = ids(r, "faces");
        for h in input
            .holes
            .iter()
            .filter(|h| overlaps(&faces, &h.support.faces))
        {
            witnesses_by_hole
                .entry(h.support.feature.clone())
                .or_default()
                .push(index);
        }
        if !generated_location(r) {
            continue;
        }
        planes_by_question
            .entry(
                r.get("question")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .into(),
            )
            .or_default()
            .insert(ids(r, "reference"));
    }
    // Feed each answered contract to the planner before coincident-span consolidation.
    // A General neighbour must not swallow the pattern origin needed by a position FCF.
    let mut contracts: BTreeMap<String, (Map<String, Value>, Vec<String>)> = BTreeMap::new();
    for h in &input.holes {
        if let Some(index) = witnesses_by_hole
            .get(&h.support.feature)
            .and_then(|v| v.first())
        {
            // Indices above enumerate this unchanged requirement list.
            let answer = location_contract(&intent.requirements[*index]);
            let question = answer.get("question").and_then(Value::as_str).unwrap_or("");
            let planes = planes_by_question
                .get(question)
                .cloned()
                .unwrap_or_default();
            let key = json!([contract(&answer), planes]).to_string();
            contracts
                .entry(key)
                .or_insert_with(|| (answer.clone(), vec![]))
                .1
                .push(h.support.feature.clone());
        }
    }
    for (answer, members) in contracts.into_values() {
        let mut contracted = holes.clone();
        contracted
            .holes
            .retain(|h| members.contains(&h.support.feature));
        contracted
            .patterns
            .retain(|p| p.members.iter().all(|m| members.contains(m)));
        let question = answer.get("question").and_then(Value::as_str).unwrap_or("");
        let planes = planes_by_question
            .get(question)
            .cloned()
            .unwrap_or_default();
        contracted.datums.retain(|d| planes.contains(&d.faces));
        let (mut claims, conveyed) = shared::plan(&contracted);
        // Specified-wins needs every original coincident claim before it merges
        // with a neighbour. Replay only the planner's coincident conveyances,
        // never the per-member locations conveyed by a pattern's grammar.
        let coincident: BTreeSet<_> = conveyed
            .iter()
            .filter(|c| c.why.starts_with("same physical span and tolerance class"))
            .map(|c| c.id.clone())
            .collect();
        if !coincident.is_empty() {
            let subsets: Vec<Vec<String>> = contracted
                .patterns
                .iter()
                .map(|p| p.members.clone())
                .chain(
                    contracted
                        .holes
                        .iter()
                        .map(|h| vec![h.support.feature.clone()]),
                )
                .collect();
            for members in subsets {
                let mut isolated = contracted.clone();
                isolated
                    .holes
                    .retain(|h| members.contains(&h.support.feature));
                isolated.patterns.retain(|p| p.members == members);
                for r in shared::plan(&isolated).0 {
                    if coincident.contains(&r.id) && !claims.iter().any(|c| c.id == r.id) {
                        claims.push(r);
                    }
                }
            }
        }
        for mut required in claims {
            // Only what locates the answered holes is theirs: the contracted plan also
            // states the part's envelope from the datum planes (an overall width, a curved
            // end), which stays a general dimension, not a basic one of the position.
            if !required.covers.iter().any(|c| members.contains(c)) {
                continue;
            }
            match &required.kind {
                Kind::Location { from, .. } => {
                    if !matches!(required.pattern, Some(shared::PatternRole::Pitch { .. }))
                        && !planes
                            .iter()
                            .any(|p| !p.is_empty() && p.iter().all(|i| from.faces.contains(i)))
                    {
                        continue;
                    }
                }
                // A bolt circle's diameter is radial location geometry, not the
                // member bore's size. Position intent makes it Basic as well.
                Kind::Size { role, .. } if role == "bolt_circle.diameter" => {}
                _ => continue,
            }
            let indices: BTreeSet<_> = required
                .covers
                .iter()
                .filter_map(|id| witnesses_by_hole.get(id))
                .flatten()
                .copied()
                .collect();
            let witnesses: Vec<_> = indices
                .into_iter()
                .map(|i| &intent.requirements[i])
                .collect();
            if let Some(ref axis) = required.kind.axis() {
                covered_locations.extend(required.covers.iter().map(|id| (id.clone(), *axis)));
            }
            let witness = witnesses
                .iter()
                .copied()
                .find(|r| match &required.kind {
                    Kind::Location { to, .. } => ids(r, "faces") == to.faces,
                    _ => false,
                })
                .or_else(|| witnesses.first().copied())
                .unwrap_or(&answer);
            let witness = location_contract(witness);
            required.id = format!("answered:{}", required.id);
            required.tolerance = contract(&witness);
            authorities.insert(required.id.clone(), witness);
            input.specified.push(required);
        }
    }
    covered_locations
}

pub(super) fn generation_covered(
    input: &Input,
    covered_locations: &BTreeSet<(String, usize)>,
    r: &Map<String, Value>,
) -> bool {
    if !generated_location(r) {
        return false;
    }
    if r.get("distance")
        .and_then(Value::as_f64)
        .is_some_and(|d| d.abs() < 1e-4)
    {
        return true;
    }
    let reference = ids(r, "reference");
    let Some(plane) = input
        .planes
        .iter()
        .find(|p| !reference.is_empty() && reference.iter().all(|i| p.support.faces.contains(i)))
    else {
        return false;
    };
    let faces = ids(r, "faces");
    let members: Vec<_> = input
        .holes
        .iter()
        .filter(|h| overlaps(&faces, &h.support.faces))
        .collect();
    !members.is_empty()
        && members
            .iter()
            .all(|h| covered_locations.contains(&(h.support.feature.clone(), plane.axis)))
}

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
        let conflict = intent.requirements.iter().any(|row| {
            let kind = row.get("kind").and_then(Value::as_str);
            let position = requested == "location" && kind == Some("position")
                && matches!(&r.kind, Kind::Location { from, to, .. }
                    if !from.faces.is_empty() && !to.faces.is_empty());
            if (kind != Some(requested) && !position)
                || row.get("general") == Some(&json!(true)) { return false; }
            if requested == "size" && row.get("size_kind").and_then(Value::as_str)
                .is_some_and(|kind| kind != "diameter") { return false; }
            if let Some(ref axis) = r.kind.axis()
                && let Some(reference) = support(input,&ids(row,"reference"),group_supports)
                && let Some(plane) = input.planes.iter().find(|p| p.support == reference)
                && plane.axis != *axis { return false; }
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
