//! The rule for datum B on a turned part, one test per cell of the table in #349's description:
//! rows are the bare plan, the table's suggestions, the edit-list Save and a file saved before;
//! columns are when B is suggested, defaulted, kept and refused, and where its face comes from.
//! The GRM-03 thumbwheel: seat axis A on face 2, shoulder face 0 (its candidate B), end face 13.
//! The plate (prismatic) carries the toleranced-face cell, which holds for every datum letter.
mod common;

use serde_json::{Map, Value, json};
use specify_pmi::api;
use specify_pmi::edits::{self, Failure};
use specify_pmi::part::{LoadedPart, load, load_bytes};
use specify_pmi::problems::problems;
use specify_pmi::rules::{Question, preview, questions, with_all_defaults};
use specify_pmi::writer::apply::{Applied, apply};

fn fixture(name: &str) -> LoadedPart {
    load(&common::fixtures().join(name), None).unwrap()
}

fn thumbwheel() -> LoadedPart {
    fixture("parts/GRM-03_thumbwheel_drive_screw.step")
}

fn map(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

/// The reviewer's thumbwheel answers: A on the plain Ø5 seat, the coaxial M2 positioned (from A
/// alone), so nothing cites the shoulder.
fn answers() -> Map<String, Value> {
    map(json!({
        "part.material": "Steel",
        "part.locating": "position tolerances",
        "datum.A": [2],
        "hole.function:holes:14.15": "tapped:M2",
        "hole.full_thread:holes:14.15": "6.5",
        "hole.position:holes:14.15": "0.1",
    }))
}

/// The end face held parallel to the shoulder: it cites B.
fn end() -> Value {
    json!({"faces": [13], "kind": "parallelism", "value": "0.05", "datums": ["B"]})
}

fn with(mut base: Map<String, Value>, more: Value) -> Map<String, Value> {
    base.extend(map(more));
    base
}

fn q<'a>(qs: &'a [Question], id: &str) -> Option<&'a Question> {
    qs.iter().find(|q| q.id == id)
}

fn b_default(a: &Value, given: &Map<String, Value>) -> Option<Value> {
    q(&questions(a, given).unwrap(), "datum.B").and_then(|q| q.default.clone())
}

fn letters(intent: &specify_pmi::rules::Intent) -> Vec<String> {
    intent
        .datums
        .iter()
        .map(|d| d["letter"].as_str().unwrap().to_string())
        .collect()
}

fn warned(a: &Value, given: &Map<String, Value>, text: &str) -> bool {
    problems(a, given)
        .unwrap()
        .iter()
        .any(|p| p["message"].as_str().unwrap().contains(text))
}

fn applied(loaded: &LoadedPart, list: Value) -> Applied {
    apply(loaded, &edits::parse_value(list).unwrap()).unwrap_or_else(|f| panic!("refused: {f:#?}"))
}

fn refused(loaded: &LoadedPart, list: Value) -> Vec<Failure> {
    match apply(loaded, &edits::parse_value(list).unwrap()) {
        Ok(a) => panic!("applied: {:?}", a.report),
        Err(f) => f,
    }
}

fn reload(bytes: &[u8]) -> LoadedPart {
    load_bytes("saved.step", bytes.to_vec()).unwrap()
}

