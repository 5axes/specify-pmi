//! The corpus pass: one test per captured input file (the committed synthetic and NIST parts,
//! and the corpus files `tests/common/corpus.rs` selects), so nextest runs them in parallel.
//!
//! Each part of the file is analysed once, written once in process with an edit list that
//! accepts the interview's suggestions (`part.material` 6061-T6 where it is open), and the
//! written file analysed again. Then every corpus rule runs on it, and a failure names the
//! rule and the part:
//!
//! - the feature table's rows: a part row has no faces, every other row that can write PMI has
//!   faces (before and after the write);
//! - the write: it is accepted (FTC-09 e1's surface-only part refuses for want of material);
//!   it adds no EXPRESS violation the input does not have;
//! - accepted defaults: the reopened table has no open row, and stores under `no_pmi` only
//!   approvals whose size a datum owns;
//! - locations in the written PMI: every location has faces (a depth may end on a circular
//!   centre or a derived point, checked against its real endpoints), no two state the same
//!   pair of supports, parallel plane supports only, and no closed chain of plane intervals;
//!   every requirement the shared planner plans reaches the written PMI;
//! - resume, for a file of one part: the written file resumes what it stores, with no conflict.
//!
//! The CLI's own composition of the same write is checked byte for byte in `tests/cli.rs`.
//! `corpus/cadgenbench_inputs/cgb202` (several minutes) runs only when `SPECIFY_CORPUS_MAIN=1`,
//! which CI sets on pushes to main and nightly, not on pull requests.

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::depths::{DepthEnd, checked_depth_ends, faces};
use haecceity::{p21::Document, pmi};
use quiddity::dimensioning::{Input, Required};
use serde_json::{Map, Value, json};
use specify_pmi::part::{self, LoadedPart};
use specify_pmi::{api, resume, rules};

macro_rules! corpus_pass {
    ($($test:ident => $case:literal),+ $(,)?) => {
        /// Every file the pass runs, by case name.
        const FILES: &[&str] = &[$($case),+];
        $(
            #[test]
            fn $test() {
                check($case);
            }
        )+
    };
}

