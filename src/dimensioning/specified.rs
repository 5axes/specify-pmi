//! Answered and retained rows stated to the planner as specified requirements (joint list
//! 3.1, 3.2): answers win over General.
use std::collections::{BTreeMap, BTreeSet};

use quiddity::dimensioning::{
    self as shared, FeatureSize, Input, Kind, Required, Support, Tolerance,
};
use serde_json::{Map, Value, json};

use crate::rules::Intent;

use super::contracts::answered_location;
use super::deferred::deferred;
use super::{contract, ids, location, on_holes, overlaps, sides, support};

pub(super) fn specified_rows(
    input: &mut Input,
    intent: &Intent,
    without_levels: &Input,
    hole_requirements: &[Required],
    group_supports: &[Support],
    authorities: &mut BTreeMap<String, Map<String, Value>>,
    told: &mut BTreeSet<String>,
) -> Vec<Map<String, Value>> {
    // Stated locations the planner gives no direction (two holes off one principal axis).
    let mut undirected = Vec::new();
    for r in &intent.requirements {
        let kind = r.get("kind").and_then(Value::as_str).unwrap_or("");
        // The file's own location between two supports the planner knows is always stated to
        // it, even on a feature quiddity defers: the planner locates those planes too (stage 2
        // levels), and must not plan a second location the file's chain already gives (D8).
        // It is an authority only, never written.
        let file_location = r.get("stored") == Some(&json!(true))
            && kind == "location"
            && !sides(input, &ids(r, "faces"), group_supports).is_empty()
            && support(input, &ids(r, "reference"), group_supports).is_some();
        // Answered hole locations are contracts (`Input::contracts`), not specified rows.
        if answered_location(r)
            || !matches!(kind, "size" | "location")
            || (deferred(without_levels, r) && !file_location && feature_size(input, r).is_none())
        {
            continue;
        }
        let faces = ids(r, "faces");
        let required: Vec<Required> = if kind == "size"
            && let Some(s) = feature_size(input, r)
        {
            // A recognised feature size (a turned diameter): the planner's own identity, so
            // specified-wins retires its General size there.
            let mut required = Required::new(
                format!("dim:{}/{}", s.support.feature, s.size.role),
                Kind::Size {
                    feature: s.support.feature.clone(),
                    role: s.size.role.clone(),
                    kind: s.size.kind,
                },
                s.size.nominal,
                1,
                contract(r),
            );
            required.covers = vec![s.support.feature.clone()];
            vec![required]
        } else if kind == "size" {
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
            let size = whole.or_else(|| {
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
            });
            size.into_iter().collect()
        } else {
            // One location per planner support its faces lie on: a file location to a group
            // of separately recognised planes locates each of them (D8).
            let to = sides(input, &faces, group_supports);
            let from = support(input, &ids(r, "reference"), group_supports);
            match from {
                Some(from) if !to.is_empty() => {
                    let located: Option<Vec<Required>> = to
                        .into_iter()
                        .map(|to| {
                            location(
                                input,
                                from.clone(),
                                to,
                                r.get("distance").and_then(Value::as_f64).unwrap_or(0.),
                                contract(r),
                            )
                        })
                        .collect();
                    // The file's own dimensions (stored) stay the file's; only an answer
                    // the planner cannot direct is reported.
                    if located.is_none() && r.get("stored") != Some(&json!(true)) {
                        undirected.push(r.clone());
                    }
                    located.unwrap_or_default()
                }
                _ => Vec::new(),
            }
        };
        for mut s in required {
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
            // A size on a recognised feature size stays the row it is (deferred, written as
            // stated); the planner is told of it only so specified-wins retires its General
            // size there, and its plan row is left out (`told`).
            if feature_size(input, r).is_some() {
                told.insert(s.id.clone());
            } else {
                authorities.insert(s.id.clone(), r.clone());
            }
            input.specified.push(s.clone());
        }
    }
    undirected
}

/// The recognised feature size (a turned or envelope diameter) a diameter row `r` states: the
/// one whose faces its faces overlap, where no hole's do (a hole's size is the hole grammar's).
/// A row of another size kind (a length on the same faces) states none.
fn feature_size<'i>(input: &'i Input, r: &Map<String, Value>) -> Option<&'i FeatureSize> {
    let faces = ids(r, "faces");
    let kind = r.get("kind").and_then(Value::as_str);
    // A size row, or a thread or knurl callout on the diameter; never a location (review of #343).
    if faces.is_empty()
        || matches!(kind, Some("location"))
        || on_holes(input, &faces)
        || r.get("size_kind")
            .and_then(Value::as_str)
            .is_some_and(|k| k != "diameter")
    {
        return None;
    }
    input
        .sizes
        .iter()
        .find(|s| s.size.kind == shared::SizeKind::Diameter && overlaps(&faces, &s.support.faces))
}

/// The turned diameters an external thread or a knurl states (an answer's `thread` or `knurl`
/// row, or the file's callout as a stated `note`): each is stated to the planner as specified,
/// so specified-wins retires the General size it would add under the callout. The callout
/// itself carries the diameter, so these rows are not written: their ids join `told`, which
/// `apply` leaves out of the plan.
/// Whether the writer can state a knurl row (`writer::knurl`): straight or diamond, and either a
/// pitch the knurling standard derives its teeth, depth and fillet from or those stated. A knurl
/// it cannot write states no diameter, so its step keeps its General size (review of #343).
fn knurl_writable(r: &Map<String, Value>) -> bool {
    let num = |k: &str| r.get(k).and_then(Value::as_f64);
    let Some(pattern) = r.get("pattern").and_then(Value::as_str) else {
        return false;
    };
    if !matches!(pattern, "straight" | "diamond") {
        return false;
    }
    let (Some(pitch), Some(diameter)) = (num("pitch"), num("diameter")) else {
        return false;
    };
    crate::standards::knurl_parameters(pattern, pitch, diameter).is_ok()
        || ["teeth", "tooth_depth", "root_fillet"]
            .iter()
            .all(|k| r.get(*k).is_some_and(|v| !v.is_null()))
}

pub(super) fn carried_sizes(input: &mut Input, intent: &Intent, told: &mut BTreeSet<String>) {
    for r in &intent.requirements {
        let text = |k| r.get(k).and_then(Value::as_str);
        let callout = (text("kind") == Some("thread") && text("side") == Some("external"))
            || text("kind") == Some("knurl")
            || (text("kind") == Some("note")
                && matches!(text("type"), Some("external thread" | "knurl")));
        if !callout || (text("kind") == Some("knurl") && !knurl_writable(r)) {
            continue;
        }
        let Some(s) = feature_size(input, r) else {
            continue;
        };
        let mut required = Required::new(
            format!("carried:dim:{}/{}", s.support.feature, s.size.role),
            Kind::Size {
                feature: s.support.feature.clone(),
                role: s.size.role.clone(),
                kind: s.size.kind,
            },
            s.size.nominal,
            1,
            Tolerance::Explicit(json!([text("kind"), text("type")]).to_string()),
        );
        required.covers = vec![s.support.feature.clone()];
        if told.insert(required.id.clone()) {
            input.specified.push(required);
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
        if !input.planes.iter().any(|p| p.support == from) {
            continue;
        }
        let Some(mut s) = location(
            input,
            from,
            to,
            r.get("distance").and_then(Value::as_f64).unwrap_or(0.),
            contract(r),
        ) else {
            continue;
        };
        s.id = format!("retained:{}", s.id);
        retained.insert(s.id.clone());
        input.specified.push(s);
        kept.push(r.clone());
    }
    (retained, kept)
}