fn row(analysis: &Value, id: &str) -> Option<Value> {
    analysis["table"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .cloned()
}

fn offered(loaded: &LoadedPart) -> Vec<Value> {
    api::analyse(loaded).unwrap()["table"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["state"] == "gap" && !r["suggestion"].is_null())
        .map(|r| r["id"].clone())
        .collect()
}

/// A saved thumbwheel: `first` as an edit list on the bare part.
fn saved(first: Value) -> LoadedPart {
    reload(&applied(&thumbwheel(), first).bytes)
}

// ---- Row 1: the bare plan (questions, preview, with_all_defaults, apply) ----

#[test]
fn bare_suggested_uncited_b_is_asked_empty_saying_why() {
    let a = api::analyse(&thumbwheel()).unwrap();
    let qs = questions(&a, &answers()).unwrap();
    let b = q(&qs, "datum.B").unwrap();
    assert_eq!(b.default, Some(json!([])));
    assert!(
        b.basis
            .starts_with("No tolerance refers to a shoulder datum"),
        "{}",
        b.basis
    );
}

#[test]
fn bare_suggested_cited_b_is_the_shoulder() {
    let a = api::analyse(&thumbwheel()).unwrap();
    // Cited by an added requirement; in ± mode the shoulder is a measurement origin anyway.
    assert_eq!(
        b_default(&a, &with(answers(), json!({"extra.end": end()}))),
        Some(json!([0]))
    );
    let plus_minus = with(answers(), json!({"part.locating": "± dimensions"}));
    assert_eq!(b_default(&a, &plus_minus), Some(json!([0])));
}

#[test]
fn bare_defaulted_stores_the_shoulder_when_cited_and_nothing_when_not() {
    let a = api::analyse(&thumbwheel()).unwrap();
    assert!(
        !with_all_defaults(&a, &answers())
            .unwrap()
            .contains_key("datum.B")
    );
    let cited = with_all_defaults(&a, &with(answers(), json!({"extra.end": end()}))).unwrap();
    assert_eq!(cited["datum.B"], json!([0]));
}

#[test]
fn bare_kept_a_person_s_b_and_a_person_s_removal() {
    let a = api::analyse(&thumbwheel()).unwrap();
    // Faces given are kept, and noted while nothing cites them.
    let given = with(answers(), json!({"datum.B": [0]}));
    let intent = preview(&a, &with_all_defaults(&a, &given).unwrap()).unwrap();
    assert_eq!(letters(&intent), ["A", "B"]);
    assert!(warned(
        &a,
        &given,
        "No geometric tolerance refers to datum B"
    ));
    // Emptied, B stays removed even when something cites it, and its question says so.
    let removed = with(answers(), json!({"datum.B": [], "extra.end": end()}));
    let intent = preview(&a, &with_all_defaults(&a, &removed).unwrap()).unwrap();
    assert_eq!(letters(&intent), ["A"]);
    let basis = q(&questions(&a, &removed).unwrap(), "datum.B")
        .unwrap()
        .basis
        .clone();
    assert!(basis.starts_with("Datum B was removed"), "{basis}");
}

#[test]
fn bare_refused_a_requirement_citing_a_removed_b_is_not_written_and_said() {
    let a = api::analyse(&thumbwheel()).unwrap();
    let removed = with(answers(), json!({"datum.B": [], "extra.end": end()}));
    let intent = preview(&a, &with_all_defaults(&a, &removed).unwrap()).unwrap();
    assert!(
        !intent
            .requirements
            .iter()
            .any(|r| r.get("question") == Some(&json!("extra.end")))
    );
    assert!(warned(
        &a,
        &removed,
        "measured from datum B, which has no faces yet"
    ));
}

#[test]
fn bare_face_never_a_face_another_datum_is_on_nor_the_face_toleranced() {
    let a = api::analyse(&thumbwheel()).unwrap();
    // The shoulder given to A: B is the seat, never A's face 0.
    let swapped = with(answers(), json!({"datum.A": [0], "extra.end": end()}));
    let b = b_default(&a, &swapped).unwrap();
    assert!(!b.as_array().unwrap().contains(&json!(0)), "{b}");
    // A perpendicularity on the shoulder 0 citing B: its default would be the face toleranced,
    // so B is asked empty, saying why, and the requirement waits for B (said, not written).
    let on_itself = with(
        answers(),
        json!({"extra.sq": {"faces": [0], "kind": "perpendicularity", "value": "0.02", "datums": ["B"]}}),
    );
    let qs = questions(&a, &on_itself).unwrap();
    let b = q(&qs, "datum.B").unwrap();
    assert_eq!(b.default, Some(json!([])));
    assert!(
        b.basis
            .contains("default face is the face being toleranced"),
        "{}",
        b.basis
    );
    assert!(warned(
        &a,
        &on_itself,
        "measured from datum B, which has no faces yet"
    ));
}

#[test]
fn bare_face_the_toleranced_face_holds_for_any_letter_and_is_not_stored() {
    // The plate: a perpendicularity on face 0 citing only C, whose default is face 0.
    let a = api::analyse(&fixture("parts/plate.step")).unwrap();
    let given = map(json!({"part.material": "Steel",
        "extra.p": {"faces": [0], "kind": "perpendicularity", "value": "0.05", "datums": ["C"]}}));
    let c = q(&questions(&a, &given).unwrap(), "datum.C")
        .unwrap()
        .clone();
    assert_eq!(c.default, Some(json!([])));
    assert!(
        c.basis
            .contains("default face is the face being toleranced")
    );
    let all = with_all_defaults(&a, &given).unwrap();
    assert!(!all.contains_key("datum.C"), "{all:?}");
    let intent = preview(&a, &all).unwrap();
    assert!(
        !intent
            .requirements
            .iter()
            .any(|r| r.get("question") == Some(&json!("extra.p")))
    );
    assert!(warned(
        &a,
        &given,
        "measured from datum C, which has no faces yet"
    ));
}

// ---- Row 2: the table's suggestions (rows, accept_suggestions, acceptDefaults) ----

#[test]
fn table_suggested_is_the_question_s_default() {
    let a = api::analyse(&thumbwheel()).unwrap();
    let b = row(&a, "datum.B").unwrap();
    assert_eq!(b["suggestion"], json!([]));
    assert_eq!(b["open"], false);
}

#[test]
fn table_defaulted_accepting_an_empty_b_stores_nothing() {
    let saved = saved(json!({"fill": {"part.material": "Steel"},
        "accept_suggestions": offered(&thumbwheel())}));
    let back = api::analyse(&saved).unwrap();
    assert_eq!(row(&back, "datum.B").unwrap()["state"], "gap");
    assert!(back["resume"]["answers"].get("datum.B").is_none());
}

#[test]
fn table_kept_a_stored_removal_resumes_as_one() {
    let saved = saved(json!({"fill": {"part.material": "Steel", "datum.B": []}}));
    let back = api::analyse(&saved).unwrap();
    assert_eq!(back["resume"]["answers"]["datum.B"], json!([]));
    let stored = api::with_stored(&back, &Map::new());
    let basis = q(&questions(&back, &stored).unwrap(), "datum.B")
        .unwrap()
        .basis
        .clone();
    assert!(basis.starts_with("Datum B was removed"), "{basis}");
}

// ---- Row 3: the edit-list Save (writer::apply: Save, the panel, the command) ----

#[test]
fn save_defaulted_a_requirement_citing_an_absent_b_brings_the_shoulder_and_says_so() {
    let saved = saved(json!({"fill": {"part.material": "Steel"},
        "accept_suggestions": offered(&thumbwheel())}));
    let second = applied(&saved, json!({"fill": {"extra.end": end()}}));
    assert!(!second.unchanged);
    assert!(
        second
            .report
            .written
            .iter()
            .any(|w| w == "datum B added on face(s) 0 for fill[\"extra.end\"]"),
        "{:?}",
        second.report.written
    );
    let back = api::analyse(&reload(&second.bytes)).unwrap();
    assert_eq!(row(&back, "datum.B").unwrap()["faces"], json!([0]));
}

#[test]
fn save_kept_a_b_given_in_the_list() {
    let saved = saved(json!({"fill": {"part.material": "Steel"}}));
    let second = applied(
        &saved,
        json!({"fill": {"datum.B": [0], "extra.end": end()}}),
    );
    assert!(
        !second
            .report
            .written
            .iter()
            .any(|w| w.contains("added on face"))
    );
    let back = api::analyse(&reload(&second.bytes)).unwrap();
    assert_eq!(row(&back, "datum.B").unwrap()["state"], "stated");
}

#[test]
fn save_refused_a_removed_b() {
    let saved = saved(json!({"fill": {"part.material": "Steel", "datum.B": []}}));
    let failures = refused(&saved, json!({"fill": {"extra.end": end()}}));
    assert!(
        failures.iter().any(|f| f.entry == "fill[\"extra.end\"]"
            && f.reason.contains("fill datum.B in the same list")),
        "{failures:?}"
    );
}

#[test]
fn save_refused_a_default_on_the_face_toleranced() {
    let plate = fixture("parts/plate.step");
    let failures = refused(
        &plate,
        json!({"fill": {"part.material": "Steel", "extra.p":
            {"faces": [0], "kind": "perpendicularity", "value": "0.05", "datums": ["C"]}}}),
    );
    assert!(
        failures.iter().any(|f| f.entry == "fill[\"extra.p\"]"
            && f.reason == "datum C's default face is the face being toleranced; choose datum.C"),
        "{failures:?}"
    );
}

// ---- Row 4: a file saved before (reopened; its datums are the file's) ----

#[test]
fn saved_with_a_and_b_proposes_nothing() {
    let saved = saved(json!({"fill": {"part.material": "Steel", "datum.B": [0]}}));
    let back = api::analyse(&saved).unwrap();
    assert_eq!(row(&back, "datum.B").unwrap()["state"], "stated");
    let stored = api::with_stored(&back, &Map::new());
    assert!(q(&questions(&back, &stored).unwrap(), "datum.B").is_none());
}

#[test]
fn saved_with_a_on_the_seat_axis_offers_the_shoulder_once_cited() {
    let saved = saved(json!({"fill": {"part.material": "Steel"},
        "accept_suggestions": offered(&thumbwheel())}));
    let back = api::analyse(&saved).unwrap();
    let stored = api::with_stored(&back, &Map::new());
    assert_eq!(b_default(&back, &stored), Some(json!([])));
    let cited = with(stored, json!({"extra.end": end()}));
    assert_eq!(b_default(&back, &cited), Some(json!([0])));
}

#[test]
fn saved_with_a_on_a_flat_face_never_suggests_b_on_it() {
    // A on the shoulder face 0: the file proposes no letter, and never A's own face; its B row
    // suggests none, on no face, and B is not asked even when something cites it.
    let saved = saved(json!({"fill": {"part.material": "Steel", "datum.A": [0]}}));
    let back = api::analyse(&saved).unwrap();
    let b = row(&back, "datum.B").unwrap();
    assert_eq!(b["suggestion"], json!([]), "{b}");
    assert_eq!(b["faces"], json!([]), "{b}");
    let stored = with(
        api::with_stored(&back, &Map::new()),
        json!({"extra.end": end()}),
    );
    assert!(q(&questions(&back, &stored).unwrap(), "datum.B").is_none());
}

#[test]
fn saved_with_a_on_a_flat_face_refuses_a_requirement_citing_b() {
    let saved = saved(json!({"fill": {"part.material": "Steel", "datum.A": [0]}}));
    let failures = refused(&saved, json!({"fill": {"extra.end": end()}}));
    assert!(
        failures.iter().any(|f| f.entry == "fill[\"extra.end\"]"
            && f.reason.contains("fill datum.B in the same list")),
        "{failures:?}"
    );
    // The library says the same: it waits for B.
    let back = api::analyse(&saved).unwrap();
    let stored = with(
        api::with_stored(&back, &Map::new()),
        json!({"extra.end": end()}),
    );
    assert!(warned(
        &back,
        &stored,
        "measured from datum B, which has no faces yet"
    ));
}

#[test]
fn bare_face_the_primary_on_its_toleranced_face_stays_and_is_warned() {
    // A is not asked empty for it (every frame would go with it): A stays on the plate's face 2,
    // and the requirement on A's own face is warned as measured from itself.
    let a = api::analyse(&fixture("parts/plate.step")).unwrap();
    let given = map(json!({"part.material": "Steel",
        "extra.p": {"faces": [2], "kind": "parallelism", "value": "0.05", "datums": ["A"]}}));
    let qs = questions(&a, &given).unwrap();
    assert_eq!(q(&qs, "datum.A").unwrap().default, Some(json!([2])));
    assert!(warned(
        &a,
        &given,
        "on datum A's own faces, so it is measured from itself"
    ));
}

/// The plate (prismatic) saved with A only: no letter is proposed, so a requirement citing B is
/// refused, saying to fill it.
#[test]
fn saved_prismatic_with_a_only_refuses_a_requirement_citing_b() {
    let plate = fixture("parts/plate.step");
    let saved = reload(
        &applied(
            &plate,
            json!({"fill": {"part.material": "Steel", "datum.A": [2]}}),
        )
        .bytes,
    );
    let failures = refused(
        &saved,
        json!({"fill": {"extra.p": {"faces": [3], "kind": "parallelism", "value": "0.05", "datums": ["B"]}}}),
    );
    assert!(
        failures.iter().any(|f| f.entry == "fill[\"extra.p\"]"
            && f.reason.contains("fill datum.B in the same list")),
        "{failures:?}"
    );
}

/// Save never writes a requirement measured from itself, A included: the plate's parallelism of
/// face 2 citing A, whose default is face 2, is refused. (The plan keeps A and warns, as every
/// frame depends on A.)
#[test]
fn save_refused_the_primary_s_default_on_the_face_toleranced() {
    let plate = fixture("parts/plate.step");
    let failures = refused(
        &plate,
        json!({"fill": {"part.material": "Steel", "extra.p":
            {"faces": [2], "kind": "parallelism", "value": "0.05", "datums": ["A"]}}}),
    );
    assert!(
        failures.iter().any(|f| f.entry == "fill[\"extra.p\"]"
            && f.reason == "datum A's default face is the face being toleranced; choose datum.A"),
        "{failures:?}"
    );
}

/// Accepting datum B's suggestion in the list that adds a requirement citing B: B's suggestion,
/// given that list, is the shoulder, so the list fills it (not "B twice"). With every other
/// suggestion accepted too, the lengths the table offered from face 13 would be measured from B
/// once B is there: the list is refused naming them, never written otherwise than accepted.
#[test]
fn save_defaulted_accepting_b_in_the_list_that_cites_it() {
    let part = thumbwheel();
    let offered = offered(&part);
    assert!(offered.contains(&json!("datum.B")));
    let lengths = |id: &Value| id.as_str().is_some_and(|id| id.starts_with("length:"));
    let without_lengths: Vec<Value> = offered.iter().filter(|id| !lengths(id)).cloned().collect();
    let out = applied(
        &part,
        json!({"fill": {"part.material": "Steel", "extra.end": end()},
            "accept_suggestions": without_lengths}),
    );
    let back = api::analyse(&reload(&out.bytes)).unwrap();
    assert_eq!(row(&back, "datum.B").unwrap()["faces"], json!([0]));
    assert!(
        back["existing"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["type"].as_str().is_some_and(|t| t.contains("arallel")))
    );
    let failures = refused(
        &part,
        json!({"fill": {"part.material": "Steel", "extra.end": end()},
            "accept_suggestions": offered}),
    );
    assert!(
        failures.iter().any(|f| f.entry == "fill[\"extra.end\"]"
            && f.reason.contains("would measure")
            && f.reason.contains("length:planes:11-13")
            && f.reason
                .contains("fill datum.B in the same list with the lengths it offers")),
        "{failures:?}"
    );
    assert!(
        !failures
            .iter()
            .any(|f| f.reason.contains("same feature-and-kind")),
        "{failures:?}"
    );
}

/// A position that would cite B, losing it because B's default is the face a requirement citing
/// B tolerances, is named in the problems (string_post: holes:5, off the axis).
#[test]
fn bare_refused_a_position_losing_b_is_named() {
    let Some(root) = common::corpus_dir() else {
        return;
    };
    let a = api::analyse_file(&root.join("gramel/string_post.step"), None).unwrap();
    let given = map(json!({"datum.A": [0],
        "extra.sq": {"faces": [8], "kind": "perpendicularity", "value": "0.02", "datums": ["B"]}}));
    let qs = questions(&a, &given).unwrap();
    assert_eq!(q(&qs, "datum.B").unwrap().default, Some(json!([])));
    assert_eq!(
        q(&qs, "hole.position:holes:5").unwrap().frame.as_deref(),
        Some("A")
    );
    assert!(
        warned(
            &a,
            &given,
            "The Ø1.7 hole position is measured from A alone, not A|B: datum B's default face (8) is the face extra.sq tolerances"
        ),
        "{:?}",
        problems(&a, &given).unwrap()
    );
}

/// An assembly's parts follow the same rule, part by part: the pin (turned, its shoulder
/// uncited) is asked B empty, and a requirement citing B brings its shoulder 6; the plate
/// (prismatic) brings its default B, face 1.
#[test]
fn assembly_parts_follow_the_rule_part_by_part() {
    let assembly = common::fixtures().join("parts/assembly.step");
    let pin = load(&assembly, Some(1)).unwrap();
    let a = api::analyse(&pin).unwrap();
    assert_eq!(b_default(&a, &Map::new()), Some(json!([])));
    let out = applied(
        &pin,
        json!({"fill": {"part.material": "Steel", "extra.end":
            {"faces": [1], "kind": "parallelism", "value": "0.05", "datums": ["B"]}}}),
    );
    assert!(
        out.report
            .written
            .iter()
            .any(|w| w.starts_with("datum B added on face(s) 6 for")),
        "{:?}",
        out.report.written
    );
    let plate = load(&assembly, Some(0)).unwrap();
    let out = applied(
        &plate,
        json!({"fill": {"part.material": "Steel", "extra.p":
            {"faces": [3], "kind": "parallelism", "value": "0.05", "datums": ["B"]}}}),
    );
    assert!(
        out.report
            .written
            .iter()
            .any(|w| w.starts_with("datum B added on face(s) 1 for")),
        "{:?}",
        out.report.written
    );
}

/// An accepted length whose id the datum keeps but whose origin it moves (the thumbwheel's 0-13,
/// offered "5.7 ±0.1 from face 13", from B once B is there) is not written from B: the citing
/// entry is refused naming it. A length the datum leaves as offered (10-13) writes.
#[test]
fn save_refused_an_accepted_length_the_datum_would_measure_from_itself() {
    let part = thumbwheel();
    let failures = refused(
        &part,
        json!({"fill": {"part.material": "Steel", "extra.end": end()},
            "accept_suggestions": ["length:planes:0-13"]}),
    );
    assert!(
        failures.iter().any(|f| f.entry == "fill[\"extra.end\"]"
            && f.reason.contains("would measure length:planes:0-13 from B")),
        "{failures:?}"
    );
    let out = applied(
        &part,
        json!({"fill": {"part.material": "Steel", "extra.end": end()},
            "accept_suggestions": ["length:planes:10-13"]}),
    );
    let back = api::analyse(&reload(&out.bytes)).unwrap();
    assert_eq!(row(&back, "datum.B").unwrap()["faces"], json!([0]));
    assert_eq!(
        row(&back, "length:planes:10-13").unwrap()["state"],
        "stated"
    );
}

/// A list that restates what the file already states (a host re-sending its stored answers) and
/// adds a requirement citing B: the stated lengths are not written again, so B does not re-base
/// them, and the list writes B with the requirement.
#[test]
fn save_defaulted_restating_the_file_s_lengths_beside_a_requirement_citing_b() {
    let saved = saved(json!({"fill": {"part.material": "Steel"},
        "accept_suggestions": offered(&thumbwheel())}));
    let back = api::analyse(&saved).unwrap();
    let mut fill = Map::new();
    for r in back["table"]["rows"].as_array().unwrap() {
        if r["state"] == "stated" && r["id"].as_str().unwrap().starts_with("length:") {
            fill.insert(r["id"].as_str().unwrap().into(), r["value"].clone());
        }
    }
    assert!(!fill.is_empty());
    fill.insert("extra.end".into(), end());
    let out = applied(&saved, json!({"fill": fill}));
    let again = api::analyse(&reload(&out.bytes)).unwrap();
    assert_eq!(row(&again, "datum.B").unwrap()["faces"], json!([0]));
}

/// On a file that already has PMI (the thumbwheel saved with every suggestion taken: datum A
/// only), a requirement citing B: the problems say what Save does, bring B on the shoulder,
/// whether the answers hold B's empty suggestion or not. Where Save has no default for B (A on
/// the flat shoulder), it still says B has no faces and the requirement will not be written.
#[test]
fn problems_say_save_brings_b_on_a_file_with_pmi_in_either_answer_form() {
    let saved = saved(json!({"fill": {"part.material": "Steel"},
        "accept_suggestions": offered(&thumbwheel())}));
    let back = api::analyse(&saved).unwrap();
    let alone = map(json!({"extra.end": end()}));
    let with_suggestion = with(
        api::with_stored(&back, &Map::new()),
        json!({"extra.end": end(), "datum.B": []}),
    );
    for answers in [&alone, &with_suggestion] {
        assert!(
            warned(&back, answers, "Save will add datum B on face(s) 0"),
            "{:?}",
            problems(&back, answers).unwrap()
        );
        assert!(!warned(&back, answers, "which has no faces yet"));
    }
    let flat = self::saved(json!({"fill": {"part.material": "Steel", "datum.A": [0]}}));
    let back = api::analyse(&flat).unwrap();
    assert!(warned(
        &back,
        &alone,
        "measured from datum B, which has no faces yet"
    ));
    assert!(!warned(&back, &alone, "Save will add datum B"));
}
