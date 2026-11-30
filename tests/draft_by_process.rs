//! Decision 1 (Paul, 2026-11-29): draft follows the process. Machined, printed and sheet-metal
//! parts have no draft, so every tilted face is dimensioned along its normal; moulded and cast
//! parts have draft, so a face within 5 degrees of a principal direction is a draft face.
//! quiddity applies the limit in `plan`, so the answer changes the plan at once, in the review
//! (rules) and in the writer's upgrade of an old intent.
//!
//! NIST FTC-07 has 2 degree faces (16, 20, 42, 46, 197, 201, 202, 207), 1 degree faces (83, 84,
//! 85, 87, 166, 170, 171, 173, 255, 263, ...) and steeper 15 and 45 degree faces.
mod common;

use haecceity::{p21::Document, pmi};
use quiddity::dimensioning::{Input, Kind, Required, plan};
use serde_json::{Value, json};
use specify_pmi::{api, part, process, rules, writer};
use std::collections::BTreeSet;

/// The faces quiddity reports within 5 degrees of a principal direction.
fn draft_faces(input: &Input) -> BTreeSet<usize> {
    input
        .inclined
        .iter()
        .filter(|p| p.inclination_deg.is_some_and(|t| t <= 5.0))
        .flat_map(|p| p.support.faces.iter().copied())
        .chain(
            input
                .inclined_levels
                .iter()
                .flat_map(|l| l.faces.iter().filter(|(_, t)| *t <= 5.0).map(|(f, _)| *f)),
        )
        .collect()
}

/// The review's plan for a part made by `process`.
fn reviewed(a: &Value, process: &str) -> rules::Intent {
    let given = json!({ "part.process": process });
    let all = rules::with_all_defaults(a, given.as_object().unwrap()).unwrap();
    api::preview(a, &all).unwrap()
}

fn required(i: &rules::Intent) -> Vec<Required> {
    i.requirements
        .iter()
        .chain(&i.general)
        .filter_map(|r| r.get("planner"))
        .map(|p| serde_json::from_value(p["required"].clone()).unwrap())
        .collect()
}

/// The along-the-normal location rows, with their two supports' faces.
fn normal_rows(required: &[Required]) -> Vec<(&Required, Vec<usize>)> {
    required
        .iter()
        .filter(|r| r.id.ends_with("/normal"))
        .filter_map(|r| match &r.kind {
            Kind::Location { from, to, .. } => {
                Some((r, from.faces.iter().chain(&to.faces).copied().collect()))
            }
            _ => None,
        })
        .collect()
}

/// The plan the writer writes for `old` with its planner rows taken off (an intent from before
/// the planner, which the writer upgrades), read back from the saved file.
fn upgraded(p: &part::LoadedPart, mut old: rules::Intent) -> Vec<Required> {
    for row in old.requirements.iter_mut().chain(old.general.iter_mut()) {
        row.shift_remove("planner");
    }
    let (bytes, _) = writer::write_bytes(p, &old, None).unwrap();
    let read = pmi::read(
        &Document::parse(bytes).unwrap(),
        std::slice::from_ref(&p.definition),
    )
    .unwrap();
    read.parts[0]
        .attributes
        .iter()
        .filter(|a| a.name == "specify dimension plan")
        .flat_map(|a| &a.items)
        .filter_map(|(key, value)| match value {
            pmi::AttributeValue::Text(t) if key == "requirement" => {
                let planned: Value = serde_json::from_str(t).ok()?;
                serde_json::from_value(planned["required"].clone()).ok()
            }
            _ => None,
        })
        .collect()
}

#[test]
fn the_limit_is_the_processes() {
    for p in [
        process::MACHINED,
        process::FDM,
        process::RESIN,
        process::POWDER,
        process::METAL,
        process::SHEET_METAL,
    ] {
        assert_eq!(process::draft_angle_max_deg(p), 0.0, "{p}");
    }
    for p in [process::MOULDED, process::CAST] {
        assert_eq!(process::draft_angle_max_deg(p), 5.0, "{p}");
    }
}

