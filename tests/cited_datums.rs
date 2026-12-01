//! A datum is identified only when a tolerance refers to it (ISO 5459, ASME Y14.5). On a turned
//! part the shoulder B is proposed only while something cites it, decided afresh from the
//! answers each time; a B the person chose stays, and is noted when nothing uses it.
mod common;

use serde_json::{Map, Value, json};
use specify_pmi::api;
use specify_pmi::problems::problems;
use specify_pmi::rules::{Question, apply_with_defaults, questions};

fn thumbwheel() -> (specify_pmi::part::LoadedPart, Value) {
    let loaded = specify_pmi::part::load(
        &common::fixtures().join("parts/GRM-03_thumbwheel_drive_screw.step"),
        None,
    )
    .unwrap();
    let a = api::analyse(&loaded).unwrap();
    (loaded, a)
}

/// string_post from the corpus, analysed now; None without the corpus.
fn string_post() -> Option<Value> {
    let root = common::corpus_dir()?;
    Some(api::analyse_file(&root.join("gramel/string_post.step"), None).unwrap())
}

fn answers(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn q<'a>(qs: &'a [Question], id: &str) -> &'a Question {
    qs.iter()
        .find(|q| q.id == id)
        .unwrap_or_else(|| panic!("missing {id}"))
}

fn b_default(a: &Value, given: &Map<String, Value>) -> Value {
    q(&questions(a, given).unwrap(), "datum.B")
        .default
        .clone()
        .unwrap()
}

fn unused_b(a: &Value, given: &Map<String, Value>) -> bool {
    problems(a, given).unwrap().iter().any(|p| {
        p["message"]
            .as_str()
            .unwrap()
            .starts_with("No geometric tolerance refers to datum B")
    })
}

/// The reviewer's thumbwheel answers: A on the plain Ø5 seat, the coaxial M2 positioned, the
/// Ø4 a fit, the Ø3 an M3 thread, the Ø10 knurled.
fn thumbwheel_answers() -> Map<String, Value> {
    answers(json!({
        "part.material": "Steel",
        "part.locating": "position tolerances",
        "datum.A": [2],
        "hole.function:holes:14.15": "tapped:M2",
        "hole.full_thread:holes:14.15": "6.5",
        "hole.position:holes:14.15": "0.1",
        "diameter.fit:turned_steps:12": "h6",
        "diameter.fit:turned_steps:6": "thread:M3",
        "diameter.fit:turned_steps:3": "knurl:straight"
    }))
}

