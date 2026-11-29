//! The writer-boundary upgrade of an old intent without planner rows (joint list 3.x).
use quiddity::dimensioning::Input;
use serde_json::{Map, Value, json};

use crate::rules::Intent;

use super::{apply, ids, overlaps};

/// [`apply`] for an old intent without planner rows (the writer's upgrade, #75).
/// A hole's owning question approves a size or location on its feature. A standalone
/// plane length needs approval of the measurement itself, including both endpoints.
pub(crate) fn upgrade(
    input: Input,
    intent: &mut Intent,
    same_measurement: impl Fn(&Map<String, Value>, &Map<String, Value>) -> bool,
) -> Result<(), String> {
    let holes: Vec<Vec<usize>> = input
        .holes
        .iter()
        .map(|h| h.support.faces.clone())
        .collect();
    let before = intent.clone();
    apply(input, intent, false)?;
    let on = |r: &Map<String, Value>| {
        let mut faces = ids(r, "faces");
        if r.get("kind").and_then(Value::as_str) == Some("location") {
            faces.extend(ids(r, "reference"));
        }
        faces
    };
    // (kind, faces) the old intent sizes or locates.
    let mut given: Vec<(&str, Vec<usize>)> = Vec::new();
    for r in &before.general {
        if r.get("question")
            .and_then(Value::as_str)
            .is_some_and(crate::rules::general_rows::is_id)
        {
            continue;
        }
        if let Some(kind @ ("size" | "location")) = r.get("kind").and_then(Value::as_str) {
            given.push((kind, on(r)));
        }
    }
    for r in &before.requirements {
        let question = r.get("question").and_then(Value::as_str).unwrap_or("");
        let kind = if question.starts_with("hole.function:")
            || question.starts_with("diameter.fit:")
        {
            "size"
        } else if question.starts_with("hole.position:") || question.starts_with("hole.location:") {
            "location"
        } else {
            continue;
        };
        given.push((kind, on(r)));
    }
    let approved = |r: &Map<String, Value>| {
        let kind = r.get("kind").and_then(Value::as_str).unwrap_or("");
        let faces = on(r);
        let touched: Vec<&Vec<usize>> = holes.iter().filter(|h| overlaps(&faces, h)).collect();
        if kind == "location" && before.general.iter().any(|old| same_measurement(old, r)) {
            return true;
        }
        if touched.is_empty() {
            kind != "location" && given.iter().any(|(k, g)| *k == kind && overlaps(g, &faces))
        } else {
            touched
                .iter()
                .all(|h| given.iter().any(|(k, g)| *k == kind && overlaps(g, h)))
        }
    };
    intent.general.retain(|r| approved(r));
    intent
        .requirements
        .retain(|r| r.get("general") != Some(&json!(true)) || approved(r));
    Ok(())
}
