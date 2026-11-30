//! A saved answer to a general dimension follows its row when the reference it was measured
//! from moves: a datum given to another face, or a reference plane grown by a coplanar face.
//! The row is the same measurement (the same located feature or far plane, along the same
//! line), so the answer is re-expressed in the new row's terms, matched by faces and never by
//! the id's text. One no row, or more than one, could take is left open and reported.

mod common;

use serde_json::{Map, Value, json};
use specify_pmi::api;
use specify_pmi::part::load_bytes;
use specify_pmi::rules::{self, Intent};

fn analysis(name: &str) -> Value {
    api::analyse_file(&common::fixtures().join(format!("parts/{name}.step")), None).unwrap()
}

fn accepted(analysis: &Value) -> Map<String, Value> {
    let material = json!({"part.material": "6082-T6"});
    rules::with_all_defaults(analysis, material.as_object().unwrap()).unwrap()
}

fn general_ids(answers: &Map<String, Value>) -> Vec<&str> {
    let mut ids: Vec<_> = answers
        .keys()
        .map(String::as_str)
        .filter(|id| id.starts_with("length:planes:") || id.starts_with("location:holes:"))
        .collect();
    ids.sort_unstable();
    ids
}

fn question(analysis: &Value, answers: &Map<String, Value>, id: &str) -> rules::Question {
    api::questions(analysis, answers)
        .unwrap()
        .into_iter()
        .find(|q| q.id == id)
        .unwrap_or_else(|| panic!("no question {id}"))
}

fn general_row<'i>(intent: &'i Intent, id: &str) -> &'i Map<String, Value> {
    intent
        .general
        .iter()
        .find(|r| r.get("question") == Some(&json!(id)))
        .unwrap_or_else(|| panic!("no general row for {id}: {:#?}", intent.general))
}

fn distance(row: &Map<String, Value>) -> f64 {
    row["distance"].as_f64().unwrap()
}