#[test]
fn a_thumbwheel_whose_only_position_is_coaxial_gets_no_shoulder_datum() {
    let (loaded, a) = thumbwheel();
    let given = thumbwheel_answers();
    let qs = questions(&a, &given).unwrap();
    // The shoulder is still the candidate, and still asked, but not proposed.
    let ctx = specify_pmi::rules::records::Ctx::new(&a).unwrap();
    assert_eq!(ctx.default_datums_with(&given).unwrap().1, [0]);
    let b = q(&qs, "datum.B");
    assert_eq!(b.default, Some(json!([])));
    assert!(b.basis.contains("No tolerance refers to a shoulder datum"));
    assert!(!qs.iter().any(|q| q.id == "datum.B.control"));
    assert_eq!(
        q(&qs, "hole.position:holes:14.15").frame.as_deref(),
        Some("A")
    );
    let found = problems(&a, &given).unwrap();
    assert!(!unused_b(&a, &given), "{found:#?}");
    assert!(
        found
            .iter()
            .all(|p| !p["message"].as_str().unwrap().contains("nothing locates")),
        "{found:#?}"
    );

    // Save: A alone, the M2 positioned from it, the turned diameters as answered, and the
    // axial lengths still planned, from the end face the M2 enters.
    let intent = apply_with_defaults(&a, &given, true).unwrap();
    let letters: Vec<&Value> = intent.datums.iter().map(|d| &d["letter"]).collect();
    assert_eq!(letters, [&json!("A")]);
    assert_eq!(intent.datums[0]["faces"], json!([2]));
    let position = intent
        .requirements
        .iter()
        .find(|r| r["kind"] == "position")
        .unwrap();
    assert_eq!(position["datums"], json!(["A"]));
    common::assert_near(position["tolerance"].as_f64().unwrap(), 0.1);
    for kind in ["thread", "knurl"] {
        assert!(
            intent.requirements.iter().any(|r| r["kind"] == kind),
            "{kind}: {:#?}",
            intent.requirements
        );
    }
    assert!(
        intent
            .requirements
            .iter()
            .any(|r| r["kind"] == "size" && r["fit"] == "h6" && r["faces"] == json!([12]))
    );
    let lengths: Vec<&Map<String, Value>> = intent
        .general
        .iter()
        .filter(|r| r["kind"] == "location")
        .collect();
    // Every axial face but the reference (13) is placed: 0, 4, 7, 10 and 11.
    let mut placed: Vec<i64> = lengths
        .iter()
        .map(|r| {
            assert_eq!(r["reference"], json!([13]));
            r["faces"][0].as_i64().unwrap()
        })
        .collect();
    placed.sort_unstable();
    assert_eq!(placed, [0, 4, 7, 10, 11], "{:#?}", intent.general);
    let (bytes, _) = specify_pmi::writer::write_bytes(&loaded, &intent, None).unwrap();
    let reread = specify_pmi::part::load_bytes("thumbwheel.step", bytes).unwrap();
    let back = api::analyse(&reread).unwrap();
    let datums: Vec<&Value> = back["existing"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "datum")
        .collect();
    assert_eq!(datums.len(), 1, "{datums:#?}");
    assert_eq!(datums[0]["type"], "A");
}

#[test]
fn a_tolerance_citing_the_shoulder_brings_it_back_whenever_it_is_given() {
    let (_, a) = thumbwheel();
    let mut given = thumbwheel_answers();
    assert_eq!(b_default(&a, &given), json!([]));
    // A tolerance on the shoulder refers to A, not to the shoulder as a datum: no B.
    given.insert(
        "extra.square".into(),
        json!({"faces": [0], "kind": "perpendicularity", "value": "0.02", "datums": ["A"]}),
    );
    assert_eq!(b_default(&a, &given), json!([]));
    // The end face held parallel to the shoulder cites it: B is proposed, after the datums
    // step was answered, and used.
    given.insert(
        "extra.end".into(),
        json!({"faces": [13], "kind": "parallelism", "value": "0.05", "datums": ["B"]}),
    );
    assert_eq!(b_default(&a, &given), json!([0]));
    assert!(!unused_b(&a, &given));
    let intent = apply_with_defaults(&a, &given, true).unwrap();
    let letters: Vec<&Value> = intent.datums.iter().map(|d| &d["letter"]).collect();
    assert_eq!(letters, [&json!("A"), &json!("B")]);
    // Taken away again, B goes with it.
    given.remove("extra.end");
    assert_eq!(b_default(&a, &given), json!([]));
}

#[test]
fn an_off_axis_position_proposes_the_shoulder_and_answering_one_late_brings_it() {
    let Some(a) = string_post() else {
        return;
    };
    // holes:5 is off the axis: its position is from A|B, so B is proposed.
    let qs = questions(&a, &Map::new()).unwrap();
    assert_eq!(q(&qs, "datum.B").default, Some(json!([8])));
    assert_eq!(
        q(&qs, "hole.position:holes:5").frame.as_deref(),
        Some("A|B")
    );
    assert!(!unused_b(&a, &Map::new()));
    // Left to the general tolerance it has no position: nothing cites B, which is not proposed.
    let mut given = answers(json!({"datum.A": [0], "hole.function:holes:5": "general"}));
    let qs = questions(&a, &given).unwrap();
    assert_eq!(q(&qs, "datum.B").default, Some(json!([])));
    assert!(!qs.iter().any(|q| q.id == "hole.position:holes:5"));
    assert!(!unused_b(&a, &given));
    // Its function answered after the datums: the position cites B, so B is proposed again.
    let function = q(
        &questions(&a, &Map::new()).unwrap(),
        "hole.function:holes:5",
    )
    .default
    .clone()
    .unwrap();
    assert_ne!(function, json!("general"));
    given.insert("hole.function:holes:5".into(), function);
    let qs = questions(&a, &given).unwrap();
    assert_eq!(q(&qs, "datum.B").default, Some(json!([8])));
    assert_eq!(
        q(&qs, "hole.position:holes:5").frame.as_deref(),
        Some("A|B")
    );
    // Its position declined: B is not proposed.
    given.insert("hole.position:holes:5".into(), json!("none"));
    assert_eq!(b_default(&a, &given), json!([]));
}

