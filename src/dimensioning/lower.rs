//! Lowering planned requirements into intent rows that carry their [`Planned`] record.
use std::collections::{BTreeMap, BTreeSet};

use quiddity::dimensioning::{self as shared, Input, Kind, Required, Support, Tolerance};
use serde_json::{Map, Value, json};

use crate::rules::Intent;

use super::{Planned, ids};

pub(super) fn supports_and_groups(
    input: &Input,
    required: &[Required],
    group_supports: &[Support],
) -> (Vec<Support>, BTreeMap<String, Vec<String>>) {
    let mut supports: Vec<_> = input
        .holes
        .iter()
        .map(|h| h.support.clone())
        .chain(input.planes.iter().map(|p| p.support.clone()))
        .chain(input.steps.heights.iter().cloned())
        .chain(input.sizes.iter().map(|s| s.support.clone()))
        .chain(group_supports.iter().cloned())
        .collect();
    let mut groups = BTreeMap::new();
    for r in required {
        if let Kind::Location { from, to, .. } = &r.kind {
            supports.extend([from.clone(), to.clone()]);
        }
        if let Kind::Size { feature, .. } = &r.kind
            && (feature.starts_with("pattern[") || feature.starts_with("multiple["))
        {
            groups.insert(
                feature.clone(),
                r.covers
                    .iter()
                    .filter(|id| input.holes.iter().any(|h| &h.support.feature == *id))
                    .cloned()
                    .collect(),
            );
        }
    }
    for p in &input.patterns {
        groups.insert(p.id(), p.members.clone());
    }
    // The helper maps IDs into the feature arena; the consumer must populate
    // groups for all coincident claims in covers, including pattern origins.
    for r in required {
        let Kind::Location { to, .. } = &r.kind else {
            continue;
        };
        let Some(ref axis) = r.kind.axis() else {
            continue;
        };
        if matches!(r.pattern, Some(shared::PatternRole::Pitch { .. })) {
            continue;
        }
        let mut members = BTreeSet::from([to.feature.clone()]);
        let mut consumed = BTreeSet::new();
        for p in &input.patterns {
            if p.members.iter().all(|id| r.covers.contains(id))
                && let Some(s) = group_supports.iter().find(|s| s.feature == p.id())
                && s.body == to.body
                && (s.at[*axis] - to.at[*axis]).abs() < 1e-4
            {
                members.insert(p.id());
                consumed.extend(p.members.iter().cloned());
            }
        }
        if consumed.contains(&to.feature) {
            members.remove(&to.feature);
        }
        for s in &supports {
            if r.covers.contains(&s.feature)
                && !consumed.contains(&s.feature)
                && s.body == to.body
                && (s.at[*axis] - to.at[*axis]).abs() < 1e-4
            {
                members.insert(s.feature.clone());
            }
        }
        if !members.is_empty() && (members.len() > 1 || !members.contains(&to.feature)) {
            groups.insert(
                format!("coincident:{}", r.id),
                members.into_iter().collect(),
            );
        }
    }
    (supports, groups)
}

