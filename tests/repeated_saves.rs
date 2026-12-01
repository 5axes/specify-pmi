//! Saving a part again and again (quiddity#418): a save that changes one answer leaves the saved
//! views as they were. No numbered copies of "PMI callouts", and none left empty.

mod common;

use serde_json::{Value, json};
use specify_pmi::part::{LoadedPart, load, load_bytes};
use specify_pmi::pmi_scene::Scene;
use specify_pmi::writer::apply::apply;
use specify_pmi::{api, edits};

fn saved(loaded: &LoadedPart, list: Value) -> LoadedPart {
    let applied = apply(loaded, &edits::parse_value(list).unwrap())
        .unwrap_or_else(|f| panic!("refused: {f:#?}"));
    assert!(!applied.unchanged, "the save wrote nothing");
    load_bytes("saved.step", applied.bytes).unwrap()
}

/// The file's saved views: each one's name and how many graphics it shows.
fn views(loaded: &LoadedPart) -> Vec<(String, usize)> {
    let scene = Scene::new(loaded)
        .unwrap()
        .scene(loaded, None, None)
        .unwrap();
    scene["presentation"]["views"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            let name = v["name"].as_str().unwrap_or_default().to_string();
            (name, v["graphics"].as_array().map_or(0, Vec::len))
        })
        .collect()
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