#[test]
fn a_shoulder_the_person_chose_stays_and_is_noted_when_nothing_uses_it() {
    let (_, a) = thumbwheel();
    let mut given = thumbwheel_answers();
    given.insert("datum.B".into(), json!([0]));
    let qs = questions(&a, &given).unwrap();
    assert_eq!(q(&qs, "datum.B").default, Some(json!([0])));
    assert!(q(&qs, "datum.B").basis.contains("perpendicular to A"));
    assert!(unused_b(&a, &given));
}

#[test]
fn plus_minus_turned_parts_keep_the_shoulder_as_their_origin() {
    let (_, a) = thumbwheel();
    let mut given = thumbwheel_answers();
    given.insert("part.locating".into(), json!("± dimensions"));
    given.remove("hole.position:holes:14.15");
    assert_eq!(b_default(&a, &given), json!([0]));
}

// The file's table offers what the questions do: an uncited B is suggested empty there too, so
// accepting every suggestion writes the lengths it offers (each planned without B).
#[test]
fn the_table_suggests_no_uncited_shoulder_and_its_suggestions_all_write() {
    let (loaded, a) = thumbwheel();
    let rows = a["table"]["rows"].as_array().unwrap();
    let b = rows.iter().find(|r| r["id"] == "datum.B").unwrap();
    assert_eq!(b["suggestion"], json!([]), "{b}");
    let offered: Vec<Value> = rows
        .iter()
        .filter(|r| r["state"] == "gap" && !r["suggestion"].is_null())
        .map(|r| r["id"].clone())
        .collect();
    let lengths: Vec<&Value> = offered
        .iter()
        .filter(|id| id.as_str().unwrap().starts_with("length:"))
        .collect();
    assert_eq!(lengths.len(), 5, "{offered:?}");
    let written = common::apply_edits(
        &loaded,
        json!({"fill": {"part.material": "Steel"}, "accept_suggestions": offered}),
    );
    let back =
        api::analyse(&specify_pmi::part::load_bytes("t.step", written.bytes).unwrap()).unwrap();
    let rows = back["table"]["rows"].as_array().unwrap();
    for id in lengths {
        let row = rows.iter().find(|r| &r["id"] == id).unwrap();
        assert_eq!(row["state"], "stated", "{row}");
    }
}

