//! The planner's input: the intent of the answers an edit list gives.
use super::*;

/// The intent of the answers `given` on the part `analysis` reads (its PMI set aside but for
/// its datums, as the feature table reads it), with the stored `choices`: only what `given`
/// names is planned (the general tolerance's dimensions only for a hole left to it).
pub(crate) fn planned_intent(
    analysis: &Json,
    table: &FeatureTable,
    given: &BTreeMap<String, Json>,
    choices: &Map<String, Json>,
    replacing: bool,
) -> Result<(crate::rules::Intent, BTreeSet<String>), String> {
    let mut analysis_clean = analysis.clone();
    if replacing {
        // Recover the interview for an existing control. Stated sibling rows
        // can otherwise hide the hole function or frame that determines it.
        if let Some(existing) = analysis_clean
            .get_mut("existing")
            .and_then(Json::as_array_mut)
        {
            existing.retain(|item| item["kind"] == "datum");
        }
        if analysis_clean["part"]["general_tolerance"].is_null()
            && let Some(tolerance) = analysis_clean["table"]["rows"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|r| r["id"] == "part.general_tolerance" && r["state"] == "stated")
                .map(|r| r["value"].clone())
        {
            analysis_clean["part"]["general_tolerance"] = tolerance;
        }
        if let Some(object) = analysis_clean.as_object_mut() {
            object.remove("table");
        }
    } else if let Some(rows) = analysis_clean["table"]["rows"].as_array_mut() {
        // A new fill keeps the live feature-table context and its D8 coverage.
        // The edit list has already validated named rows against the file.
        rows.retain(|row| {
            row["state"] != "stated" || row["id"].as_str().is_none_or(|id| !given.contains_key(id))
        });
    }
    let mut answers = choices.clone();
    answers.extend(given.iter().map(|(id, v)| (id.clone(), v.clone())));
    // Approval names the supports by id. A datum in the same list can relabel the
    // reference without changing the value the table offered.
    if given.iter().any(|(id, value)| {
        crate::rules::general_rows::is_id(id)
            && table.row(id).and_then(|r| r.suggestion.as_ref()) == Some(value)
    }) {
        let ctx = crate::rules::Ctx::new(&analysis_clean).map_err(|e| e.to_string())?;
        for offered in crate::rules::dimension_suggestions(&ctx, &answers) {
            let id = &offered.question.id;
            let Some(value) = given.get(id) else { continue };
            if table.row(id).and_then(|r| r.suggestion.as_ref()) == Some(value)
                && let Some(default) = offered.question.default
                && crate::rules::general_rows::measure_text(value)
                    == crate::rules::general_rows::measure_text(&default)
            {
                answers.insert(id.clone(), default);
            }
        }
    }
    let mut intent = crate::rules::preview(&analysis_clean, &answers).map_err(|e| e.to_string())?;
    let questions = crate::rules::questions(&analysis_clean, &answers).unwrap_or_default();
    // A general row re-planned from a datum moved in the same list takes the approval given
    // to it as the table offered it (`location:holes:1-9` once B moves to face 3).
    let follows: BTreeMap<&str, &String> = questions
        .iter()
        .filter_map(|q| {
            let (old, _) = given.get_key_value(q.follows.as_deref()?)?;
            Some((q.id.as_str(), old))
        })
        .collect();
    let addressed = |item: &Map<String, Json>| {
        item.get("question")
            .and_then(Json::as_str)
            .is_some_and(|q| given.contains_key(q) || follows.contains_key(q))
    };
    intent.requirements.retain(addressed);
    intent
        .datums
        .retain(|d| d.get("existing") == Some(&Json::Bool(true)) || addressed(d));
    intent
        .part
        .retain(|key, _| given.contains_key(&format!("part.{key}")));
    // A general tolerance note does not approve dimensions. A hole-function answer
    // approves the bore's depth and the other general sizes on its faces.
    let functions: Vec<_> = given
        .iter()
        .filter(|(id, _)| id.starts_with("hole.function:") || id.starts_with("diameter.fit:"))
        .filter_map(|(id, value)| {
            let row = table.row(id)?;
            Some((
                id,
                value,
                row.faces.iter().copied().collect::<BTreeSet<_>>(),
            ))
        })
        .collect();
    // A hole's location left "general" is that location's answer: it approves the location
    // dimensions the hole owns, written under the general tolerance, and writes no ± of its own.
    let location_owners = crate::rules::general_rows::Owners::new(&questions);
    let dimension_owners = |r: &Map<String, Json>| -> Option<Vec<&String>> {
        if r.get("kind").and_then(Json::as_str) == Some("location") {
            return Some(
                location_owners
                    .of(r)
                    .filter_map(|id| choices.get_key_value(id).map(|(id, _)| id))
                    .filter(|id| crate::feature_table::is_general_location(id, &choices[*id]))
                    .collect(),
            );
        }
        let plan: Option<crate::dimensioning::Planned> = r
            .get("planner")
            .and_then(|p| serde_json::from_value(p.clone()).ok());
        let depth = plan
            .as_ref()
            .filter(|p| crate::dimensioning::is_straight_depth(&p.required.kind));
        let faces: BTreeSet<usize> = if let Some(p) = depth {
            p.supports
                .iter()
                .filter(|s| p.required.covers.contains(&s.feature))
                .flat_map(|s| s.faces.iter().copied())
                .collect()
        } else {
            let kind = r.get("kind").and_then(Json::as_str)?;
            let faces: BTreeSet<_> = r
                .get("faces")?
                .as_array()?
                .iter()
                .filter_map(Json::as_u64)
                .map(|f| f as usize)
                .collect();
            if kind != "size" {
                return None;
            }
            faces
        };
        Some(
            functions
                .iter()
                .filter(|(id, _, on)| {
                    // A planned depth belongs to the hole function row alone. Any answered
                    // function or fit owns the other general sizes on its faces (a
                    // counterbore's diameter beside a bore that takes H11).
                    !faces.is_disjoint(on) && (depth.is_none() || id.starts_with("hole.function:"))
                })
                .map(|(id, _, _)| *id)
                .collect(),
        )
    };
    let mut general_approvals = BTreeSet::new();
    intent.general.retain_mut(|r| {
        if let Some(&old) = r
            .get("question")
            .and_then(Json::as_str)
            .and_then(|q| follows.get(q))
        {
            general_approvals.insert(old.clone());
        }
        let owners = dimension_owners(r).unwrap_or_default();
        if !addressed(r) {
            let Some(id) = owners.first() else {
                return false;
            };
            r.insert("question".into(), Json::from(id.as_str()));
        }
        general_approvals.extend(owners.into_iter().cloned());
        true
    });
    for item in intent
        .requirements
        .iter_mut()
        .chain(intent.datums.iter_mut())
    {
        item.shift_remove("default");
    }
    Ok((intent, general_approvals))
}