corpus_pass! {
    corpus_cadgenbench_flanged_spool_132 => "corpus/cadgenbench/flanged_spool_132",
    corpus_cadgenbench_threaded_connector_109 => "corpus/cadgenbench/threaded_connector_109",
    corpus_cadgenbench_inputs_cgb202 => "corpus/cadgenbench_inputs/cgb202",
    corpus_cadgenbench_inputs_cgb203 => "corpus/cadgenbench_inputs/cgb203",
    corpus_cadgenbench_inputs_cgb217 => "corpus/cadgenbench_inputs/cgb217",
    corpus_cadgenbench_inputs_cgb241 => "corpus/cadgenbench_inputs/cgb241",
    corpus_cadgenbench_inputs_cgb243 => "corpus/cadgenbench_inputs/cgb243",
    corpus_gramel_grm_03_thumbwheel_drive_screw => "corpus/gramel/GRM-03_thumbwheel_drive_screw",
    corpus_gramel_grm_05_depth_lock_bolt => "corpus/gramel/GRM-05_depth_lock_bolt",
    corpus_gramel_string_post => "corpus/gramel/string_post",
    corpus_inventory_refusal_13975 => "corpus/inventory_refusal/13975",
    corpus_mfcadpp_1000 => "corpus/mfcadpp/1000",
    corpus_mfcadpp_10033 => "corpus/mfcadpp/10033",
    corpus_mfcadpp_1004 => "corpus/mfcadpp/1004",
    corpus_mfcadpp_10047 => "corpus/mfcadpp/10047",
    corpus_mfcadpp_1007 => "corpus/mfcadpp/1007",
    corpus_mfcadpp_10092 => "corpus/mfcadpp/10092",
    corpus_mfcadpp_10103 => "corpus/mfcadpp/10103",
    corpus_mfcadpp_10127 => "corpus/mfcadpp/10127",
    corpus_mfcadpp_10156 => "corpus/mfcadpp/10156",
    corpus_mfcadpp_10163 => "corpus/mfcadpp/10163",
    corpus_mfcadpp_10224 => "corpus/mfcadpp/10224",
    corpus_mfcadpp_10252 => "corpus/mfcadpp/10252",
    corpus_mfcadpp_holdout_118 => "corpus/mfcadpp_holdout/118",
    corpus_mfcadpp_holdout_18016 => "corpus/mfcadpp_holdout/18016",
    corpus_mfcadpp_holdout_275 => "corpus/mfcadpp_holdout/275",
    corpus_mfcadpp_holdout_363 => "corpus/mfcadpp_holdout/363",
    corpus_mfcadpp_holdout_408 => "corpus/mfcadpp_holdout/408",
    corpus_mfcadpp_holdout_467 => "corpus/mfcadpp_holdout/467",
    corpus_nist_nist_ctc_01_asme1_rd => "corpus/nist/nist_ctc_01_asme1_rd",
    corpus_nist_nist_ctc_02_asme1_rc => "corpus/nist/nist_ctc_02_asme1_rc",
    corpus_nist_nist_ctc_03_asme1_rc => "corpus/nist/nist_ctc_03_asme1_rc",
    corpus_nist_nist_ctc_04_asme1_rd => "corpus/nist/nist_ctc_04_asme1_rd",
    corpus_nist_nist_ctc_05_asme1_rd => "corpus/nist/nist_ctc_05_asme1_rd",
    corpus_nist_nist_ftc_06_asme1_rd => "corpus/nist/nist_ftc_06_asme1_rd",
    corpus_nist_nist_ftc_07_asme1_rd => "corpus/nist/nist_ftc_07_asme1_rd",
    corpus_nist_nist_ftc_08_asme1_rc => "corpus/nist/nist_ftc_08_asme1_rc",
    corpus_nist_nist_ftc_09_asme1_rd => "corpus/nist/nist_ftc_09_asme1_rd",
    corpus_nist_nist_ftc_10_asme1_rb => "corpus/nist/nist_ftc_10_asme1_rb",
    corpus_ttt_inputs_sm_hanger => "corpus/ttt_inputs/sm-hanger",
    nist_nist_ctc_01_asme1_ap242 => "nist/nist_ctc_01_asme1_ap242",
    nist_nist_ctc_02_asme1_ap242 => "nist/nist_ctc_02_asme1_ap242",
    nist_nist_ctc_03_asme1_ap242 => "nist/nist_ctc_03_asme1_ap242",
    nist_nist_ctc_04_asme1_ap242 => "nist/nist_ctc_04_asme1_ap242",
    nist_nist_ctc_05_asme1_ap242 => "nist/nist_ctc_05_asme1_ap242",
    nist_nist_ftc_09_asme1_ap242_e1 => "nist/nist_ftc_09_asme1_ap242-e1",
    parts_a_file_with_two_parts_must_say_which => "parts/a_file_with_two_parts_must_say_which",
    parts_a_hole_along_x_is_labelled_from_its_rim => "parts/a_hole_along_x_is_labelled_from_its_rim",
    parts_a_placed_part_is_meshed_in_the_frame_the_analysis_uses => "parts/a_placed_part_is_meshed_in_the_frame_the_analysis_uses",
    parts_assembly => "parts/assembly",
    parts_default_datum_a_takes_every_coplanar_face => "parts/default_datum_a_takes_every_coplanar_face",
    parts_four_corner_holes_are_quiddity_rectangle_with_members => "parts/four_corner_holes_are_quiddity_rectangle_with_members",
    parts_identical_holes_no_pattern_claims_form_a_set => "parts/identical_holes_no_pattern_claims_form_a_set",
    parts_pin => "parts/pin",
    parts_plate => "parts/plate",
    parts_stack => "parts/stack",
    parts_wrapped => "parts/wrapped",
}

/// Known failures, by part and rule: each must still fail exactly that rule.
const KNOWN: &[(&str, &str)] = &[];

