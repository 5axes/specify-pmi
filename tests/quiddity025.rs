//! quiddity-rust#134 changes recognition measurements, not the saved physical targets.
mod common;

use serde_json::{Map, Value, json};
use specify_pmi::{api, existing, features, part, resume, revision, rules, writer};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/quiddity025")
        .join(name)
}

/// The 0.2.4 general spans quiddity's plan no longer states (`lost`) or adds (`added`), per
/// case, as the normalised row, with why.
const ORIGIN_2_6: &str = "plane 8 is located from the axis origin, flats 2 and 6 (1.9), as plane 10 is (4.9): the same station, not a second chain";
const TANGENT_END: &str = "#314: planes 4 and 12 (the slot's sides) and the flats are located from the round's tangent end (faces 0, 1), quiddity's origin on that axis; 0.2.4 gave the slot width 12 from 4";
const PLAN_DIFFERENCES: &[(&str, &str, &str, &str)] = &[
    (
        "chamfer",
        "lost",
        r#"{"kind":"location","faces":[10],"reference":[8],"distance":3.0,"upper":0.1,"lower":-0.1,"general":true}"#,
        ORIGIN_2_6,
    ),
    (
        "chamfer",
        "lost",
        r#"{"kind":"location","faces":[12],"reference":[4],"distance":4.75,"upper":0.1,"lower":-0.1,"general":true}"#,
        TANGENT_END,
    ),
    (
        "chamfer",
        "added",
        r#"{"kind":"location","faces":[12],"distance":6.375,"reference":[0,1],"general":true,"upper":0.2,"lower":-0.2}"#,
        TANGENT_END,
    ),
    (
        "chamfer",
        "added",
        r#"{"kind":"location","faces":[2,6],"distance":7.400000000000004,"reference":[0,1],"general":true,"upper":0.2,"lower":-0.2}"#,
        TANGENT_END,
    ),
    (
        "chamfer",
        "added",
        r#"{"kind":"location","faces":[4],"distance":1.6249999999999996,"reference":[0,1],"general":true,"upper":0.1,"lower":-0.1}"#,
        TANGENT_END,
    ),
    (
        "chamfer",
        "added",
        r#"{"kind":"location","faces":[8],"distance":1.9,"reference":[2,6],"general":true,"upper":0.1,"lower":-0.1}"#,
        ORIGIN_2_6,
    ),
];

