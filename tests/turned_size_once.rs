//! A turned diameter answered with a fit, a thread or a knurl is stated once: the answer, with
//! no General size beside it (specify-pmi #340), before Save, in the file read back, and when
//! that file is saved again. An unanswered turned diameter keeps its General size.
mod common;

use serde_json::{Map, Value, json};
use specify_pmi::api;
use specify_pmi::part::{LoadedPart, load, load_bytes};
use specify_pmi::rules::Intent;

fn grm03() -> LoadedPart {
    load(
        &common::fixtures().join("parts/GRM-03_thumbwheel_drive_screw.step"),
        None,
    )
    .unwrap()
}

fn answers() -> Map<String, Value> {
    json!({
        "part.locating": "position tolerances",
        "part.material": "Brass CZ121",
        "part.general_tolerance": "ISO 2768-m",
        "datum.A": [2],
        "datum.B": [0],
        "hole.function:holes:14.15": "tapped:M2",
        "hole.full_thread:holes:14.15": "6.5",
        "hole.position:holes:14.15": "0.1",
        "diameter.fit:turned_steps:12": "h6",
        "diameter.fit:turned_steps:6": "thread:M3",
        "diameter.fit:turned_steps:3": "knurl:straight",
    })
    .as_object()
    .unwrap()
    .clone()
}

/// The size rows of `intent` on `face`, as (tolerance fit or "general", nominal).
fn sizes_on(intent: &Intent, face: u64) -> Vec<(String, f64)> {
    intent
        .requirements
        .iter()
        .chain(&intent.general)
        .filter(|r| r["kind"] == "size" && r["faces"] == json!([face]))
        .map(|r| {
            let how = if r.get("general") == Some(&json!(true)) {
                "general".to_string()
            } else {
                r["fit"].as_str().unwrap_or("explicit").to_string()
            };
            (how, r["nominal"].as_f64().unwrap())
        })
        .collect()
}

fn kinds_on(intent: &Intent, face: u64) -> Vec<String> {
    intent
        .requirements
        .iter()
        .chain(&intent.general)
        .filter(|r| r["faces"] == json!([face]))
        .map(|r| r["kind"].as_str().unwrap().to_string())
        .collect()
}

/// The planned intent states each answered turned diameter once.
fn check_answered(intent: &Intent, case: &str) {
    let fit = sizes_on(intent, 12);
    assert_eq!(fit.len(), 1, "{case}: ⌀4 h6 once: {fit:?}");
    assert_eq!(fit[0].0, "h6", "{case}");
    assert!(common::near(fit[0].1, 4.0), "{case}: {fit:?}");
    // The thread and the knurl state their own major diameters: no size beside them.
    assert_eq!(sizes_on(intent, 6), vec![], "{case}: M3 thread");
    assert_eq!(sizes_on(intent, 3), vec![], "{case}: knurl");
    assert!(
        kinds_on(intent, 6).contains(&"thread".to_string()),
        "{case}"
    );
    assert!(kinds_on(intent, 3).contains(&"knurl".to_string()), "{case}");
}

/// The texts of the stated requirements on a feature table row of the file read back: what the
/// review panel shows for the row, joined.
fn row_texts(analysis: &Value, id: &str) -> Vec<String> {
    let row = analysis["table"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .unwrap_or_else(|| panic!("no row {id}"));
    row["requirements"]
        .as_array()
        .unwrap_or_else(|| panic!("{id} states nothing: {row}"))
        .iter()
        .map(|r| r["text"].as_str().unwrap().to_string())
        .collect()
}

fn check_written(analysis: &Value, case: &str) {
    assert_eq!(
        row_texts(analysis, "diameter.fit:turned_steps:12"),
        ["⌀4 h6"],
        "{case}"
    );
    assert_eq!(
        row_texts(analysis, "diameter.fit:turned_steps:6"),
        ["M3×0.5-6g; 20 THREAD LENGTH"],
        "{case}"
    );
    assert_eq!(
        row_texts(analysis, "diameter.fit:turned_steps:3"),
        ["straight knurl, pitch 1 mm, major ⌀10 mm"],
        "{case}"
    );
    // The unanswered ⌀6 keeps its General size.
    assert_eq!(
        row_texts(analysis, "diameter.fit:turned_steps:9"),
        ["⌀6"],
        "{case}"
    );
    let sizes: Vec<_> = analysis["existing"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["type"] == "Size_Diameter")
        .map(|r| (r["faces"].clone(), r["text"].clone()))
        .collect();
    // One size per diameter: the h6 on 12, the General ⌀6 on 9, and datum A's own ⌀5 on 2 (a datum
    // feature of size, written since #339); none under the M3 thread (6) or the knurl (3).
    assert_eq!(
        sizes,
        [
            (json!([12]), json!("⌀4 h6")),
            (json!([2]), json!("⌀5")),
            (json!([9]), json!("⌀6"))
        ],
        "{case}"
    );
}

#[test]
fn an_answered_turned_diameter_is_stated_once() {
    let part = grm03();
    let analysis = api::analyse(&part).unwrap();
    let answers = answers();

    // Before Save: the preview of the answers so far.
    check_answered(&api::preview(&analysis, &answers).unwrap(), "preview");

    // Saved with every default taken: the unanswered ⌀6 has its General size.
    let intent = api::apply(&analysis, &answers, true).unwrap();
    check_answered(&intent, "apply");
    assert_eq!(sizes_on(&intent, 9), vec![("general".to_string(), 6.0)]);
    let bytes = common::whole_intent::write_bytes(part.bytes.to_vec(), &[(intent, Some(answers))])
        .unwrap()
        .0;
    let reopened = load_bytes("GRM-03.step", bytes).unwrap();
    let back = api::analyse(&reopened).unwrap();
    check_written(&back, "read back");

    // Saved again from the file alone: its fit, thread and knurl still add no General size.
    let stored = api::with_stored(&back, &Map::new());
    let again = api::apply(&back, &stored, true).unwrap();
    // The file states all four diameters: nothing more is planned on them.
    for face in [12, 6, 3, 9] {
        assert_eq!(sizes_on(&again, face), vec![], "reapply: face {face}");
    }
    let bytes =
        common::whole_intent::write_bytes(reopened.bytes.to_vec(), &[(again, Some(stored))])
            .unwrap()
            .0;
    check_written(
        &api::analyse(&load_bytes("GRM-03.step", bytes).unwrap()).unwrap(),
        "saved again",
    );
}