#[test]
fn ftc07_draft_faces_are_dimensioned_when_machined_and_deferred_when_cast() {
    let Some(dir) = common::corpus_dir() else {
        return;
    };
    let p = part::load(&dir.join("nist/nist_ftc_07_asme1_rd.stp"), None).unwrap();
    let a = api::analyse(&p).unwrap();
    let input: Input = serde_json::from_value(a["dimensioning"].clone()).unwrap();
    let drafts = draft_faces(&input);
    for f in [16, 42, 83, 84, 166, 170, 171, 173, 201, 255, 263] {
        assert!(drafts.contains(&f), "face {f} is a draft face");
    }
    let on_draft = |faces: &[usize]| faces.iter().any(|f| drafts.contains(f));

    // Machined: the review locates every draft face along its normal (20 rows), beside the 4
    // rows on the 45 degree faces, each the exact distance between its parallel planes.
    let machined = required(&reviewed(&a, process::MACHINED));
    let rows = normal_rows(&machined);
    assert_eq!(rows.len(), 24);
    assert_eq!(rows.iter().filter(|(_, f)| on_draft(f)).count(), 20);
    for (id, nominal) in [
        ("dim:plane:42/to/plane:201/normal", 297.2528),
        ("dim:plane:83/to/plane:255.263/normal", 258.2047),
        ("dim:plane:83/to/plane:171/normal", 9.5173),
        ("dim:plane:84/to/plane:173/normal", 9.5173),
        ("dim:plane:84/to/plane:166.170/normal", 36.2767),
    ] {
        let (r, _) = rows
            .iter()
            .find(|(r, _)| r.id == id)
            .unwrap_or_else(|| panic!("machined: no {id}"));
        assert!((r.nominal - nominal).abs() < 1e-4, "{id}: {}", r.nominal);
        let Kind::Location { from, to, .. } = &r.kind else {
            unreachable!()
        };
        let measured = haecceity::measure::between(&p.part, &from.faces, &to.faces).unwrap();
        assert!((measured.distance - r.nominal).abs() < 1e-6, "{id}");
    }

    // Cast: no row locates a draft face; only the 45 degree rows stay.
    let cast = required(&reviewed(&a, process::CAST));
    let rows = normal_rows(&cast);
    assert_eq!(rows.len(), 4);
    assert!(!rows.iter().any(|(_, f)| on_draft(f)));

    // ... and the plan Specify asks for (the limit set from the process) defers every draft
    // face as an `inclined plane`, with its angle, so none is lost silently.
    let mut limited = input.clone();
    limited.policy.draft_angle_max_deg = process::draft_angle_max_deg(process::CAST);
    let (_, conveyed) = plan(&limited);
    let deferred: Vec<(BTreeSet<usize>, &str)> = conveyed
        .iter()
        .filter_map(|c| {
            let faces = c.id.strip_prefix("deferred:inclined plane:")?;
            Some((
                faces.split('.').map(|f| f.parse().unwrap()).collect(),
                c.why.as_str(),
            ))
        })
        .collect();
    for f in &drafts {
        assert!(
            deferred.iter().any(|(faces, _)| faces.contains(f)),
            "cast: draft face {f} is not deferred"
        );
    }
    for (face, angle) in [(201, "2.0"), (83, "1.0")] {
        let (_, why) = deferred
            .iter()
            .find(|(faces, _)| faces.contains(&face))
            .unwrap();
        assert!(
            why.contains(&format!(
                "inclined {angle}\u{b0} to the axis (a draft face)"
            )),
            "{why}"
        );
    }
    // Machined: no draft deferral at all.
    limited.policy.draft_angle_max_deg = process::draft_angle_max_deg(process::MACHINED);
    assert!(
        !plan(&limited)
            .1
            .iter()
            .any(|c| c.id.starts_with("deferred:inclined plane:"))
    );

    // The writer's upgrade of an old intent (no planner rows) plans with the same limit.
    let written = |process: &str| -> Vec<Required> { upgraded(&p, reviewed(&a, process)) };
    let machined = written(process::MACHINED);
    assert_eq!(
        normal_rows(&machined)
            .iter()
            .filter(|(_, f)| on_draft(f))
            .count(),
        20
    );
    let cast = written(process::CAST);
    assert!(!normal_rows(&cast).iter().any(|(_, f)| on_draft(f)));
}

/// #319: a cast part whose process only its file states (no answer in the intent) is upgraded at
/// Save with the file's process, as the review plans it. An old intent (no planner rows) that
/// located the draft faces, as rules before the draft limit did, is upgraded with the cast limit:
/// no draft face is located along its normal. Before, the writer's upgrade took only the
/// intent's own process, else machined, and wrote all 20.
#[test]
fn ftc07_old_intent_upgrade_takes_the_process_the_file_states() {
    let Some(dir) = common::corpus_dir() else {
        return;
    };
    let p = part::load(&dir.join("nist/nist_ftc_07_asme1_rd.stp"), None).unwrap();
    let a = api::analyse(&p).unwrap();
    let input: Input = serde_json::from_value(a["dimensioning"].clone()).unwrap();
    let drafts = draft_faces(&input);
    let on_draft = |faces: &[usize]| faces.iter().any(|f| drafts.contains(f));

    // A file that states the process (cast) and nothing else.
    let mut stating = reviewed(&a, process::CAST);
    stating.datums.clear();
    stating.requirements.clear();
    stating.general.clear();
    stating.part.retain(|key, _| key == process::INTENT_KEY);
    let (bytes, _) = writer::write_bytes(&p, &stating, None).unwrap();
    let cast = part::load_bytes("ftc07-cast.step", bytes).unwrap();
    let b = api::analyse(&cast).unwrap();
    assert_eq!(b["part"]["process"], json!(process::CAST));
    // The review of that file, with no process answer, plans no draft face.
    let all = rules::with_all_defaults(&b, &serde_json::Map::new()).unwrap();
    assert!(!all.contains_key("part.process"));
    let review = required(&api::preview(&b, &all).unwrap());
    assert!(!normal_rows(&review).iter().any(|(_, f)| on_draft(f)));

    // An old intent that locates the draft faces, with no process among its settings.
    let mut old = reviewed(&a, process::MACHINED);
    old.part.shift_remove(process::INTENT_KEY);
    old.binding = serde_json::to_value(&cast.binding).unwrap();
    let rows = upgraded(&cast, old);
    let normal = normal_rows(&rows);
    assert!(!normal.is_empty(), "the 45 degree rows are written");
    let located: Vec<&str> = normal
        .iter()
        .filter(|(_, f)| on_draft(f))
        .map(|(r, _)| r.id.as_str())
        .collect();
    assert!(
        located.is_empty(),
        "draft faces located along their normal: {located:?}"
    );
}