/// Files too slow for pull requests: run with `SPECIFY_CORPUS_MAIN=1`.
const MAIN_ONLY: &[&str] = &["corpus/cadgenbench_inputs/cgb202"];

/// The pass has one test for each selected input file, and only those.
#[test]
fn every_selected_input_file_has_one_test() {
    let selected: BTreeSet<String> = common::all_cases()
        .into_iter()
        .filter(|c| c.part().is_none() && common::case_selected(&c.name))
        .map(|c| c.name)
        .collect();
    let named: BTreeSet<String> = FILES.iter().map(|f| f.to_string()).collect();
    assert_eq!(named.len(), FILES.len(), "a file named twice");
    if common::all_corpus() {
        assert!(named.is_subset(&selected));
    } else {
        assert_eq!(named, selected);
    }
}

fn check(name: &str) {
    if MAIN_ONLY.contains(&name) && std::env::var("SPECIFY_CORPUS_MAIN").as_deref() != Ok("1") {
        println!("skipped {name}: main only (set SPECIFY_CORPUS_MAIN=1)");
        return;
    }
    let case = common::case(name);
    let Some(input) = case.input() else { return };
    let file = part::File::read(&input).unwrap_or_else(|e| panic!("{name}: {e}"));
    let parts = file.load_all().unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(!parts.is_empty(), "{name}: no parts");
    let before = violations(file.bytes().to_vec());
    let mut failures = Vec::new();
    for part in &parts {
        let at = format!("{name}#{}", part.binding.part);
        check_part(&at, &input, part, parts.len(), &before, &mut failures);
    }
    for &(part, rule) in KNOWN {
        if part.starts_with(&format!("{name}#")) {
            let before = failures.len();
            failures.retain(|f| !(f.contains(part) && f.contains(rule)));
            assert!(
                failures.len() < before,
                "{part} now passes {rule}: remove it from KNOWN"
            );
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn check_part(
    at: &str,
    input: &Path,
    part: &LoadedPart,
    count: usize,
    before: &[String],
    failures: &mut Vec<String>,
) {
    let k = part.binding.part;
    let analysis = api::analyse(part).unwrap_or_else(|e| panic!("{at}: {e}"));
    feature_rows(at, &analysis["table"], failures);
    let mut fill = Map::new();
    if row(&analysis["table"], "part.material")["open"] == true {
        fill.insert("part.material".into(), json!("6061-T6"));
    }
    let (list, given) = accepting(&analysis, &fill);
    // FTC-09 e1's second product is surface geometry: no material volume for the
    // dimensioning frame, so the plan is refused.
    if at == "nist/nist_ftc_09_asme1_ap242-e1#1" {
        assert_eq!(
            analysis["dimensioning"]["reason"],
            "dimensioning frame: no-material"
        );
        let refused = specify_pmi::writer::apply::apply(part, &list)
            .expect_err("the surface-only part's plan is refused");
        assert!(
            refused
                .iter()
                .any(|f| f.reason.ends_with("dimensioning frame: no-material")),
            "{refused:?}"
        );
        return;
    }
    let applied = match specify_pmi::writer::apply::apply(part, &list) {
        Ok(applied) => applied,
        Err(refused) => {
            failures.push(format!("{at}: write refused: {refused:?}"));
            return;
        }
    };
    let added: Vec<_> = violations(applied.bytes.clone())
        .into_iter()
        .filter(|v| !before.contains(v))
        .collect();
    if !added.is_empty() {
        failures.push(format!("{at}: conformance: {added:?}"));
    }
    let written = part::File::of_bytes(input, applied.bytes.clone()).unwrap();
    let back = written.load(Some(k)).unwrap();
    let after = api::analyse(&back).unwrap_or_else(|e| panic!("{at}: reopened: {e}"));
    feature_rows(&format!("{at} (written)"), &after["table"], failures);
    let open: Vec<_> = after["table"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["open"] == true)
        .map(|r| format!("{}: {}", r["id"], r["suggestion"]))
        .collect();
    if !open.is_empty() {
        failures.push(format!("{at}: rows left open: {open:?}"));
    }
    only_intentional_no_pmi(at, &back, &after, failures);
    locations(at, &analysis, &given, &back, failures);
    if count == 1 {
        resumes(at, &back, &after, failures);
    }
}

fn row<'a>(table: &'a Value, id: &str) -> &'a Value {
    table["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .unwrap_or_else(|| panic!("no row {id} in {table}"))
}

/// The edit list that takes the interview's suggestions: `fill`, and every open gap's
/// suggestion and every optional none decision not filled; and the answers it gives.
fn accepting(
    analysis: &Value,
    fill: &Map<String, Value>,
) -> (specify_pmi::edits::EditList, Map<String, Value>) {
    let rows = analysis["table"]["rows"].as_array().unwrap();
    let accept: Vec<&str> = rows
        .iter()
        // The table also carries dormant follow-ups: accept the open rows and the optional
        // none decisions, as accepting every default does.
        .filter(|r| {
            r["state"] == "gap"
                && !r["suggestion"].is_null()
                && (r["open"] == true
                    || specify_pmi::feature_table::is_none_value(&r["suggestion"]))
        })
        .filter_map(|r| r["id"].as_str())
        .filter(|id| !fill.contains_key(*id))
        .collect();
    let mut given = fill.clone();
    for id in &accept {
        given.insert(
            (*id).to_owned(),
            row(&analysis["table"], id)["suggestion"].clone(),
        );
    }
    let list = specify_pmi::edits::parse_value(json!({"fill": fill, "accept_suggestions": accept}))
        .unwrap();
    (list, given)
}

/// A part row has no faces; every other row that can write PMI has some. A datum selector
/// acquires its support from the answer: an empty selection, or imported support that does not
/// resolve, cannot write PMI.
fn feature_rows(at: &str, table: &Value, failures: &mut Vec<String>) {
    for row in table["rows"].as_array().unwrap() {
        let datum_without_support = row["kind"].as_str().is_some_and(|kind| {
            kind.strip_prefix("datum.")
                .is_some_and(|letter| letter.len() == 1)
        }) && (row["suggestion"] == json!([])
            || row["value"] == json!([])
            || row["requirements"]
                .as_array()
                .is_some_and(|requirements| requirements.iter().all(|r| r["faces"] == json!([]))));
        if row["feature"] == "part" {
            if row["scope"] != "part" || row["faces"] != json!([]) {
                failures.push(format!("{at}: part row {row}"));
            }
        } else if !datum_without_support && row["faces"].as_array().unwrap().is_empty() {
            failures.push(format!("{at}: row {} has no faces", row["id"]));
        }
    }
}

/// What the written file stores under `no_pmi`: only approvals whose size a datum owns.
fn only_intentional_no_pmi(at: &str, back: &LoadedPart, after: &Value, failures: &mut Vec<String>) {
    let payloads = resume::stored(&back.bytes);
    let Some(payload) = payloads.get(&back.binding.part) else {
        return;
    };
    for id in payload
        .get("no_pmi")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = id.as_str().unwrap();
        let answer = &payload["answers"][id];
        let row = row(&after["table"], id);
        let datum_owns_size =
            matches!(row["kind"].as_str(), Some("diameter.fit" | "hole.function"))
                && answer == "general"
                && after["existing"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|item| item["kind"] == "datum" && item["faces"] == row["faces"]);
        if !datum_owns_size {
            failures.push(format!(
                "{at}: stored PMI-bearing approval {id} = {answer} under no_pmi"
            ));
        }
    }
}

/// The written file resumes what it stores, with no conflict.
fn resumes(at: &str, back: &LoadedPart, after: &Value, failures: &mut Vec<String>) {
    let Some(expected) = resume::answers_for(back).unwrap() else {
        // The plate stores its decided-none rows and choices: it always reaches the check.
        if at == "parts/plate#0" {
            failures.push(format!("{at}: resume: nothing stored to resume"));
        }
        return;
    };
    if after["resume"].get("conflicts").is_some()
        || after["resume"]["answers"] != Value::Object(expected)
    {
        failures.push(format!("{at}: resume {}", after["resume"]));
    }
}

/// The AP242 instances and EXPRESS rules haecceity finds violated in the Part 21 `bytes`.
fn violations(bytes: Vec<u8>) -> Vec<String> {
    let doc = match Document::parse(bytes) {
        Ok(d) => d,
        Err(e) => return vec![e.to_string()],
    };
    let mut out: Vec<String> = haecceity::express::validate_document(&doc)
        .iter()
        .map(|v| format!("{v:?}"))
        .collect();
    out.extend(
        haecceity::express_rules::check_all(&doc)
            .iter()
            .map(|v| format!("{v:?}")),
    );
    out
}

/// The written PMI's locations (see the module's rules), and every requirement the shared
/// planner plans for `given` reaching it.
fn locations(
    at: &str,
    a: &Value,
    given: &Map<String, Value>,
    back: &LoadedPart,
    failures: &mut Vec<String>,
) {
    let read = pmi::read(
        &Document::parse(back.bytes.to_vec()).unwrap(),
        std::slice::from_ref(&back.definition),
    )
    .unwrap();
    let pmi = &read.parts[0];
    let claims: std::collections::BTreeMap<usize, Required> = pmi
        .attributes
        .iter()
        .filter(|a| a.name == "specify dimension plan")
        .map(|a| {
            let Some(pmi::NoteOwner::Dimension(id)) = &a.on else {
                panic!("dimension plan owner")
            };
            let pmi::AttributeValue::Text(text) = &a.items[0].1 else {
                panic!("dimension plan text")
            };
            let value: Value = serde_json::from_str(text).unwrap();
            (
                id.0,
                serde_json::from_value(value["required"].clone()).unwrap(),
            )
        })
        .collect();
    // The shared planner's requirements: of the intent of every default (`all`), and of those
    // that answer a question the list gives (`answered`; not a dormant follow-up the list
    // leaves a gap, such as a hole's general location). Nothing is written that the planner
    // does not plan; on a part without PMI of its own every answered requirement is written
    // (with PMI, add mode does not plan again what the file states).
    let written: BTreeSet<_> = claims.values().map(|r| r.id.clone()).collect();
    let fresh = a["existing"].as_array().is_none_or(Vec::is_empty);
    match rules::apply_with_defaults(a, given, true) {
        Ok(i) => {
            let ids = |answered: bool| -> BTreeSet<String> {
                i.requirements
                    .iter()
                    .chain(&i.general)
                    .filter(|r| {
                        !answered
                            || r.get("question")
                                .and_then(Value::as_str)
                                .is_some_and(|q| given.contains_key(q))
                    })
                    .filter_map(|r| r.get("planner"))
                    .map(|p| {
                        serde_json::from_value::<Required>(p["required"].clone())
                            .unwrap()
                            .id
                    })
                    .collect()
            };
            let invented: Vec<_> = written.difference(&ids(false)).cloned().collect();
            if !invented.is_empty() {
                failures.push(format!("{at}: written, not planned: {invented:?}"));
            }
            let dropped: Vec<_> = ids(true).difference(&written).cloned().collect();
            if fresh && !dropped.is_empty() {
                failures.push(format!(
                    "{at}: planned and answered, not written: {dropped:?}"
                ));
            }
        }
        Err(e) => failures.push(format!("{at}: the accepted answers do not plan: {e}")),
    }
    let errors = std::cell::RefCell::new(Vec::new());
    let mut pairs = BTreeSet::new();
    let input: Input = serde_json::from_value(a["dimensioning"].clone()).unwrap();
    let mut edges: Vec<(Option<usize>, usize, i64, i64)> = Vec::new();
    // The rules judge what Specify wrote: every location of a part without PMI of its own,
    // else the planner's (those with a plan). The file's own locations are read first, as
    // the supports and intervals Specify's must not repeat or close.
    let owned = |i: usize| fresh || claims.contains_key(&i);
    let mut edge = |body: Option<usize>, axis: usize, a: f64, b: f64, add: bool, report: bool| {
        let (a, b) = ((a * 1e4).round() as i64, (b * 1e4).round() as i64);
        if a == b {
            return;
        }
        let mut reached = BTreeSet::from([a]);
        loop {
            let old = reached.len();
            for &(owner, k, x, y) in &edges {
                if owner == body && k == axis && (reached.contains(&x) || reached.contains(&y)) {
                    reached.extend([x, y]);
                }
            }
            if reached.len() == old {
                break;
            }
        }
        if reached.contains(&b) {
            if report {
                errors
                    .borrow_mut()
                    .push(format!("closed chain: {at} axis {axis} {a}->{b}"));
            }
            return;
        }
        if add {
            edges.push((body, axis, a, b));
        }
    };
    let mut order: Vec<usize> = (0..pmi.dimensions.len()).collect();
    order.sort_by_key(|&i| owned(i));
    for dimension_index in order {
        let d = &pmi.dimensions[dimension_index];
        let report = owned(dimension_index);
        let pmi::DimensionKind::Location { from, to, .. } = &d.kind else {
            continue;
        };
        // A location measured from a datum itself (`Feature::Datum`: NIST CTC-02's B, the
        // centre plane its targets set up) is one end of a pair like any other: keyed by its
        // datum (one per label), it must not repeat. It has no face support to chain (its
        // origin is the datum's plane, which the face rules below do not read); the CTC-02
        // feature-table test checks those locations (written from the file's DATUM, read back
        // to their rows).
        let datum_key = |f: &pmi::FeatureId| match pmi.features.get(f.0) {
            Some(pmi::Feature::Datum(d)) => pmi
                .datums
                .get(d.0)
                .map(|d| format!("datum:{}", d.label().as_str())),
            _ => None,
        };
        if let (Some(_), _) | (_, Some(_)) = (datum_key(from), datum_key(to)) {
            let end = |f: &pmi::FeatureId| {
                datum_key(f).unwrap_or_else(|| format!("faces:{:?}", faces(pmi, *f)))
            };
            let (mut ka, mut kb) = (end(from), end(to));
            if ka > kb {
                std::mem::swap(&mut ka, &mut kb);
            }
            if !pairs.insert((ka.clone(), kb.clone())) && report {
                errors
                    .borrow_mut()
                    .push(format!("duplicate pair: {} {ka} {kb}", at));
            }
            continue;
        }
        let (mut a, mut b) = (faces(pmi, *from), faces(pmi, *to));
        let depth = claims.get(&dimension_index).filter(|r| matches!(&r.kind,
            quiddity::dimensioning::Kind::Size {kind:quiddity::dimensioning::SizeKind::Length, role,..} if role.ends_with(".depth")));
        if depth.is_none() && (a.is_empty() || b.is_empty()) {
            if report {
                errors
                    .borrow_mut()
                    .push(format!("faceless location: {at} {d:?}"));
            }
            continue;
        }
        // A one-face witness and its coplanar face group state the same support.
        let canonical = |f: BTreeSet<usize>| {
            input
                .planes
                .iter()
                .find(|p| f.iter().all(|id| p.support.faces.contains(id)))
                .map_or_else(|| f.clone(), |p| p.support.faces.iter().copied().collect())
        };
        let depth_facts =
            depth.map(|r| checked_depth_ends(pmi, &back.part, &input, *from, *to, r, at));
        // Preserve face-only checks for every original location. Depths may
        // instead use RP circular centres or explicit derived axis points;
        // their topology, units, derivation and actual span are checked above.
        let endpoint_key = |f: BTreeSet<usize>, ends: Option<&[DepthEnd]>| {
            if let Some(ends) = ends
                && ends.iter().any(|e| !e.plane)
            {
                let mut keys = ends
                    .iter()
                    .map(|e| {
                        if e.plane {
                            format!("faces:{:?}", canonical(e.faces.clone()))
                        } else {
                            format!("point:{:?}", e.at.map(|x| (x * 1e9).round() / 1e9 + 0.0))
                        }
                    })
                    .collect::<Vec<_>>();
                keys.sort();
                keys.dedup();
                format!("{keys:?}")
            } else {
                format!("faces:{:?}", canonical(f))
            }
        };
        let (mut ka, mut kb) = (
            endpoint_key(a.clone(), depth_facts.as_ref().map(|v| v.0.as_slice())),
            endpoint_key(b.clone(), depth_facts.as_ref().map(|v| v.1.as_slice())),
        );
        if ka > kb {
            std::mem::swap(&mut ka, &mut kb);
        }
        if !pairs.insert((ka.clone(), kb.clone())) && report {
            errors
                .borrow_mut()
                .push(format!("duplicate pair: {} {ka} {kb}", at));
        }
        if a.is_empty() || b.is_empty() {
            continue;
        }
        a = canonical(a);
        b = canonical(b);
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        if d.modifiers.contains(&pmi::DimensionModifier::Reference) {
            continue;
        }
        let plane = |f: &BTreeSet<usize>| {
            input
                .planes
                .iter()
                .find(|p| f.iter().all(|id| p.support.faces.contains(id)))
        };
        if let (Some(a), Some(b)) = (plane(&a), plane(&b))
            && a.axis != b.axis
            && report
        {
            errors
                .borrow_mut()
                .push(format!("nonparallel plane supports: {} {a:?} {b:?}", at));
        }
        // An axis feature can include a planar hole floor among its
        // defining faces. Only an explicit covered plane claim makes
        // that floor a graph edge; locating an axis does not locate its floor.
        let interval = if let Some(r) = claims.get(&dimension_index) {
            if let (quiddity::dimensioning::Kind::Location { from, to, .. }, Some(ref axis)) =
                (&r.kind, r.kind.axis())
            {
                let from_plane = input.planes.iter().find(|p| {
                    from.plane
                        && !from.faces.is_empty()
                        && from.faces.iter().all(|f| p.support.faces.contains(f))
                });
                let to_plane = input.planes.iter().find(|p| {
                    p.axis == *axis
                        && if to.plane {
                            !to.faces.is_empty()
                                && to.faces.iter().all(|f| p.support.faces.contains(f))
                        } else {
                            (r.covers.contains(&p.support.feature)
                                || input.steps.heights.iter().any(|s| {
                                    r.covers.contains(&s.feature)
                                        && s.faces.iter().any(|f| p.support.faces.contains(f))
                                }))
                                && (p.support.at[*axis] - to.at[*axis]).abs() < 1e-4
                        }
                });
                from_plane.zip(to_plane)
            } else {
                None
            }
        } else {
            plane(&a).zip(plane(&b))
        };
        if let Some((a, b)) = interval {
            edge(
                a.support.body,
                a.axis,
                a.support.at[a.axis],
                b.support.at[b.axis],
                true,
                report,
            );
        }
    }
    for r in claims.values() {
        if r.reference.is_some() {
            continue;
        }
        if let quiddity::dimensioning::Kind::Size { role, .. } = &r.kind
            && role.ends_with(".depth")
        {
            for h in input
                .holes
                .iter()
                .filter(|h| r.covers.contains(&h.support.feature))
            {
                for axis in 0..3 {
                    if h.direction[axis].abs() > 0.999 {
                        let floor = h.support.at[axis] + h.direction[axis] * r.nominal;
                        // Recognition publishes depths to 0.01 mm. Check the
                        // actual nearby floor plane, not an artificial station
                        // displaced by nominal rounding.
                        let floor = input
                            .planes
                            .iter()
                            .filter(|p| {
                                p.axis == axis
                                    && p.support.body == h.support.body
                                    && (p.support.at[axis] - floor).abs() < 0.0051
                            })
                            .min_by(|a, b| {
                                (a.support.at[axis] - floor)
                                    .abs()
                                    .total_cmp(&(b.support.at[axis] - floor).abs())
                            })
                            .map_or(floor, |p| p.support.at[axis]);
                        edge(h.support.body, axis, h.support.at[axis], floor, false, true);
                    }
                }
            }
        }
    }
    failures.extend(errors.into_inner());
}