/// A location measured from a plane that holds a datum's faces (quiddity's support is the
/// coplanar group, e.g. mfcad 10092's faces 5 and 17 with datum B on 17) is measured from
/// the datum: its reference is the datum's own faces, as a drawing names it ("from B").
fn datum_reference(input: &Input, from: &Support) -> Vec<usize> {
    if from.plane
        && let Some(datum) = input.datums.iter().find(|d| {
            !d.faces.is_empty()
                && d.faces.len() < from.faces.len()
                && d.faces.iter().all(|f| from.faces.contains(f))
        })
    {
        let mut faces = datum.faces.clone();
        faces.sort_unstable();
        return faces;
    }
    from.faces.clone()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn lower(
    required: Vec<Required>,
    input: &Input,
    intent: &mut Intent,
    general: Option<&str>,
    authorities: &BTreeMap<String, Map<String, Value>>,
    old: &[Map<String, Value>],
    groups: &BTreeMap<String, Vec<String>>,
    supports: &[Support],
    unresolved: &mut Vec<Map<String, Value>>,
) -> Result<(), String> {
    for mut required in required {
        // The datum's own faces carry a location from its plane (written and asked as "from B").
        if let Kind::Location { from, .. } = &mut required.kind {
            from.faces = datum_reference(input, from);
        }
        if general.is_none() && !authorities.contains_key(&required.id) {
            continue;
        }
        let mut row = authorities.get(&required.id).cloned().unwrap_or_default();
        let (kind, feature, faces, reference) = match &required.kind {
            Kind::Size { feature, .. } => {
                let faces: Vec<_> = required
                    .covers
                    .iter()
                    .flat_map(|id| {
                        input
                            .holes
                            .iter()
                            .map(|h| &h.support)
                            .chain(input.sizes.iter().map(|s| &s.support))
                            .filter(move |s| &s.feature == id)
                    })
                    .flat_map(|s| s.faces.clone())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
                ("size", feature.clone(), faces, vec![])
            }
            Kind::Location { from, to, .. } => (
                "location",
                to.feature.clone(),
                to.faces.clone(),
                from.faces.clone(),
            ),
            // A planner kind this build does not know is reported, never written as a known one.
            other => {
                unresolved.push(
                    json!({"kind":"location","faces":[],"feature":required.covers.join(","),
                    "not_written_reason":format!("shared planner {}: unrecognised requirement kind {other:?}",required.id)})
                    .as_object()
                    .unwrap()
                    .clone(),
                );
                continue;
            }
        };
        // Keep Specify's recognised feature spelling for origin/source and question consumers.
        let named = old
            .iter()
            .find(|r| ids(r, "faces") == faces)
            .and_then(|r| r.get("feature"))
            .cloned()
            .unwrap_or_else(|| {
                if feature.starts_with("hole:") {
                    json!(feature.replacen("hole:", "holes:", 1))
                } else if feature.starts_with("turned_steps:") {
                    // quiddity's turned-step id is Specify's recognised feature id.
                    json!(feature)
                } else {
                    row.get("feature").cloned().unwrap_or_else(|| json!(""))
                }
            });
        row.insert("kind".into(), json!(kind));
        row.insert("feature".into(), named);
        row.insert("faces".into(), json!(faces));
        row.insert(
            if kind == "size" {
                "nominal"
            } else {
                "distance"
            }
            .into(),
            json!(required.nominal),
        );
        if kind == "location" {
            row.insert("reference".into(), json!(reference));
        }
        row.remove("basic");
        row.remove("general");
        match &required.tolerance {
            Tolerance::Basic => {
                row.remove("upper");
                row.remove("lower");
                row.insert("basic".into(), json!(true));
            }
            Tolerance::General => {
                row.insert("general".into(), json!(true));
                if let Some(t) = general
                    .filter(|_| {
                        !matches!(
                            required.kind,
                            Kind::Size {
                                kind: shared::SizeKind::Angle,
                                ..
                            }
                        )
                    })
                    .and_then(|g| {
                        // Match the six-decimal nominal written to STEP; rigid-frame
                        // noise at an ISO range boundary must not widen the tolerance.
                        crate::tolerancing::deviation(g, crate::rules::round(required.nominal, 6))
                    })
                {
                    row.insert("upper".into(), json!(t));
                    row.insert("lower".into(), json!(-t));
                }
            }
            Tolerance::Untoleranced => {}
            Tolerance::Explicit(_) => {}
            // A tolerance this build does not know is reported, never written as a known one.
            other => {
                unresolved.push(
                    json!({"kind":"location","faces":[],"feature":required.covers.join(","),
                    "not_written_reason":format!("shared planner {}: unrecognised tolerance {other:?}",required.id)})
                    .as_object()
                    .unwrap()
                    .clone(),
                );
                continue;
            }
        }
        let is_general = matches!(
            required.tolerance,
            Tolerance::General | Tolerance::Untoleranced
        );
        let mut used = BTreeSet::new();
        match &required.kind {
            Kind::Size { feature, .. } => {
                used.insert(feature.clone());
            }
            Kind::Location { from, to, .. } => {
                used.insert(from.feature.clone());
                used.insert(to.feature.clone());
            }
            // Rejected above: a kind this build does not know never reaches here.
            _ => {}
        }
        if let Kind::Location { .. } = &required.kind {
            let alias = format!("coincident:{}", required.id);
            if groups.contains_key(&alias) {
                used.insert(alias);
            }
        }
        loop {
            let before = used.len();
            for (id, members) in groups {
                if used.contains(id) {
                    used.extend(members.iter().cloned());
                }
            }
            if used.len() == before {
                break;
            }
        }
        let used_groups: BTreeMap<_, _> = groups
            .iter()
            .filter(|(id, _)| used.contains(*id))
            .map(|(id, members)| (id.clone(), members.clone()))
            .collect();
        let used_supports = supports
            .iter()
            .filter(|s| used.contains(&s.feature))
            .cloned()
            .collect();
        row.insert(
            "planner".into(),
            serde_json::to_value(Planned {
                required,
                supports: used_supports,
                groups: used_groups,
                frame: input.frame,
                witnesses: None,
            })
            .map_err(|e| e.to_string())?,
        );
        if is_general {
            intent.general.push(row);
        } else {
            intent.requirements.push(row);
        }
    }
    Ok(())
}