#[test]
fn v024_boss_answers_and_pmi_resume_after_chamfer_and_round_height_corrections() {
    for (name, old_height, height) in [("chamfer", 36.1, 37.6), ("round", 18.5, 20.)] {
        // These files were written with v0.2.4; never recapture them with the new kernel.
        let base: Value =
            serde_json::from_slice(&std::fs::read(fixture(&format!("{name}.json"))).unwrap())
                .unwrap();
        let loaded = part::load(&fixture(&format!("{name}.step.gz")), None).unwrap();
        let fs = features::recognise(&loaded).unwrap();
        let boss = fs.iter().find(|f| f.family == "bosses").unwrap();
        assert_eq!(base["boss"]["record"]["height"], old_height);
        assert_eq!(boss.record["height"], height);
        assert_eq!(json!(boss.id), base["boss"]["id"]);
        assert_eq!(json!(boss.faces), base["boss"]["faces"]);
        assert_eq!(boss.record["diameter"], base["boss"]["record"]["diameter"]);
        assert_eq!(boss.record["axis"], base["boss"]["record"]["axis"]);
        if name == "round" {
            assert!((boss.record["location"][2].as_f64().unwrap() - 24.).abs() < 1e-8);
            assert!((base["boss"]["record"]["location"][2].as_f64().unwrap() - 22.5).abs() < 1e-8);
        } else {
            // This boss points toward its untreated end; only its opposite span grows.
            // Its location is ~1e-11 mm from zero, with digits that differ by platform libm.
            for i in 0..3 {
                let (now, was) = (
                    boss.record["location"][i].as_f64().unwrap(),
                    base["boss"]["record"]["location"][i].as_f64().unwrap(),
                );
                assert!(
                    (now - was).abs() < 1e-8,
                    "{name} location[{i}]: {now} vs {was}"
                );
            }
        }
        assert!(resume::evidence_matches(&loaded, &base["evidence"]).unwrap());
        assert_eq!(resume::evidence(&loaded).unwrap()["schema"], 3);
        // #216 adds the chamfered shaft hole's floor: the three saved keys migrate,
        // with unchanged saved values and answered contracts. The exact legacy
        // floor-to-datum span is checked separately below.
        let rekey = |s: &str| {
            s.strip_suffix("holes:15")
                .map(|q| format!("{q}holes:15.16"))
                .unwrap_or_else(|| s.into())
        };
        let expected: Map<String, Value> = base["answers"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(id, value)| (rekey(id), value.clone()))
            .collect();
        let answers = &expected;
        assert_eq!(
            resume::answers_for(&loaded).unwrap().as_ref(),
            Some(answers)
        );
        // ADR P11: of the answers a v0.2.4 file stores, only those that leave no PMI resume;
        // the rest the file states.
        let stored = specify_pmi::feature_table::storable(answers);
        let mut a = api::analyse(&loaded).unwrap();
        assert_eq!(a["resume"]["answers"], json!(stored));
        let migrated: Vec<_> = base["answers"]
            .as_object()
            .unwrap()
            .keys()
            .filter(|id| rekey(id) != **id)
            .map(|id| json!([id, rekey(id)]))
            .collect();
        assert_eq!(
            a["resume"]
                .get("migrated")
                .cloned()
                .unwrap_or_else(|| json!([])),
            json!(migrated)
        );
        assert!(a["resume"]["unresolved"].is_null());
        // The file against itself: nothing changed, nothing to check.
        let unchanged = revision::diff(&loaded, &loaded).unwrap();
        assert!(unchanged.pmi.items.is_empty(), "{:?}", unchanged.pmi.items);
        assert!(unchanged.check.is_empty());
        // #314 and the planner's turned envelope: the chamfered shaft's plan measures the
        // flats from the turned diameter's tangent ends (faces 0, 1; a curved end, which v0.2.4
        // dropped). v0.2.4 never asked those rows, so they are open (the browser twin,
        // kernel_upgrade.rs, approves them and reads them back stated). Every other row the
        // file answered stays bound (decision 3: the stored location on the channel plane
        // reaches the planner). The round boss opens nothing.
        let review = api::review(&a, answers).unwrap();
        let new = if name == "chamfer" {
            json!([
                "length:planes:0.1-12",
                "length:planes:0.1-4",
                "length:planes:0.1-2.6"
            ])
        } else {
            json!([])
        };
        assert_eq!(review["open"], new, "{name}");
        assert_eq!(
            json!(existing::read_existing(&loaded).unwrap()),
            base["existing"]
        );
        // Rewritten for ADR P11 / D11 (#126): this file states the PMI its answers made, so
        // applied to the file itself they write nothing again (each is an `unasked` row, "the
        // file already states this requirement"). The v0.2.4 intent they make is checked on the
        // part without its PMI: the same analysis with the file's PMI, settings, table and
        // stored answers taken out.
        let mut bare = a.clone();
        bare["existing"] = json!([]);
        bare["part"] = json!({});
        for key in ["table", "dimensioning_stated", "characteristics", "resume"] {
            bare.as_object_mut().unwrap().shift_remove(key);
        }
        let annotated = std::mem::replace(&mut a, bare);
        // general dimensions are rows (Paul, 2026-11-21). Explicitly approve the
        // standalone measurements to keep comparing all the historical spans.
        let standalone =
            |id: &str| id.starts_with("length:planes:") || id.starts_with("location:holes:");
        let approved = |analysis: &Value| {
            let mut approved = answers.clone();
            for q in rules::questions(analysis, answers).unwrap() {
                if standalone(&q.id) {
                    approved.insert(q.id, q.default.unwrap());
                }
            }
            approved
        };
        let intent = rules::apply(&a, &approved(&a)).unwrap();
        // The legacy path (general.rs) is gone: an analysis from before the planner is read
        // again, never applied (Paul's rule), so only the live plan is compared below.
        let mut legacy_analysis = a.clone();
        legacy_analysis
            .as_object_mut()
            .unwrap()
            .shift_remove("dimensioning");
        let refused = rules::apply(&legacy_analysis, &approved(&a)).unwrap_err();
        assert!(refused.to_string().contains(rules::STALE_ANALYSIS));
        let remove_standalone_id = |row: &mut Map<String, Value>| {
            if row
                .get("question")
                .and_then(Value::as_str)
                .is_some_and(standalone)
            {
                row.shift_remove("question");
            }
        };
        let mut prior = base["intent"].clone();
        // Only identity fields change; literal notes and every other value stay exact.
        for list in ["requirements", "general"] {
            for row in prior[list].as_array_mut().unwrap() {
                for field in ["feature", "question"] {
                    if let Some(Value::String(id)) = row.get_mut(field) {
                        *id = rekey(id);
                    }
                }
            }
        }
        prior.as_object_mut().unwrap().shift_remove("binding");
        assert_eq!(json!(intent.part), prior["part"]);
        assert_eq!(json!(intent.datums), prior["datums"]);
        let rows = |rs: &[Value], general: bool| {
            let mut rows: Vec<_> = rs
                .iter()
                .filter(|r| r.get("not_written_reason").is_none())
                .map(|r| {
                    let mut r = r.clone();
                    let map = r.as_object_mut().unwrap();
                    map.shift_remove("planner");
                    if general {
                        remove_standalone_id(map);
                        // Anonymous plane rows can acquire the shared support's name;
                        // physical endpoints, nominal and tolerance remain authoritative.
                        map.shift_remove("feature");
                        if r["kind"] == "location"
                            && r["faces"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .map(|v| v.as_u64().unwrap())
                                .cmp(
                                    r["reference"]
                                        .as_array()
                                        .unwrap()
                                        .iter()
                                        .map(|v| v.as_u64().unwrap()),
                                )
                                .is_lt()
                        {
                            let faces = r["faces"].clone();
                            r["faces"] = r["reference"].clone();
                            r["reference"] = faces;
                        }
                    }
                    r
                })
                .collect();
            rows.sort_by_key(|r| {
                (
                    r["question"].to_string(),
                    r["kind"].to_string(),
                    r["faces"].to_string(),
                    r["reference"].to_string(),
                )
            });
            rows
        };
        let current = intent.to_dict();
        assert_eq!(
            rows(current["requirements"].as_array().unwrap(), false),
            rows(prior["requirements"].as_array().unwrap(), false),
            "{name}: all answered contracts"
        );
        let mut expected_general = prior["general"].as_array().unwrap().clone();
        if name == "chamfer" {
            // Face 16 is the M2 drill floor, not a part length (#75); the thread
            // carries its drilling depth. Keep every other historical span.
            let removed: Vec<_> = expected_general
                .iter()
                .filter(|r| r["faces"] == json!([16]))
                .collect();
            assert_eq!(removed.len(), 1);
            assert_eq!(removed[0]["distance"], 5.0);
            expected_general.retain(|r| r["faces"] != json!([16]));
            // #314 and the turned envelope re-chain two spans through the turned diameter's
            // tangent (faces 0, 1): the flats 12 and 4 each from it (6.375, 1.625) for their
            // 4.75 apart, and plane 8 from datum-B level 2.6 (1.9) for 3.0 from 8 to 10, with
            // 2.6 itself from the tangent (7.4). The same physical geometry: 6.375 - 1.625 =
            // 4.75 and 4.9 - 1.9 = 3.0. These are the four rows v0.2.4 never asked (above).
            for (faces, reference, distance) in [
                (json!([10]), json!([8]), 3.0),
                (json!([12]), json!([4]), 4.75),
            ] {
                let at = expected_general
                    .iter()
                    .position(|r| {
                        (r["faces"] == faces && r["reference"] == reference)
                            || (r["faces"] == reference && r["reference"] == faces)
                    })
                    .unwrap();
                assert_eq!(expected_general.remove(at)["distance"], distance);
            }
            for (faces, reference, distance) in [
                (json!([12]), json!([0, 1]), 6.375),
                (json!([4]), json!([0, 1]), 1.625),
                (json!([2, 6]), json!([0, 1]), 7.4),
                (json!([8]), json!([2, 6]), 1.9),
            ] {
                let row = current["general"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|r| {
                        (r["faces"] == faces && r["reference"] == reference)
                            || (r["faces"] == reference && r["reference"] == faces)
                    })
                    .unwrap_or_else(|| panic!("{faces} from {reference}"));
                assert!((row["distance"].as_f64().unwrap() - distance).abs() < 1e-9);
                expected_general.push(row.clone());
            }
            let unresolved: Vec<_> = intent
                .requirements
                .iter()
                .chain(&intent.general)
                .filter_map(|r| r.get("not_written_reason"))
                .collect();
            assert_eq!(unresolved.len(), 1);
            assert!(
                unresolved[0]
                    .as_str()
                    .unwrap()
                    .contains("General contract conflicts with an answered requirement")
            );
        } else {
            // Quiddity classifies the round boss cap (face 3) as supporting evidence and plans
            // no location to it. Its old 24 mm location is still the file's (#6): other PMI, or
            // the stated row of a plan that takes the file's location as specified.
            let table = annotated["table"].to_string();
            assert!(
                table.contains(r##""number":"#6""##) && table.contains(r#""text":"24""#),
                "{table}"
            );
            let cap = expected_general
                .iter()
                .position(|r| r["faces"] == json!([3]) && r["reference"] == json!([8]))
                .unwrap();
            assert_eq!(
                expected_general.remove(cap),
                json!({
                    "kind":"location", "feature":"", "faces":[3], "reference":[8],
                    "distance":24.0, "upper":0.2, "lower":-0.2, "general":true,
                })
            );
        }
        let written_general: Vec<_> = current["general"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r.get("not_written_reason").is_none())
            .cloned()
            .collect();
        // The general rows are quiddity's plan now (joint list 2.1-2.4), not 0.2.4's baseline
        // set: every span it does not state, and every one it adds, is listed with its reason.
        let (now, then) = (rows(&written_general, true), rows(&expected_general, true));
        let text = |r: &Value| r.to_string();
        let lost: Vec<String> = then.iter().filter(|r| !now.contains(r)).map(text).collect();
        let added: Vec<String> = now.iter().filter(|r| !then.contains(r)).map(text).collect();
        let listed = |change: &str| -> Vec<String> {
            PLAN_DIFFERENCES
                .iter()
                .filter(|(n, c, _, _)| *n == name && *c == change)
                .map(|(_, _, row, _)| row.to_string())
                .collect()
        };
        assert_eq!(
            (lost, added),
            (listed("lost"), listed("added")),
            "{name}: physical spans the plan changes"
        );
        // A save of the file from its stored answers (ADR P11): the intent made on the file as
        // it is. The file's PMI stands, with its numbers, and only storable answers are stored.
        // The rows v0.2.4 never asked (above) are approved as suggested, as a person saving it does.
        let mut approved = answers.clone();
        for q in rules::questions(&annotated, answers).unwrap() {
            if review["open"].as_array().unwrap().contains(&json!(q.id)) {
                approved.insert(q.id, q.default.unwrap());
            }
        }
        let saved = rules::apply(&annotated, &approved).unwrap();
        let (bytes, _) = writer::write_bytes(&loaded, &saved, Some(&approved)).unwrap();
        let back = part::load_bytes("rewritten.step", bytes).unwrap();
        assert_eq!(resume::answers_for(&back).unwrap(), Some(stored));
        let expected = existing::read_existing(&loaded).unwrap();
        if name == "chamfer" {
            // Both original numbers of the boss fit and the shared hole fit survive.
            assert_eq!((expected[0].number, expected[1].number), (Some(4), Some(3)));
        }
        // Every legacy field, as the file stated it (#77 metadata aside, which tests/pmi_origin.rs
        // checks on its own).
        let rows = existing::read_existing(&back).unwrap();
        let legacy = rows
            .into_iter()
            .map(|mut row| {
                row.origin = None;
                row.source = None;
                row
            })
            .collect::<Vec<_>>();
        let expected = expected
            .into_iter()
            .map(|mut row| {
                row.origin = None;
                row.source = None;
                row
            })
            .collect::<Vec<_>>();
        assert_eq!(legacy, expected);
        // The approved new rows are the table's, stated.
        let table = api::analyse(&back).unwrap()["table"]["rows"].clone();
        for id in review["open"].as_array().unwrap() {
            let row = table.as_array().unwrap().iter().find(|r| r["id"] == *id);
            assert_eq!(
                row.map(|r| &r["state"]),
                Some(&json!("stated")),
                "{name}: {id}"
            );
        }

        for evidence in [Some(&base["evidence"]), None] {
            let out = resume::rematch_answers(&loaded, &fs, answers, evidence, None).unwrap();
            assert_eq!(&out.answers, answers);
            assert!(out.unresolved.is_empty());
            assert_eq!(out.unverified.is_some(), evidence.is_none());
        }
        let mut wrong = base["evidence"].clone();
        wrong["faces"] = json!("another geometry");
        let out = resume::rematch_answers(&loaded, &fs, answers, Some(&wrong), None).unwrap();
        let key = "datum.A";
        assert!(!out.answers.contains_key(key));
        assert!(
            out.unresolved
                .iter()
                .any(|u| u.id == key && u.answer == json!([0]))
        );
    }
}

#[test]
fn saved_boss_dimensions_on_a_really_shortened_revision_keep_their_targets() {
    let old = part::load(&fixture("chamfer.step.gz"), None).unwrap();
    let new = part::load(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/revisions/gramil_shaft.shorter.step.gz"),
        None,
    )
    .unwrap();
    let r = revision::diff(&old, &new).unwrap();
    let boss = r.features.iter().find(|f| f.family == "bosses").unwrap();
    assert_eq!(boss.changes["sizes.height"].old, 37.6);
    assert_eq!(boss.changes["sizes.height"].new, 35.6);
    assert!(r.markdown("Shaft", None).contains("height 37.6 → 35.6"));
    // The new file states no requirement, so the old file's are listed removed; carrying them
    // to the new revision is not diff's (ADR P11).
    assert!(!r.pmi.items.is_empty());
    assert!(r.pmi.items.iter().all(|i| i.class == "removed"));
}

#[test]
fn turned_inside_fillets_use_the_existing_concave_description_path() {
    for (case, faces, radius) in [
        ("corpus/nist/nist_ftc_06_asme1_rd", vec![77, 78], 3.175),
        ("corpus/cadgenbench/flanged_spool_132", vec![86, 91], 10.),
    ] {
        let Some(input) = common::case(case).input() else {
            continue;
        };
        let loaded = part::load(&input, None).unwrap();
        let a = api::analyse(&loaded).unwrap();
        for face in faces {
            let f = a["features"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| {
                    f["family"] == "fillets"
                        && f["faces"].as_array().unwrap().contains(&json!(face))
                })
                .unwrap();
            assert_eq!(f["record"]["turned"], true);
            assert_eq!(f["record"]["side"], "concave");
            assert_eq!(f["record"]["radius"], radius);
            assert_eq!(f["description"], format!("R{radius} concave fillet"));
        }
        // Fillets have no dedicated interview operation. Their side must not change
        // the existing face-based surface questions, answers or PMI.
        let mut convex = a.clone();
        for f in convex["features"].as_array_mut().unwrap() {
            if f["family"] == "fillets" && f["record"]["turned"] == true {
                f["record"]["side"] = json!("convex");
                f.as_object_mut().unwrap().shift_remove("description");
            }
        }
        assert_eq!(
            rules::questions(&a, &Map::new()).unwrap(),
            rules::questions(&convex, &Map::new()).unwrap()
        );
    }
}
