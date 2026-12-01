//! Saving a part again and again (quiddity#418): a save that changes one answer leaves the saved
//! views as they were. No numbered copies of "PMI callouts", and none left empty.

mod common;

use serde_json::{Value, json};
use specify_pmi::part::{LoadedPart, load, load_bytes};
use specify_pmi::writer::apply::apply;
use specify_pmi::{api, edits};

fn saved(loaded: &LoadedPart, list: Value) -> LoadedPart {
    let applied = apply(loaded, &edits::parse_value(list).unwrap())
        .unwrap_or_else(|f| panic!("refused: {f:#?}"));
    assert!(!applied.unchanged, "the save wrote nothing");
    load_bytes("saved.step", applied.bytes).unwrap()
}

/// The file's saved views, as the file states them: each one's name and how many items its
/// draughting model shows. Read from the STEP records, not Specify's scene, which lays out again
/// what it wrote.
fn views(loaded: &LoadedPart) -> Vec<(String, usize)> {
    let text = String::from_utf8_lossy(&loaded.bytes).to_string();
    let mut out: Vec<(String, usize)> = text
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once("=DRAUGHTING_MODEL('")?;
            let (name, rest) = rest.split_once("',(")?;
            let (items, _) = rest.split_once(')')?;
            Some((
                name.to_string(),
                items.split(',').filter(|i| !i.trim().is_empty()).count(),
            ))
        })
        .collect();
    out.sort();
    out
}

fn surface_finish(loaded: &LoadedPart) -> String {
    let analysis = api::analyse(loaded).unwrap();
    let row = analysis["table"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "part.surface_finish")
        .cloned()
        .unwrap();
    assert_eq!(row["state"], "stated", "{row}");
    row["value"].as_str().unwrap().to_string()
}

#[test]
fn changing_one_answer_three_times_leaves_the_saved_views_as_they_were() {
    let bare = load(&common::fixtures().join("parts/plate.step"), None).unwrap();
    let analysis = api::analyse(&bare).unwrap();
    let suggested: Vec<&str> = analysis["table"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["state"] == "gap" && !r["suggestion"].is_null())
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    let mut file = saved(
        &bare,
        json!({"fill": {"part.material": "Aluminium 6082-T6"}, "accept_suggestions": suggested}),
    );
    let first = views(&file);
    assert!(
        first.iter().any(|(_, graphics)| *graphics > 0),
        "the first save draws its callouts: {first:?}"
    );
    let mut was = surface_finish(&file);
    for to in ["Ra 1.6", "Ra 0.8", "Ra 3.2"] {
        file = saved(
            &file,
            json!({"change": {"part.surface_finish": {"to": to, "expect": was}}}),
        );
        assert_eq!(surface_finish(&file), to);
        assert_eq!(
            views(&file),
            first,
            "after changing the surface finish to {to}"
        );
        was = to.to_string();
    }
}
