//! A counterbored hole's bore size is written on the bore alone (#372): the ⌀22 of the editor's
//! sample plate (text-to-cad's mounting plate) is not on the ⌀32 counterbore's cylinder, and the
//! counterbore's own ⌀32 stays on that cylinder (the rc.2 step-stage rule).

mod common;

use serde_json::{Value, json};
use specify_pmi::part::{load, load_bytes};
use specify_pmi::writer::apply::apply;
use specify_pmi::{api, edits};

fn faces(value: &Value) -> Vec<u64> {
    let mut out: Vec<u64> = value
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_u64().unwrap())
        .collect();
    out.sort_unstable();
    out
}

#[test]
fn a_counterbored_holes_bore_size_is_on_its_bore_alone() {
    let bare = load(
        &common::fixtures().join("parts/counterbored_plate.step.gz"),
        None,
    )
    .unwrap();
    let analysis = api::analyse(&bare).unwrap();
    let hole = analysis["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["family"] == "holes" && f["record"]["cbore"].is_object())
        .expect("the plate has a counterbored hole");
    let bore = faces(&hole["record"]["bore_faces"]);
    let counterbore = faces(&hole["record"]["cbore"]["faces"]);
    let (d, cbore_d) = (
        hole["record"]["diameter"].as_f64().unwrap(),
        hole["record"]["cbore"]["diameter"].as_f64().unwrap(),
    );
    let suggested: Vec<&str> = analysis["table"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["state"] == "gap" && !r["suggestion"].is_null())
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    let list =
        json!({"fill": {"part.material": "Aluminium 6082-T6"}, "accept_suggestions": suggested});
    let written = apply(&bare, &edits::parse_value(list).unwrap())
        .unwrap_or_else(|f| panic!("refused: {f:#?}"));
    let saved = load_bytes("saved.step", written.bytes).unwrap();
    let stated = api::analyse(&saved).unwrap();
    let diameters: Vec<(f64, Vec<u64>)> = stated["existing"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| {
            e["kind"] == "dimension" && e["type"].as_str().is_some_and(|t| t.contains("Diameter"))
        })
        .map(|e| (e["value"].as_f64().unwrap(), faces(&e["faces"])))
        .collect();
    let on = |nominal: f64| {
        diameters
            .iter()
            .filter(|(v, _)| (v - nominal).abs() < 1e-6)
            .map(|(_, f)| f.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        on(d),
        vec![bore.clone()],
        "the ⌀{d} bore size is on the bore {bore:?} alone: {diameters:?}"
    );
    assert_eq!(
        on(cbore_d),
        vec![counterbore.clone()],
        "the ⌀{cbore_d} counterbore size is on its own cylinder {counterbore:?}: {diameters:?}"
    );
}
