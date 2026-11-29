//! Files specify-core 0.2.x wrote, reopened by this engine.
//!
//! - `files_written_by_0_2_are_read_and_resume_only_what_they_store`: each file specify-core
//!   0.2.x (Python) wrote (`tests/fixtures/oracle/**/written.step.gz`) loads; every part's PMI
//!   and settings read, its stored payload is found with its face count, and what resumes is
//!   exactly the stored answers. A schema 1 fingerprint of OpenCascade's centroids is not this
//!   engine's (Q14, `tests/resume.rs`), so most of these keep their answers without resuming.
//! - `ctc05_a_shared_location_is_written_when_one_of_its_holes_is_already_located`: a write of
//!   NIST CTC-05 from its captured accept-defaults intent.

mod common;

use serde_json::{Value, json};
use specify_pmi::existing::{part_settings, read_existing};
use specify_pmi::part::load;
use specify_pmi::resume::{answers_for, stored};
use specify_pmi::rules::Intent;

#[test]
fn files_written_by_0_2_are_read_and_resume_only_what_they_store() {
    let (mut parts, mut payloads_read, mut resumed) = (0, 0, 0);
    let mut failures = Vec::new();
    for c in common::cases() {
        if c.part().is_some() {
            continue;
        }
        let Some(written) = c.written_step() else {
            continue;
        };
        let file = specify_pmi::part::File::read(&written)
            .unwrap_or_else(|e| panic!("{}: the written file does not read: {e}", c.name));
        let payloads = stored(&file.bytes()[..]);
        for loaded in file
            .load_all()
            .unwrap_or_else(|e| panic!("{}: {e}", c.name))
        {
            let k = loaded.binding.part;
            let at = format!("{}#{k}", c.name);
            parts += 1;
            if let Err(e) = read_existing(&loaded) {
                failures.push(format!("{at}: {e}"));
            }
            if let Err(e) = part_settings(&loaded) {
                failures.push(format!("{at}: settings: {e}"));
            }
            let answers = match answers_for(&loaded) {
                Ok(answers) => answers,
                Err(e) => {
                    failures.push(format!("{at}: {e}"));
                    continue;
                }
            };
            let Some(payload) = payloads.get(&k) else {
                if answers.is_some() {
                    failures.push(format!("{at}: resumed with nothing stored"));
                }
                continue;
            };
            payloads_read += 1;
            if payload["face_count"] != json!(loaded.binding.face_count) {
                failures.push(format!("{at}: stored face count {}", payload["face_count"]));
            }
            match answers {
                Some(answers) if Value::Object(answers.clone()) == payload["answers"] => {
                    resumed += 1;
                }
                Some(answers) => failures.push(format!(
                    "{at}: resumed {answers:?}; stored {}",
                    payload["answers"]
                )),
                // A schema 1 fingerprint of OpenCascade's centroids, whose zeros carry other
                // signs, is not this engine's (Q14; tests/resume.rs).
                None => {}
            }
        }
    }
    println!("{parts} parts, {payloads_read} payloads read, {resumed} resumed");
    assert!(
        payloads_read > 0 && resumed > 0,
        "no files written by 0.2.x resume"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A location the planner shares across several holes is written unless the file already
/// locates every one of them: CTC-05's 263.525 from face 9 locates holes 37 (datum B, located
/// as the origin) and 51/53, 54/56, which nothing else locates in x, so it is written.
#[test]
fn ctc05_a_shared_location_is_written_when_one_of_its_holes_is_already_located() {
    let case = common::case("nist/nist_ctc_05_asme1_ap242");
    let input = case.input().unwrap();
    let intent = Intent::from_dict(&case.artifact("apply").expect("the captured intent")).unwrap();
    let answers = case.meta["answers"].as_object().cloned().unwrap();
    let source = load(&input, None).unwrap();
    let (bytes, _) = specify_pmi::writer::write_bytes(&source, &intent, Some(&answers)).unwrap();
    let loaded = specify_pmi::part::load_bytes("ctc05-shared.step", bytes).unwrap();
    // The general location is nominal only: the analysis lists it (the file's whole PMI).
    let analysis = specify_pmi::api::analyse(&loaded).unwrap();
    let ids = |e: &Value, key: &str| -> Vec<u64> {
        e[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .collect()
    };
    let found = analysis["existing"].as_array().unwrap().iter().any(|e| {
        e["kind"] == "dimension"
            && e["type"]
                .as_str()
                .is_some_and(|t| t.starts_with("Location_"))
            && ids(e, "faces") == [9]
            && [51, 53, 54, 56]
                .iter()
                .all(|f| ids(e, "faces2").contains(f))
    });
    assert!(found, "no location from face 9 to holes 51/53, 54/56");
}
