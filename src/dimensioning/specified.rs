//! Answered and retained rows stated to the planner as specified requirements (joint list
//! 3.1, 3.2).
use std::collections::{BTreeMap, BTreeSet};

use quiddity::dimensioning::{self as shared, Input, Kind, Required, Support};
use serde_json::{Map, Value, json};

use crate::rules::Intent;

use super::contracts::generation_covered;
use super::deferred::deferred;
use super::{contract, ids, overlaps, support};

#[allow(clippy::too_many_arguments)]
pub(super) fn specified_rows(
    input: &mut Input,
    intent: &Intent,
    without_levels: &Input,
    covered_locations: &BTreeSet<(String, usize)>,
    hole_requirements: &[Required],
    group_supports: &[Support],
    authorities: &mut BTreeMap<String, Map<String, Value>>,
) {
    for r in &intent.requirements {
        let kind = r.get("kind").and_then(Value::as_str).unwrap_or("");
        if generation_covered(input, covered_locations, r)
            || !matches!(kind, "size" | "location")
            || deferred(without_levels, r)
        {
            continue;
        }
        let faces = ids(r, "faces");
        let mut required = if kind == "size" {
            let selected: BTreeSet<_> = input
                .holes
                .iter()
                .filter(|h| overlaps(&faces, &h.support.faces))
                .map(|h| h.support.feature.clone())
                .collect();
            let whole = hole_requirements
                .iter()
                .find(|s| {
                    matches!(&s.kind, Kind::Size {role,kind,..} if
                        if r.get("stored")==Some(&json!(true)) {
                            serde_json::to_value(kind).ok().as_ref()==r.get("size_kind") && r.get("nominal").and_then(Value::as_f64).is_some_and(|n|(n-s.nominal).abs()<1e-4)
                        } else {role=="bore.diameter"})
                        && s.covers.iter().cloned().collect::<BTreeSet<_>>() == selected
                })
                .cloned();
            whole.or_else(|| {
                let feature = if selected.len() == 1 {
                    selected.first()?.clone()
                } else {
                    format!(
                        "multiple[{}]",
                        selected.iter().cloned().collect::<Vec<_>>().join(",")
                    )
                };
                let mut required = Required::new(
                    format!(
                        "dim:{feature}/{}",
                        r.get("size_kind")
                            .and_then(Value::as_str)
                            .unwrap_or("bore.diameter")
                    ),
                    Kind::Size {
                        feature,
                        role: if r
                            .get("size_kind")
                            .and_then(Value::as_str)
                            .is_some_and(|k| k != "diameter")
                        {
                            "stored.length".into()
                        } else {
                            "bore.diameter".into()
                        },
                        kind: r
                            .get("size_kind")
                            .cloned()
                            .and_then(|v| serde_json::from_value(v).ok())
                            .unwrap_or(shared::SizeKind::Diameter),
                    },
                    r.get("nominal")?.as_f64()?,
                    selected.len(),
                    contract(r),
                );
                required.covers = selected.into_iter().collect();
                Some(required)
            })
        } else {
            let to = support(input, &faces, group_supports);
            let from = support(input, &ids(r, "reference"), group_supports);
            match (from, to) {
                (Some(from), Some(to)) => {
                    let axis = input
                        .planes
                        .iter()
                        .find(|p| p.support == from)
                        .map(|p| p.axis)
                        .unwrap_or_else(|| {
                            (0..3)
                                .max_by(|&a, &b| {
                                    (to.at[a] - from.at[a])
                                        .abs()
                                        .total_cmp(&(to.at[b] - from.at[b]).abs())
                                })
                                .unwrap_or(0)
                        });
                    let mut required = Required::new(
                        format!("dim:{}/to/{}/{}", from.feature, to.feature, axis),
                        Kind::Location {
                            from,
                            to: to.clone(),
                            direction: shared::axis_direction(axis),
                        },
                        r.get("distance").and_then(Value::as_f64).unwrap_or(0.),
                        1,
                        contract(r),
                    );
                    required.covers = vec![to.feature];
                    Some(required)
                }
                _ => None,
            }
        };
        if let Some(s) = &mut required {
            // Preserve the exact stated nominal and tolerance. Full-group answers use the
            // planner's group identity, so specified-wins retires its generated equivalent.
            s.id = format!(
                "{}:{}",
                if r.get("stored") == Some(&json!(true)) {
                    "stored"
                } else {
                    "specified"
                },
                s.id
            );
            if let Some(q) = r
                .get("question")
                .and_then(Value::as_str)
                .filter(|q| q.starts_with("extra."))
            {
                s.id = format!("{}:{q}", s.id);
            }
            if r.get("stored") == Some(&json!(true)) {
                s.id = format!(
                    "{}:{}:{}",
                    s.id,
                    r.get("nominal")
                        .or_else(|| r.get("distance"))
                        .unwrap_or(&Value::Null),
                    r.get("stored_tolerance").unwrap_or(&Value::Null)
                );
            }
            s.nominal = r
                .get(if kind == "size" {
                    "nominal"
                } else {
                    "distance"
                })
                .and_then(Value::as_f64)
                .unwrap_or(s.nominal);
            s.tolerance = contract(r);
            authorities.insert(s.id.clone(), r.clone());
            input.specified.push(s.clone());
        }
    }
}

pub(super) fn retained_rows(
    input: &mut Input,
    intent: &Intent,
    without_levels: &Input,
) -> (BTreeSet<String>, Vec<Map<String, Value>>) {
    // A retained physical measurement already locates its station. State it to the planner
    // so specified-wins retires the generated location there; the row itself stays as it is,
    // keeping its reference faces and therefore its ID. A row is retained on its own
    // account, not merely because a step level's shoulder now sits on its station.
    let mut retained = BTreeSet::new();
    // The retained rows, kept whole.
    let mut kept = Vec::new();
    for r in &intent.general {
        if r.get("kind").and_then(Value::as_str) != Some("location")
            || r.get("feature").and_then(Value::as_str) != Some("")
            || !deferred(without_levels, r)
        {
            continue;
        }
        let (faces, reference) = (ids(r, "faces"), ids(r, "reference"));
        // Only the recognised step levels the planner locates as plane shoulders. The row
        // measures that station whichever of its ends lies on it; the planner's location
        // then runs from the row's other end.
        let on_level = |faces: &[usize]| {
            input.steps.shoulders.iter().any(|p| {
                p.support.feature.starts_with("plane:") && overlaps(faces, &p.support.faces)
            })
        };
        let reversed = !on_level(&faces);
        let (from, to) = if !reversed {
            (reference, faces)
        } else if on_level(&reference) {
            (faces, reference)
        } else {
            continue;
        };
        let (Some(from), Some(to)) = (support(input, &from, &[]), support(input, &to, &[])) else {
            continue;
        };
        let Some(axis) = input
            .planes
            .iter()
            .find(|p| p.support == from)
            .map(|p| p.axis)
        else {
            continue;
        };
        let mut s = Required::new(
            format!("retained:dim:{}/to/{}/{axis}", from.feature, to.feature),
            Kind::Location {
                from,
                to: to.clone(),
                direction: shared::axis_direction(axis),
            },
            r.get("distance").and_then(Value::as_f64).unwrap_or(0.),
            1,
            contract(r),
        );
        s.covers = vec![to.feature];
        retained.insert(s.id.clone());
        input.specified.push(s);
        kept.push(r.clone());
    }
    (retained, kept)
}