fn unasked(intent: &Intent) -> Vec<(String, String)> {
    intent
        .requirements
        .iter()
        .filter(|r| r.get("kind") == Some(&json!(rules::UNASKED)))
        .map(|r| {
            (
                r["answer"].as_str().unwrap().to_string(),
                r["not_written_reason"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

#[test]
fn plate_answers_follow_datums_b_and_a_to_their_new_faces() {
    let analysis = analysis("plate");
    let mut answers = accepted(&analysis);
    assert_eq!(
        general_ids(&answers),
        [
            "length:planes:0-5",
            "length:planes:1-3",
            "length:planes:2-4",
            "location:holes:0-9",
            "location:holes:1-9"
        ]
    );
    assert_eq!(answers["location:holes:1-9"], "30 ±0.2 from B");
    assert_eq!(answers["length:planes:1-3"], "60 ±0.3 from B");
    assert_eq!(answers["length:planes:2-4"], "10 ±0.2 from face 4");
    answers.insert("datum.B".into(), json!([3]));
    answers.insert("datum.A".into(), json!([4]));

    // The hole is now located from face 3: the row is new, the measurement the same.
    let moved = question(&analysis, &answers, "location:holes:3-9");
    assert_eq!(moved.follows.as_deref(), Some("location:holes:1-9"));
    let qs = api::questions(&analysis, &answers).unwrap();
    let open: Vec<_> = rules::open_questions(&qs, &answers)
        .into_iter()
        .map(|q| q.id.as_str())
        .collect();
    assert!(open.is_empty(), "open: {open:?}");

    for intent in [
        rules::apply(&analysis, &answers).unwrap(),
        rules::apply_with_defaults(&analysis, &answers, true).unwrap(),
    ] {
        assert_eq!(unasked(&intent), []);
        let hole = general_row(&intent, "location:holes:3-9");
        assert_eq!(hole["reference"], json!([3]));
        assert_eq!(hole["faces"], json!([9]));
        // The ids that kept their faces take answers naming the old datum.
        common::assert_near(distance(general_row(&intent, "length:planes:1-3")), 60.0);
        common::assert_near(distance(general_row(&intent, "length:planes:2-4")), 10.0);
        common::assert_near(distance(general_row(&intent, "location:holes:0-9")), 50.0);
    }

    // And the file is written with them.
    let intent = rules::apply(&analysis, &answers).unwrap();
    let plate = common::fixtures().join("parts/plate.step");
    let (bytes, _) = common::whole_intent::write_bytes(
        std::fs::read(&plate).unwrap(),
        &[(intent, Some(answers.clone()))],
    )
    .unwrap();
    let back = api::analyse(&load_bytes("plate.step", bytes).unwrap()).unwrap();
    let rows = back["table"]["rows"].as_array().unwrap();
    for id in [
        "location:holes:3-9",
        "length:planes:1-3",
        "length:planes:2-4",
    ] {
        assert!(
            rows.iter().any(|r| r["id"] == id && r["state"] == "stated"),
            "{id} is not stated after writing"
        );
    }
}

#[test]
fn a_declined_row_stays_declined_when_its_reference_moves() {
    let analysis = analysis("plate");
    let mut answers = accepted(&analysis);
    answers.insert("location:holes:1-9".into(), json!("none"));
    answers.insert("datum.B".into(), json!([3]));
    let intent = rules::apply(&analysis, &answers).unwrap();
    assert!(
        !intent
            .general
            .iter()
            .any(|r| r.get("question") == Some(&json!("location:holes:3-9")))
    );
    assert_eq!(unasked(&intent), []);
}

#[test]
fn answers_more_than_one_row_could_take_stay_open_and_are_reported() {
    let analysis = analysis("general_locations_plate");
    let mut answers = accepted(&analysis);
    assert_eq!(answers["length:planes:1-21"], "74 ±0.3 from B");
    assert_eq!(answers["length:planes:1-8"], "17 ±0.2 from B");
    // An answer saved when B was face 8, parallel to face 1. A length's id does not say which
    // end it was measured from: face 21 from face 8, or face 8 from face 21.
    answers.insert("length:planes:8-21".into(), json!("57 ±0.3 from B"));
    answers.insert("datum.B".into(), json!([3]));
    // The rest follow; the two rows it could be do not guess.
    for (row, follows) in [
        ("length:planes:3-18", Some("length:planes:1-18")),
        ("length:planes:3-10", Some("length:planes:1-10")),
        ("length:planes:3-21", None),
        ("length:planes:3-8", None),
    ] {
        assert_eq!(
            question(&analysis, &answers, row).follows.as_deref(),
            follows,
            "{row}"
        );
    }
    match rules::apply(&analysis, &answers) {
        Err(rules::Error::Incomplete(e)) => {
            assert_eq!(e.missing, ["length:planes:3-21", "length:planes:3-8"])
        }
        other => panic!("{other:?}"),
    }

    answers.insert("length:planes:3-21".into(), json!("6 ±0.1 from B"));
    answers.insert("length:planes:3-8".into(), json!("none"));
    let intent = rules::apply(&analysis, &answers).unwrap();
    let mut reported = unasked(&intent);
    reported.sort();
    let mut expected = [
        (
            "length:planes:1-21",
            "is not asked: its reference has moved, and length:planes:3-21 now measures what \
             it measured, with its own answer",
        ),
        (
            "length:planes:1-8",
            "is not asked: its reference has moved, and length:planes:3-8 now measures what it \
             measured, with its own answer",
        ),
        (
            "length:planes:8-21",
            "is not asked: its reference has moved, and length:planes:3-21, length:planes:3-8 \
             each measure what it measured; answer the one meant",
        ),
    ]
    .map(|(id, why)| {
        (
            id.to_string(),
            format!("{id} {why}, so its answer was not written"),
        )
    });
    expected.sort();
    assert_eq!(reported, expected);
}

#[test]
fn an_answer_with_nothing_left_to_measure_is_reported() {
    let analysis = analysis("plate");
    let mut answers = accepted(&analysis);
    // Face 1 to face 4 (perpendicular): no row measures along that line.
    answers.insert("location:holes:4-9".into(), json!("5 ±0.2 from A"));
    let intent = rules::apply(&analysis, &answers).unwrap();
    assert_eq!(
        unasked(&intent),
        [(
            "location:holes:4-9".to_string(),
            "location:holes:4-9 is not asked: no general dimension now measures what it \
             measured, so its answer was not written"
                .to_string()
        )]
    );
}

#[test]
fn an_answer_follows_its_reference_plane_grown_by_a_coplanar_face() {
    // As a planner that took face 2 alone for the plane GRM-02's flats 2 and 6 share (mfcad
    // 10092's `length:planes:17-35` was `5.17-35` the same way). general_locations_plate's
    // 4-26.27 is no longer a row: its counterbore floor is conveyed by the depth.
    let analysis = analysis("GRM-02_shaft");
    let mut answers = accepted(&analysis);
    let value = answers.shift_remove("length:planes:2.6-10").unwrap();
    assert_eq!(value, "4.9 ±0.1 from faces 2, 6");
    answers.insert("length:planes:2-10".into(), value);
    assert_eq!(
        question(&analysis, &answers, "length:planes:2.6-10")
            .follows
            .as_deref(),
        Some("length:planes:2-10")
    );
    let intent = rules::apply(&analysis, &answers).unwrap();
    assert_eq!(unasked(&intent), []);
    common::assert_near(distance(general_row(&intent, "length:planes:2.6-10")), 4.9);
}

#[test]
fn an_edit_list_moving_datum_b_writes_the_hole_location_from_it() {
    let plate = common::fixtures().join("parts/plate.step");
    let part = specify_pmi::part::load(&plate, None).unwrap();
    let analysis = api::analyse(&part).unwrap();
    let mut fill = accepted(&analysis);
    fill.retain(|id, _| {
        id.starts_with("datum.") && id.len() == 7
            || id.starts_with("part.")
            || id == "location:holes:1-9"
    });
    fill.insert("datum.B".into(), json!([3]));
    let list = specify_pmi::edits::parse_value(json!({ "fill": fill })).unwrap();
    let output = specify_pmi::writer::apply::apply(&part, &list)
        .unwrap_or_else(|f| panic!("refused: {f:#?}"));
    let back = api::analyse(&load_bytes("plate.step", output.bytes).unwrap()).unwrap();
    let row = back["table"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "location:holes:3-9")
        .cloned();
    assert_eq!(
        row.as_ref().map(|r| &r["state"]),
        Some(&json!("stated")),
        "{row:?}; report {:?}",
        output.report
    );
}

#[test]
fn the_review_reviews_the_answer_under_its_new_id_and_reports_the_move() {
    let analysis = analysis("plate");
    let mut answers = accepted(&analysis);
    answers.insert("datum.B".into(), json!([3]));
    let review = api::review(&analysis, &answers).unwrap();
    assert_eq!(
        review["followed"],
        json!([{"from": "location:holes:1-9", "to": "location:holes:3-9", "value": "30 ±0.2 from B"}])
    );
    assert!(
        !review["open"]
            .as_array()
            .unwrap()
            .contains(&json!("location:holes:3-9"))
    );
    let (rekeyed, _) = rules::followed_answers(&analysis, &answers).unwrap();
    assert_eq!(rekeyed["location:holes:3-9"], "30 ±0.2 from B");
    assert_eq!(rekeyed["length:planes:1-3"], "60 ±0.3 from face 1");
    assert!(!rekeyed.contains_key("location:holes:1-9"));
    // Nothing moved: no `followed`.
    let review = api::review(&analysis, &accepted(&analysis)).unwrap();
    assert!(review.get("followed").is_none());
}

#[test]
fn a_stored_answer_is_resumed_under_its_rows_new_id() {
    let path = common::fixtures().join("parts/general_locations_plate.step");
    let analysis = analysis("general_locations_plate");
    let mut answers = accepted(&analysis);
    answers.insert("datum.B".into(), json!([3]));
    answers.insert("length:planes:1-21".into(), json!("none"));
    let intent = rules::apply(&analysis, &answers).unwrap();
    // Stored as given then: under the row's old id.
    let (bytes, _) = common::whole_intent::write_bytes(
        std::fs::read(&path).unwrap(),
        &[(intent, Some(answers.clone()))],
    )
    .unwrap();
    let back = api::analyse(&load_bytes("plate.step", bytes).unwrap()).unwrap();
    let resume = &back["resume"];
    assert_eq!(
        resume["followed"],
        json!([["length:planes:1-21", "length:planes:3-21"]]),
        "{resume:#}"
    );
    assert_eq!(resume["answers"]["length:planes:3-21"], "none");
    assert!(resume["answers"].get("length:planes:1-21").is_none());
    let row = back["table"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "length:planes:3-21")
        .cloned();
    assert_eq!(row.map(|r| r["state"].clone()), Some(json!("decided_none")));
}

#[test]
fn a_saved_none_the_file_now_states_is_dropped_saying_so() {
    // On the plate, B moved to face 3: the hole's location from face 3 is written by the
    // position scheme, so the file states location:holes:3-9, and the saved "none" for the row
    // as it was (location:holes:1-9) answers nothing now.
    let plate = common::fixtures().join("parts/plate.step");
    let analysis = analysis("plate");
    let mut answers = accepted(&analysis);
    answers.insert("datum.B".into(), json!([3]));
    answers.insert("location:holes:1-9".into(), json!("none"));
    let intent = rules::apply(&analysis, &answers).unwrap();
    let (bytes, _) = common::whole_intent::write_bytes(
        std::fs::read(&plate).unwrap(),
        &[(intent, Some(answers.clone()))],
    )
    .unwrap();
    let back = api::analyse(&load_bytes("plate.step", bytes).unwrap()).unwrap();
    let dropped = back["resume"]["dropped_answers"].as_array().unwrap();
    let entry = dropped
        .iter()
        .find(|d| d["id"] == "location:holes:1-9")
        .unwrap_or_else(|| panic!("{dropped:#?}"));
    let reason = entry["reason"].as_str().unwrap();
    assert!(
        reason.starts_with("its question is not asked: the file now states location:holes:3-9 (")
            && reason.ends_with("so the saved location:holes:1-9 = 'none' no longer applies"),
        "{reason}"
    );
}