/// Taking the defaults while nothing cites the shoulder stores no datum B: the empty B is a
/// suggestion, not a choice, so a position that comes to cite the shoulder brings B back. A B
/// the person empties is their choice and stays none.
#[test]
fn an_accepted_uncited_shoulder_comes_back_when_a_position_later_cites_it() {
    let Some(a) = string_post() else {
        return;
    };
    let function = q(
        &questions(&a, &Map::new()).unwrap(),
        "hole.function:holes:5",
    )
    .default
    .clone()
    .unwrap();
    // Accepted with holes:5 left to the general tolerance: nothing cites B.
    let mut accepted = specify_pmi::rules::with_all_defaults(
        &a,
        &answers(json!({"datum.A": [0], "hole.function:holes:5": "general"})),
    )
    .unwrap();
    assert!(!accepted.contains_key("datum.B"), "{accepted:?}");
    // Its function answered later: its position is from A|B, so B is the shoulder 8.
    accepted.insert("hole.function:holes:5".into(), function.clone());
    let full = |given: &Map<String, Value>| {
        specify_pmi::rules::preview(
            &a,
            &specify_pmi::rules::with_all_defaults(&a, given).unwrap(),
        )
        .unwrap()
    };
    let intent = full(&accepted);
    let b: Vec<&Value> = intent
        .datums
        .iter()
        .filter(|d| d["letter"] == "B")
        .map(|d| &d["faces"])
        .collect();
    assert_eq!(b, [&json!([8])]);
    let position = intent
        .requirements
        .iter()
        .find(|r| r["kind"] == "position" && r["feature"] == "holes:5")
        .unwrap();
    assert_eq!(position["datums"], json!(["A", "B"]));
    // A B the person empties stays none: the position is then from A alone.
    let removed =
        answers(json!({"datum.A": [0], "datum.B": [], "hole.function:holes:5": function}));
    let intent = full(&removed);
    assert!(intent.datums.iter().all(|d| d["letter"] != "B"));
    // Its question says why nothing is measured from B: it was removed, not that nothing would.
    let basis = q(&questions(&a, &removed).unwrap(), "datum.B")
        .basis
        .clone();
    assert!(basis.starts_with("Datum B was removed"), "{basis}");
}

/// The thumbwheel accepted (nothing cites its shoulder), saved and reopened: its file states
/// datum A only. An end face then held parallel to the shoulder brings the shoulder as B, and
/// both are written.
#[test]
fn a_saved_thumbwheel_takes_the_shoulder_as_b_when_a_tolerance_later_cites_it() {
    let (loaded, a) = thumbwheel();
    let accepted = specify_pmi::rules::with_all_defaults(&a, &thumbwheel_answers()).unwrap();
    assert!(!accepted.contains_key("datum.B"), "{accepted:?}");
    let intent = api::apply(&a, &accepted, true).unwrap();
    let bytes =
        common::whole_intent::write_bytes(loaded.bytes.to_vec(), &[(intent, Some(accepted))])
            .unwrap()
            .0;
    let reopened = specify_pmi::part::load_bytes("GRM-03.step", bytes).unwrap();
    let back = api::analyse(&reopened).unwrap();
    let mut stored = api::with_stored(&back, &Map::new());
    // Reopened, nothing cites the shoulder yet: B is asked empty.
    assert_eq!(b_default(&back, &stored), json!([]));
    stored.insert(
        "extra.end".into(),
        json!({"faces": [13], "kind": "parallelism", "value": "0.05", "datums": ["B"]}),
    );
    assert_eq!(b_default(&back, &stored), json!([0]));
    let again = api::apply(&back, &stored, true).unwrap();
    let letters: Vec<&Value> = again.datums.iter().map(|d| &d["letter"]).collect();
    assert_eq!(letters, [&json!("A"), &json!("B")]);
    let parallelism = again
        .requirements
        .iter()
        .find(|r| r["kind"] == "parallelism")
        .unwrap();
    assert_eq!(parallelism["datums"], json!(["B"]));
    assert!(
        parallelism.get("not_written_reason").is_none(),
        "{parallelism:?}"
    );
    let all = specify_pmi::rules::with_all_defaults(&back, &stored).unwrap();
    let bytes = common::whole_intent::write_bytes(reopened.bytes.to_vec(), &[(again, Some(all))])
        .unwrap()
        .0;
    let written =
        api::analyse(&specify_pmi::part::load_bytes("GRM-03.step", bytes).unwrap()).unwrap();
    let kinds: Vec<&Value> = written["existing"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| &e["type"])
        .collect();
    assert!(
        kinds
            .iter()
            .any(|k| k.as_str().is_some_and(|k| k.contains("arallel"))),
        "{kinds:?}"
    );
}
