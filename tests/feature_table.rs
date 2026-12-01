//! The feature table (Specify 0.3.0, ADR P11): read from the file alone, per feature and kind.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Map, Value, json};
use specify_pmi::api;
use specify_pmi::part::{LoadedPart, load, load_bytes};
use specify_pmi::resume;

fn map(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn plate() -> LoadedPart {
    load(&common::fixtures().join("parts/plate.step"), None).unwrap()
}

fn fixture(name: &str) -> LoadedPart {
    load(&common::fixtures().join(name), None).unwrap()
}

fn table(loaded: &LoadedPart) -> (Value, Vec<String>) {
    let (analysis, warnings) = api::analyse_reporting(loaded).unwrap();
    (analysis["table"].clone(), warnings)
}

fn row<'a>(table: &'a Value, id: &str) -> &'a Value {
    table["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .unwrap_or_else(|| panic!("no row {id} in {table}"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "specify-feature-table-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn cli_write(
    part: &LoadedPart,
    analysis: &Value,
    answers: &Map<String, Value>,
    output: &Path,
    defaults: bool,
) -> Value {
    let result = cli_write_result(part, analysis, answers, output, defaults);
    assert!(
        result.status.success(),
        "{}: {}",
        part.path.display(),
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

fn cli_write_result(
    part: &LoadedPart,
    analysis: &Value,
    answers: &Map<String, Value>,
    output: &Path,
    defaults: bool,
) -> std::process::Output {
    let suggestions: Vec<_> = analysis["table"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        // The table also carries dormant follow-ups. Accept the interview's open
        // rows and its optional none decisions, as all-defaults did.
        .filter(|r| {
            defaults
                && r["state"] == "gap"
                && !r["suggestion"].is_null()
                && (r["open"] == true
                    || specify_pmi::feature_table::is_none_value(&r["suggestion"]))
        })
        .filter_map(|r| r["id"].as_str())
        .filter(|id| !answers.contains_key(*id))
        .collect();
    let edits = output.with_extension("edits.json");
    std::fs::write(
        &edits,
        json!({"fill":answers, "accept_suggestions":suggestions}).to_string(),
    )
    .unwrap();
    let mut cli = Command::new(env!("CARGO_BIN_EXE_specify-pmi"));
    cli.arg("write")
        .arg(&part.path)
        .arg(edits)
        .arg("-o")
        .arg(output);
    if part.part_count > 1 {
        cli.arg("--part").arg(part.binding.part.to_string());
    }
    cli.output().unwrap()
}

fn assert_no_open(table: &Value, case: &str) {
    let open: Vec<_> = table["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["open"] == true)
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert!(open.is_empty(), "{case} reopened with open rows: {open:?}");
}

/// Every approval writes its PMI (a datum's own general size too, #339): nothing is stored
/// under `no_pmi`.
fn assert_only_intentional_no_pmi(part: &LoadedPart, _analysis: &Value, case: &str) {
    let payloads = resume::stored(&part.bytes);
    if let Some(payload) = payloads.get(&part.binding.part) {
        assert!(
            payload.get("no_pmi").is_none(),
            "{case} stored PMI-bearing approvals under no_pmi: {}",
            payload["no_pmi"]
        );
    }
}

#[test]
fn ctc02_location_approval_is_not_stored_as_no_pmi() {
    let part = fixture("nist/nist_ctc_02_asme1_ap242.stp.gz");
    let analysis = api::analyse(&part).unwrap();
    let scratch = scratch("ctc02-location");
    let output = scratch.join("ctc02.step");
    cli_write(
        &part,
        &analysis,
        &map(json!({"part.material":"6061-T6"})),
        &output,
        true,
    );
    let reopened = load(&output, None).unwrap();
    let after = api::analyse(&reopened).unwrap();
    assert_no_open(&after["table"], "CTC-02");
    // Since #317 the file's datum A (its targets on face 411) is the plan's origin, so face
    // 151 is located from A (22), no longer from D (face 1).
    assert_eq!(
        row(&after["table"], "length:planes:151-411")["state"],
        "stated"
    );
    assert_only_intentional_no_pmi(&reopened, &after, "CTC-02");
    let existing = after["existing"].as_array().unwrap();
    assert!(
        existing.iter().any(|item| {
            item["type"] == "Location_LinearDistance"
                && common::near_json(&item["value"], 185.0)
                && item["basic"] == true
                && item["faces"] == json!([411])
                && [169, 170, 189, 190].iter().all(|f| {
                    item["faces2"]
                        .as_array()
                        .is_some_and(|faces| faces.contains(&json!(f)))
                })
                && [101, 102, 303, 304]
                    .iter()
                    .all(|f| !item["faces2"].as_array().unwrap().contains(&json!(f)))
        }),
        // Since #317 these holes are positioned in the frame A|C, so 185 is a basic location
        // from the file's datum A (face 411), no longer a general-tolerance one from D.
        "CTC-02: 185 must locate the positioned holes from datum A"
    );
    std::fs::remove_dir_all(scratch).unwrap();
}

#[test]
fn ctc03_reopen_does_not_ask_for_positions_the_file_locates() {
    let part = fixture("nist/nist_ctc_03_asme1_ap242.stp.gz");
    let analysis = api::analyse(&part).unwrap();
    let scratch = scratch("ctc03-location");
    let output = scratch.join("ctc03.step");
    cli_write(
        &part,
        &analysis,
        &map(json!({"part.material":"6061-T6"})),
        &output,
        true,
    );
    let reopened = load(&output, None).unwrap();
    let after = api::analyse(&reopened).unwrap();
    assert_no_open(&after["table"], "CTC-03");
    let table = &after["table"];
    // quiddity 0.7.0-rc.3 takes the x pitch's second witness on the row (16.17, not the
    // diagonal 11.12); the file's position on 16.17 then states it, so no row of its own.
    assert!(
        !table["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == "location:holes:18.19-16.17-0")
    );
    let row = row(table, "location:holes:16.17-11.12-1");
    assert_eq!(row["state"], "stated", "{row}");
    assert_eq!(row["value"], "datum B", "{row}");
    std::fs::remove_dir_all(scratch).unwrap();
}

#[test]
fn ctc04_writes_the_position_and_shared_locations_for_unpositioned_holes() {
    let part = fixture("nist/nist_ctc_04_asme1_ap242.stp.gz");
    let analysis = api::analyse(&part).unwrap();
    let scratch = scratch("ctc04");
    let output = scratch.join("ctc04.step");
    let pattern = "hole_patterns.linear:11.12.13.14.15.16.17.18.19.20";
    let location = "location:holes:330-25.26";
    assert_eq!(row(&analysis["table"], location)["open"], true);
    for kind in ["hole.frame", "hole.position"] {
        assert_eq!(
            row(&analysis["table"], &format!("{kind}:{pattern}"))["open"],
            true
        );
    }
    cli_write(
        &part,
        &analysis,
        &map(json!({"part.material":"6061-T6"})),
        &output,
        true,
    );
    let reopened = load(&output, None).unwrap();
    let after = api::analyse(&reopened).unwrap();
    assert_only_intentional_no_pmi(&reopened, &after, "CTC-04");
    assert_no_open(&after["table"], "CTC-04");
    for kind in ["hole.frame", "hole.position"] {
        let r = row(&after["table"], &format!("{kind}:{pattern}"));
        assert_eq!(r["state"], "stated", "{r}");
        assert!(
            r["requirements"].as_array().unwrap().iter().any(|item| {
                item["type"] == "Position"
                    && item["text"] == "⌖ ⌀0.75 A B C"
                    && item["faces"] == json!([11, 12, 13, 14, 15, 16, 17, 18, 19, 20])
            }),
            "{r}"
        );
    }
    for (value, faces) in [
        (5.0, json!([5, 6])),
        (115.0, json!([25, 26, 29, 30])),
        (
            66.25,
            json!([92, 93, 94, 113, 114, 115, 136, 137, 138, 139, 140, 141]),
        ),
    ] {
        assert!(
            after["existing"].as_array().unwrap().iter().any(|item| {
                item["type"] == "Location_LinearDistance"
                    && item["value"] == value
                    && item["origin"] == "general_tolerance"
                    && item["faces"] == json!([330])
                    && item["faces2"] == faces
            }),
            "CTC-04: missing {value} from datum E's face 330 to {faces}"
        );
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

#[test]
fn ctc04_one_pattern_does_not_close_the_position_of_its_identical_neighbour() {
    let part = fixture("nist/nist_ctc_04_asme1_ap242.stp.gz");
    let id = "hole.position:hole_patterns.linear:11.12.13.14.15.16.17.18.19.20";
    let (before, _) = table(&part);
    let first: Vec<_> = (11..=20).collect();
    let second: Vec<_> = (49..=58).collect();
    let both: Vec<_> = first.iter().chain(&second).copied().collect();
    assert_eq!(row(&before, id)["faces"], json!(both));
    assert_eq!(row(&before, id)["state"], "gap");
    let mut intent = specify_pmi::rules::Intent::new(serde_json::to_value(&part.binding).unwrap());
    intent.datums = [("A", vec![382]), ("B", vec![247, 248]), ("C", vec![3, 4])]
        .into_iter()
        .map(|(letter, faces)| map(json!({"letter":letter, "faces":faces})))
        .collect();
    intent.requirements.push(map(json!({
        "kind":"position", "feature":"hole_patterns.linear:49.50.51.52.53.54.55.56.57.58",
        "faces":second, "tolerance":0.75, "diametral":true, "datums":["A","B","C"]
    })));
    let (written, _) = specify_pmi::writer::write_bytes(&part, &intent, None).unwrap();
    let reopened = load_bytes("ctc04-one-position.step", written).unwrap();
    let (after, _) = table(&reopened);
    let r = row(&after, id);
    assert_eq!(r["faces"], json!(both));
    let positions: Vec<_> = r["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["type"] == "Position")
        .map(|item| item["faces"].clone())
        .collect();
    assert_eq!(positions, vec![json!(second)], "{r}");
    assert_eq!(
        r["state"], "gap",
        "the first pattern is still unpositioned: {r}"
    );
    assert_eq!(r["open"], true, "{r}");

    // Fill one unrelated gap. The CLI must report every gap on the saved file,
    // including the row for the first, unpositioned pattern.
    let dir = scratch("ctc04-open");
    let input = dir.join("ctc04.step");
    std::fs::write(&input, reopened.bytes.as_slice()).unwrap();
    let part = load(&input, None).unwrap();
    let analysis = api::analyse(&part).unwrap();
    assert_eq!(row(&analysis["table"], "part.material")["open"], true);
    let output = dir.join("saved.step");
    let report = cli_write(
        &part,
        &analysis,
        &map(json!({"part.material": "6061-T6"})),
        &output,
        false,
    );
    let saved = load(&output, None).unwrap();
    let (reopened_table, _) = table(&saved);
    assert_eq!(row(&reopened_table, "part.material")["value"], "6061-T6");
    assert_eq!(row(&reopened_table, id)["state"], "gap");
    let missing: Vec<_> = reopened_table["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["open"] == true)
        .filter_map(|row| row["id"].as_str())
        .collect();
    assert!(missing.contains(&id));
    assert_eq!(report["missing"], json!(missing), "{report}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ctc05_pattern_answers_are_stated_after_reopening() {
    // CTC-05 AP242 has the same holes as the corpus AP203 input, with faces 78–89.
    let scratch = scratch("ctc05");
    for (index, part) in [fixture("nist/nist_ctc_05_asme1_ap242.stp.gz")]
        .into_iter()
        .chain(
            common::corpus_dir()
                .map(|root| load(&root.join("nist/nist_ctc_05_asme1_rd.stp"), None).unwrap()),
        )
        .enumerate()
    {
        let (before, _) = table(&part);
        let feature = before["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|r| {
                (r["kind"] == "hole.position"
                    && r["suggestion"] == "0.72"
                    && r["feature"].as_str()?.starts_with("hole_patterns.linear:"))
                .then(|| r["feature"].as_str().unwrap())
            })
            .expect("CTC-05 clearance pattern");
        let function = format!("hole.function:{feature}");
        let position = format!("hole.position:{feature}");
        let mut partial_answers =
            map(json!({function.clone(): "clearance:M10", position.clone(): "0.72"}));
        let analysis = api::analyse(&part).unwrap();
        for q in api::questions(&analysis, &partial_answers).unwrap() {
            if matches!(q.id.as_str(), "datum.A" | "datum.B") {
                partial_answers.insert(q.id, q.default.unwrap());
            }
        }
        let saved = common::apply_edits(&part, json!({"fill": partial_answers}));
        let partial = load_bytes("ctc05.step", saved.bytes).unwrap();
        let (partial_table, _) = table(&partial);
        assert_eq!(row(&partial_table, &function)["state"], "stated");
        assert_eq!(row(&partial_table, &position)["state"], "stated");
        let saved_again = common::apply_edits(&partial, json!({"fill": partial_answers}));
        assert!(
            saved_again.report.written.is_empty(),
            "{:?}",
            saved_again.report
        );
        assert!(saved_again.unchanged);
        assert_eq!(
            table(&load_bytes("ctc05.step", saved_again.bytes).unwrap()).0,
            partial_table
        );
        let analysis = api::analyse(&part).unwrap();
        let answers = map(json!({
            "part.material":"6061-T6", function.clone():"clearance:M10", position.clone():"0.72"
        }));
        let output = scratch.join(format!("{index}.step"));
        cli_write(&part, &analysis, &answers, &output, true);
        let reopened = load(&output, None).unwrap();
        let analysis = api::analyse(&reopened).unwrap();
        let after = &analysis["table"];
        for (id, requirement) in [
            (&function, "⌀0.421901575 H11"),
            (&position, "⌖ ⌀0.028346457Ⓜ A B"),
        ] {
            let r = row(after, id);
            assert_eq!(r["state"], "stated", "{id}: {r}");
            assert!(!r["faces"].as_array().unwrap().is_empty(), "{r}");
            if index == 0 {
                assert_eq!(r["faces"], json!([79, 81, 83, 85, 87, 89]), "{r}");
            }
            assert!(r["value"].as_str().unwrap().contains(requirement), "{r}");
            assert!(
                !after["file_pmi"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|r| r["text"] == requirement),
                "{id}"
            );
        }
        assert_no_open(after, "CTC-05");
        let ids = |table: &Value| {
            table["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["id"].as_str().unwrap().to_owned())
                .collect::<BTreeSet<_>>()
        };
        assert_eq!(ids(&before), ids(after), "CTC-05 row IDs on reopen");
        let second = scratch.join(format!("{index}-again.step"));
        let report = cli_write(&reopened, &analysis, &Map::new(), &second, false);
        assert_eq!(report["written"], json!([]), "{report}");
        assert_eq!(table(&load(&second, None).unwrap()).0, *after, "{report}");
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

#[test]
fn enclosure_depth_reads_back_on_the_hole_function_row() {
    let part = fixture("parts/electronics-enclosure-base.step.gz");
    let analysis = api::analyse(&part).unwrap();
    let scratch = scratch("enclosure");
    let output = scratch.join("enclosure.step");
    cli_write(
        &part,
        &analysis,
        &map(json!({"part.material":"6061-T6"})),
        &output,
        true,
    );
    let (table, _) = table(&load(&output, None).unwrap());
    let depth = |r: &Value| r["number"] == "#12" && r["text"] == "8";
    let hole = row(
        &table,
        "hole.function:hole_patterns.rectangle:3.11.24.25.26.28.29.30",
    );
    assert_eq!(hole["state"], "stated", "{hole}");
    assert!(
        hole["requirements"].as_array().unwrap().iter().any(depth),
        "expected enclosure depth #12 on its hole function row: {hole}"
    );
    assert!(!table["file_pmi"].as_array().unwrap().iter().any(depth));
    std::fs::remove_dir_all(scratch).unwrap();
}

#[test]
fn ctc05_depths_read_back_on_the_hole_function_rows() {
    let part = fixture("nist/nist_ctc_05_asme1_ap242.stp.gz");
    let analysis = api::analyse(&part).unwrap();
    let scratch = scratch("ctc05-depths");
    let output = scratch.join("ctc05.step");
    cli_write(
        &part,
        &analysis,
        &map(json!({"part.material":"6061-T6"})),
        &output,
        true,
    );
    let (table, _) = table(&load(&output, None).unwrap());
    for (id, value, faces) in [
        (
            "hole.function:hole_patterns.set:29.30.31.32.33.34.35.36",
            "1.2",
            json!([23, 27]),
        ),
        (
            "hole.function:hole_patterns.set:39.41.42.44.45.47.48.50.51.53.54.56.57.59.60.62.63.65.66.68",
            "0.5",
            json!([4, 5, 40, 43, 46, 49, 52, 55, 58, 61, 64, 67]),
        ),
    ] {
        let depth = |r: &Value| {
            r["number"].is_string()
                && r["type"] == "Location_LinearDistance"
                && r["text"] == value
                && r["faces"] == faces
        };
        let hole = row(&table, id);
        assert_eq!(hole["state"], "stated", "{hole}");
        assert!(
            hole["requirements"].as_array().unwrap().iter().any(&depth),
            "missing depth {value} on {hole}"
        );
        assert!(!table["file_pmi"].as_array().unwrap().iter().any(depth));
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

/// The rows as (id, state, value), and the file PMI's notation: what the table says,
/// without characteristic numbers.
fn shape(table: &Value) -> (Vec<(String, String, Value)>, Vec<String>) {
    let rows = table["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["id"].as_str().unwrap().to_string(),
                r["state"].as_str().unwrap().to_string(),
                r["value"].clone(),
            )
        })
        .collect();
    let file = table["file_pmi"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["text"].as_str().unwrap().to_string())
        .collect();
    (rows, file)
}

fn write(loaded: &LoadedPart, answers: &Map<String, Value>, stored: bool) -> Vec<u8> {
    let analysis = api::analyse(loaded).unwrap();
    let intent = api::apply(&analysis, answers, true).unwrap();
    common::whole_intent::write_bytes(
        loaded.bytes.to_vec(),
        &[(intent, stored.then(|| answers.clone()))],
    )
    .unwrap()
    .0
}

/// `bytes` with every requirement copied by haecceity's own writer onto the bare plate: the
/// same PMI, written by another tool (no Specify marker, no stored answers, no numbers).
fn as_another_tool(bytes: &[u8]) -> Vec<u8> {
    use haecceity::p21::Document;
    use haecceity::pmi;
    let defs = haecceity::step::read_part_definitions(bytes).unwrap();
    let read = pmi::read(&Document::parse(bytes.to_vec()).unwrap(), &defs).unwrap();
    let mut copied = read.parts[0].clone();
    for t in &mut copied.tolerances {
        t.description = None;
    }
    copied.attributes.retain(|set| {
        !resume::is_answers(set) && set.name != specify_pmi::characteristics::PROPERTY
    });
    let bare = plate().bytes.to_vec();
    let doc = Document::parse(bare).unwrap();
    let defs = haecceity::step::read_part_definitions(doc.bytes()).unwrap();
    let (edit, _) = pmi::write(
        &doc,
        &defs,
        &[(pmi::PartId(0), copied)],
        pmi::write::Mode::Replace,
        pmi::write::PresentationPolicy::RemovePresentation,
    )
    .unwrap();
    doc.apply(&edit).unwrap().bytes
}

#[test]
fn another_tools_requirement_and_specifys_give_the_same_table() {
    let answers = map(json!({
        "part.material": "6082-T6",
        "hole.position:holes:12": "0.1",
        "datum.A.flatness": "0.05",
    }));
    let specify = write(&plate(), &answers, false);
    let other = as_another_tool(&specify);
    let (mine, _) = table(&load_bytes("plate.step", specify).unwrap());
    let (theirs, _) = table(&load_bytes("plate.step", other).unwrap());
    assert_eq!(shape(&mine), shape(&theirs));
    // The answers' requirements are stated in both, whoever wrote them.
    for t in [&mine, &theirs] {
        for id in ["hole.position:holes:12", "datum.A.flatness", "datum.A"] {
            assert_eq!(row(t, id)["state"], "stated", "{id}: {t}");
        }
        assert!(
            row(t, "hole.position:holes:12")["value"]
                .as_str()
                .unwrap()
                .contains("⌖ ⌀0.1 A B C"),
            "{t}"
        );
    }
}

#[test]
fn a_gap_whose_suggestion_is_none_is_not_open() {
    let (t, _) = table(&plate());
    // Every feature-and-kind of a bare part is a gap.
    assert!(
        t["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["state"] == "gap"),
        "{t}"
    );
    for id in [
        "datum.A.flatness",
        "part.coating",
        "part.heat_treatment",
        "part.notes",
    ] {
        let r = row(&t, id);
        assert_eq!(r["open"], false, "{r}");
    }
    assert_eq!(row(&t, "datum.A.flatness")["suggestion"], "none");
    // A gap with a suggestion that writes a requirement is open, and so is one with none at
    // all (the material).
    assert_eq!(row(&t, "hole.position:holes:12")["open"], true);
    assert_eq!(row(&t, "hole.position:holes:12")["suggestion"], "0.25");
    assert_eq!(row(&t, "part.material")["open"], true);
    assert_eq!(row(&t, "part.material")["suggestion"], Value::Null);
    assert!(t["decided_none"].as_array().unwrap().is_empty());
    assert!(t["file_pmi"].as_array().unwrap().is_empty());
}

#[test]
fn decided_none_is_remembered() {
    let answers = map(json!({
        "part.material": "6082-T6",
        "datum.A.flatness": "none",
        "part.coating": "None (as machined)",
        "hole.position:holes:12": "0.1",
    }));
    let bytes = write(&plate(), &answers, true);
    let (t, _) = table(&load_bytes("plate.step", bytes.clone()).unwrap());
    for id in ["datum.A.flatness", "part.coating"] {
        assert_eq!(row(&t, id)["state"], "decided_none", "{id}: {t}");
        assert_eq!(row(&t, id)["open"], false);
    }
    let decided = t["decided_none"].as_array().unwrap();
    assert!(decided.contains(&json!("datum.A.flatness")), "{t}");
    assert!(decided.contains(&json!("part.coating")), "{t}");
    // Stated requirements are not stored: the file states them.
    let stored = &resume::stored(&bytes)[&0];
    let saved = stored["answers"].as_object().unwrap();
    assert_eq!(saved["datum.A.flatness"], "none");
    assert!(!saved.contains_key("hole.position:holes:12"), "{saved:?}");
    assert!(!saved.contains_key("part.material"), "{saved:?}");
    assert_eq!(row(&t, "hole.position:holes:12")["state"], "stated");
}

#[test]
fn a_0_2_files_repeats_are_ignored_on_read_and_dropped_at_save() {
    // Specify 0.2 stored every answer beside the PMI that states it.
    let old = fixture("revisions/spindle_pmi.old.step.gz");
    let stored = &resume::stored(&old.bytes)[&0]["answers"];
    assert_eq!(stored["hole.position:holes:14"], "0.3", "{stored}");
    let (analysis, warnings) = api::analyse_reporting(&old).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let resumed = analysis["resume"]["answers"].as_object().unwrap();
    // Read back: only what leaves no PMI behind.
    for id in resumed.keys() {
        assert!(
            id == "part.locating" || specify_pmi::feature_table::is_none_value(&resumed[id]),
            "{id} repeats the file's PMI: {resumed:?}"
        );
    }
    let before = analysis["table"].clone();
    assert_eq!(row(&before, "hole.position:holes:14")["state"], "stated");
    assert!(
        row(&before, "hole.position:holes:14")["value"]
            .as_str()
            .unwrap()
            .contains("⌖ ⌀0.3")
    );
    // #314: the plan now measures the flats from the turned diameter's tangent (a curved end),
    // which 0.2 never asked: those two rows are new questions, approved here as suggested.
    // (The turned envelope's 2.6-8 is conveyed by the file's stored 3 from plane 10 to 8,
    // which reaches the planner as stated since decision 3. Since quiddity 8979d52a's D8 fix,
    // 12 is located once, by the file's stored 4.75 from 4: no 0.1-12 beside it.)
    let curved = ["length:planes:0.1-4", "length:planes:0.1-2.6"];
    let mut answers = resumed.clone();
    for id in curved {
        assert_eq!(row(&before, id)["state"], "gap", "{id}");
        answers.insert(id.into(), row(&before, id)["suggestion"].clone());
    }
    // A save with the session's answers drops the repeats from the file, and changes no other
    // requirement.
    let intent = api::apply(&analysis, &answers, false).unwrap();
    let (saved, _) =
        common::whole_intent::write_bytes(old.bytes.to_vec(), &[(intent, Some(answers.clone()))])
            .unwrap();
    let now = &resume::stored(&saved)[&0]["answers"];
    assert_eq!(now, &Value::Object(resumed.clone()));
    let reopened = load_bytes("spindle.step", saved).unwrap();
    let (after, warnings) = table(&reopened);
    assert!(warnings.is_empty(), "{warnings:?}");
    for id in curved {
        assert_eq!(row(&after, id)["state"], "stated", "{id}");
    }
    let (rows_before, file_before) = shape(&before);
    let (rows_after, file_after) = shape(&after);
    let others = |rows: Vec<(String, String, Value)>| -> Vec<_> {
        rows.into_iter()
            .filter(|r| !curved.contains(&r.0.as_str()))
            .collect()
    };
    assert_eq!(others(rows_before), others(rows_after));
    // The new locations are on their rows (stated), not unattached file PMI.
    assert_eq!(file_before, file_after);
    assert_eq!(before["decided_none"], after["decided_none"]);
    let numbers = |t: &Value| -> Vec<Value> {
        t["rows"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| r["requirements"].as_array().cloned().unwrap_or_default())
            .map(|q| q["number"].clone())
            .collect()
    };
    let numbered = numbers(&after);
    assert!(numbers(&before).iter().all(|n| numbered.contains(n)));
}

#[test]
fn a_stored_answer_whose_pmi_was_deleted_is_a_gap_again_mentioned_once() {
    // The edited plate stores flatness 0.05 on datum A; the file no longer has it.
    let edited = fixture("resume-p9/edited-plate.step.gz");
    let (analysis, warnings) = api::analyse_reporting(&edited).unwrap();
    let t = &analysis["table"];
    assert_eq!(row(t, "datum.A.flatness")["state"], "gap");
    let mentions: Vec<_> = warnings
        .iter()
        .filter(|w| w.contains("datum.A.flatness"))
        .collect();
    assert_eq!(mentions.len(), 1, "{warnings:?}");
    // The stored position 0.1 the file changed to 0.2: the file's value is shown, no
    // conflict.
    assert_eq!(row(t, "hole.position:holes:12")["state"], "stated");
    assert!(
        row(t, "hole.position:holes:12")["value"]
            .as_str()
            .unwrap()
            .contains("⌖ ⌀0.2")
    );
    assert!(analysis["resume"].get("conflicts").is_none());
    assert!(analysis["resume"].get("foreign").is_none());
    // The deletion stands: a save (the "none" suggestions taken, as the old interview
    // requires) does not bring it back, and the next opening says nothing.
    let answers = analysis["resume"]["answers"].as_object().unwrap().clone();
    let intent = api::apply(&analysis, &answers, true).unwrap();
    let (saved, _) =
        common::whole_intent::write_bytes(edited.bytes.to_vec(), &[(intent, Some(answers))])
            .unwrap();
    let (t, warnings) = table(&load_bytes("plate.step", saved).unwrap());
    assert_eq!(row(&t, "datum.A.flatness")["state"], "gap");
    assert!(
        !warnings.iter().any(|w| w.contains("datum.A.flatness")),
        "{warnings:?}"
    );
}

#[test]
fn pmi_on_no_recognised_feature_is_file_pmi() {
    let edited = fixture("resume-p9/edited-plate.step.gz");
    let (t, _) = table(&edited);
    // general dimensions are rows (Paul, 2026-11-21). The plate's #5 is a stated length.
    let length = row(&t, "length:planes:0-5");
    assert_eq!(length["state"], "stated");
    assert_eq!(length["requirements"][0]["number"], "#5");
    assert_eq!(length["requirements"][0]["type"], "Location_LinearDistance");
    assert_eq!(length["requirements"][0]["faces"], json!([0, 5]));
    assert!(
        t["file_pmi"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["number"] != "#5")
    );

    // An imported surface profile with no recognised owning feature still appears as file PMI.
    let (foreign, _) = table(&fixture("nist/solid-edge-ctc01.step.gz"));
    let profile = |item: &Value| item["type"] == "ProfileOfSurface" && item["faces"] == json!([6]);
    assert!(foreign["file_pmi"].as_array().unwrap().iter().any(profile));
    for r in foreign["rows"].as_array().unwrap() {
        assert!(
            !r["requirements"]
                .as_array()
                .into_iter()
                .flatten()
                .any(profile),
            "{r}"
        );
    }
}

/// The ids `review` asks and counts open, for `analysis` with its resumed answers.
fn asked(analysis: &Value) -> (Vec<String>, Vec<String>) {
    let answers = analysis["resume"]["answers"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let review = api::review(analysis, &answers).unwrap();
    let ids = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|q| q.as_str().or_else(|| q["id"].as_str()).map(str::to_owned))
            .collect()
    };
    (ids(&review["questions"]), ids(&review["open"]))
}

/// Questions and the table agree: nothing the file states is asked, and a feature-and-kind is
/// open in `questions` exactly when the table counts it open (a gap whose suggestion writes
/// nothing is open in neither).
fn agree(analysis: &Value) {
    let (questions, open) = asked(analysis);
    let rows = analysis["table"]["rows"].as_array().unwrap();
    for r in rows {
        let id = r["id"].as_str().unwrap().to_string();
        if r["state"] == "stated" {
            assert!(!questions.contains(&id), "{id} is stated but asked");
        }
        if r["open"] == true {
            assert!(
                open.contains(&id),
                "{id} is open in the table, not in questions"
            );
        }
    }
    let mut rowless = Vec::new();
    for id in &open {
        match rows.iter().find(|r| r["id"] == *id) {
            Some(r) => assert_eq!(
                r["open"], true,
                "{id} is open in questions, not in the table: {r}"
            ),
            None => rowless.push(id.clone()),
        }
    }
    // The open questions with no row are exactly the open choices that are not
    // requirements (today `part.locating` alone, when it is open).
    let choices: Vec<_> = open
        .iter()
        .filter(|id| !specify_pmi::feature_table::is_requirement(id))
        .cloned()
        .collect();
    assert_eq!(rowless, choices, "open with no table row");
    assert!(
        choices.iter().all(|id| id == "part.locating"),
        "{choices:?}"
    );
}

#[test]
fn questions_and_the_table_agree_on_what_is_open() {
    for name in [
        "parts/plate.step",
        "spindle.step",
        "revisions/enclosure_pmi.old.step.gz",
    ] {
        let part = load(&common::fixtures().join(name), None).unwrap();
        agree(&api::analyse(&part).unwrap());
    }
    // The plate's "none" suggestions are gaps, not open, in both.
    let analysis = api::analyse(&plate()).unwrap();
    let (_, open) = asked(&analysis);
    // Its one open question with no row is the locating choice.
    assert!(open.contains(&"part.locating".to_string()), "{open:?}");
    assert!(
        analysis["table"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["id"] != "part.locating")
    );
    for id in ["datum.A.flatness", "part.coating", "part.notes"] {
        assert!(!open.contains(&id.to_string()), "{id}");
    }
}

#[test]
fn a_hole_with_its_position_stated_is_still_asked_its_thread() {
    let plate = plate();
    let analysis = api::analyse(&plate).unwrap();
    let answers = map(json!({"part.material": "6082-T6"}));
    let mut intent = specify_pmi::rules::apply_with_defaults(&analysis, &answers, true).unwrap();
    // Only the hole's position is written: its thread (hole.function) is left out.
    intent
        .requirements
        .retain(|r| r.get("question") != Some(&json!("hole.function:holes:12")));
    let bytes = common::whole_intent::write_bytes(plate.bytes.to_vec(), &[(intent, Some(answers))])
        .unwrap()
        .0;
    let reopened = api::analyse(&load_bytes("plate.step", bytes).unwrap()).unwrap();
    let t = &reopened["table"];
    assert_eq!(row(t, "hole.position:holes:12")["state"], "stated");
    assert_eq!(row(t, "hole.function:holes:12")["state"], "gap");
    let (questions, open) = asked(&reopened);
    assert!(
        questions.contains(&"hole.function:holes:12".to_string()),
        "{questions:?}"
    );
    assert!(
        open.contains(&"hole.function:holes:12".to_string()),
        "{open:?}"
    );
    assert!(!questions.contains(&"hole.position:holes:12".to_string()));
    agree(&reopened);
}

#[test]
fn a_knurl_states_its_diameter_on_the_spindle() {
    let spindle = load(&common::fixtures().join("spindle.step"), None).unwrap();
    let (analysis, warnings) = api::analyse_reporting(&spindle).unwrap();
    let t = &analysis["table"];
    let knurled = row(t, "diameter.fit:turned_steps:9");
    assert_eq!(knurled["state"], "stated", "{knurled}");
    assert!(knurled["value"].as_str().unwrap().contains("knurl"));
    assert!(
        !t["file_pmi"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["type"] == "knurl"),
        "{t}"
    );
    assert!(
        !warnings
            .iter()
            .any(|w| w.contains("no requirement for this answer in the file")),
        "{warnings:?}"
    );
    // The thread the file states is not asked; the other hole is.
    let (questions, _) = asked(&analysis);
    assert!(!questions.contains(&"hole.function:holes:3.5".to_string()));
    assert!(questions.contains(&"hole.function:holes:7".to_string()));
    agree(&analysis);
}

#[test]
fn a_general_hole_writes_its_size_so_its_answer_is_not_stored() {
    let plate = plate();
    let analysis = api::analyse(&plate).unwrap();
    let answers = map(json!({"part.material": "6082-T6", "hole.function:holes:9": "general"}));
    let intent = specify_pmi::rules::apply_with_defaults(&analysis, &answers, true).unwrap();
    let bytes = common::whole_intent::write_bytes(
        plate.bytes.to_vec(),
        &[(intent.clone(), Some(answers.clone()))],
    )
    .unwrap()
    .0;
    let stored = &resume::stored(&bytes)[&0]["answers"];
    assert!(stored.get("hole.function:holes:9").is_none(), "{stored}");
    let (t, _) = table(&load_bytes("plate.step", bytes).unwrap());
    assert_eq!(row(&t, "hole.function:holes:9")["state"], "stated");
    // Its dimension deleted (the file written without it, with the answers the first file
    // stores: not the hole's, which wrote its size): a gap, not decided none.
    let mut without = intent;
    let on_nine = |r: &Map<String, Value>| r.get("faces") == Some(&json!([9]));
    without.general.retain(|r| !on_nine(r));
    without.requirements.retain(|r| !on_nine(r));
    let mut kept = answers;
    kept.shift_remove("hole.function:holes:9");
    let bytes = common::whole_intent::write_bytes(plate.bytes.to_vec(), &[(without, Some(kept))])
        .unwrap()
        .0;
    let (t, _) = table(&load_bytes("plate.step", bytes).unwrap());
    let hole = row(&t, "hole.function:holes:9");
    assert_eq!(hole["state"], "gap", "{hole}");
    assert!(
        !t["decided_none"]
            .as_array()
            .unwrap()
            .contains(&json!("hole.function:holes:9"))
    );
}

#[test]
fn a_direct_intent_measuring_a_stated_feature_otherwise_is_not_added() {
    let p = plate();
    let mut intent = specify_pmi::rules::Intent::new(serde_json::to_value(&p.binding).unwrap());
    intent.datums.push(map(json!({"letter":"A", "faces":[4]})));
    // D8: a location states its own direction only, so the first measures x (from face 0).
    intent.requirements.push(map(
        json!({"kind":"location", "faces":[9], "reference":[0], "distance":50., "basic":true}),
    ));
    let first = common::whole_intent::write_bytes(p.bytes.to_vec(), &[(intent.clone(), None)])
        .unwrap()
        .0;
    let first = load_bytes("plate.step", first).unwrap();
    let locations = |l: &LoadedPart| {
        specify_pmi::existing::read_existing(l)
            .unwrap()
            .iter()
            .filter(|e| e.r#type.starts_with("Location_"))
            .count()
    };
    assert_eq!(locations(&first), 1);
    // The same feature-and-kind measured from another reference: the file's stands.
    let mut other = specify_pmi::rules::Intent::new(serde_json::to_value(&first.binding).unwrap());
    // D8: from the other end face 5, in the same direction (x) the file already locates.
    other.requirements.push(map(
        json!({"kind":"location", "faces":[9], "reference":[5], "distance":50., "basic":true}),
    ));
    let (bytes, report) =
        common::whole_intent::write_bytes(first.bytes.to_vec(), &[(other, None)]).unwrap();
    assert_eq!(locations(&load_bytes("plate.step", bytes).unwrap()), 1);
    assert!(
        report
            .not_written
            .iter()
            .any(|l| l.contains("the file already states it")),
        "{:?}",
        report.not_written
    );
}

/// Position mode, one hole located by a ± location dimension and no position tolerance: the
/// file locates it, so it is stated (Paul, 2026-11-21: a hole is never located twice by two
/// schemes). It is not asked, and a save writes no position tolerance for it.
#[test]
fn a_hole_located_by_a_plus_minus_dimension_is_stated_in_position_mode() {
    let p = plate();
    let mut intent = specify_pmi::rules::Intent::new(serde_json::to_value(&p.binding).unwrap());
    for (letter, faces) in [("A", [2]), ("B", [1]), ("C", [0])] {
        intent
            .datums
            .push(map(json!({"letter": letter, "faces": faces})));
    }
    intent.requirements.push(map(json!({
        "kind": "location", "faces": [12], "reference": [0],
        "distance": 95., "upper": 0.1, "lower": -0.1,
    })));
    // D8: a hole is stated when located in every direction it needs, so y (from B) too.
    intent.requirements.push(map(json!({
        "kind": "location", "faces": [12], "reference": [1],
        "distance": 30., "upper": 0.1, "lower": -0.1,
    })));
    let bytes = common::whole_intent::write_bytes(p.bytes.to_vec(), &[(intent, None)])
        .unwrap()
        .0;
    let located = load_bytes("plate.step", bytes).unwrap();
    let analysis = api::analyse(&located).unwrap();
    let hole = "hole.position:holes:12";
    let r = row(&analysis["table"], hole);
    assert_eq!(r["state"], "stated", "{r}");
    assert!(r["value"].as_str().unwrap().contains("95 ±0.1"), "{r}");
    let (questions, _) = asked(&analysis);
    assert!(!questions.contains(&hole.to_string()), "{questions:?}");
    assert_eq!(analysis["part"].get("locating"), None);
    // A save with every default taken (position tolerances for holes that have nothing).
    let answers = map(json!({"part.material": "6082-T6", "part.locating": "position tolerances"}));
    let save = api::apply(&analysis, &answers, true).unwrap();
    assert!(
        !save
            .requirements
            .iter()
            .any(|r| r["kind"] == "position" && r["faces"] == json!([12])),
        "{:?}",
        save.requirements
    );
    let (saved, report) =
        common::whole_intent::write_bytes(located.bytes.to_vec(), &[(save, Some(answers))])
            .unwrap();
    let positions = specify_pmi::existing::read_existing(&load_bytes("plate.step", saved).unwrap())
        .unwrap()
        .into_iter()
        .filter(|e| e.r#type == "Position" && e.faces == [12])
        .count();
    assert_eq!(positions, 0, "{:?}", report.written);
}

/// A blind hole's depth, a location dimension to its floor, does not locate the hole: its
/// position row stays a gap (the hole's faces are its bore; the floor is not one of them).
#[test]
fn a_depth_dimension_to_a_hole_floor_does_not_locate_the_hole() {
    let shaft = load(&common::fixtures().join("parts/GRM-02_shaft.step"), None).unwrap();
    let mut intent = specify_pmi::rules::Intent::new(serde_json::to_value(&shaft.binding).unwrap());
    intent
        .datums
        .push(map(json!({"letter": "A", "faces": [0]})));
    // Hole 15's floor is face 16: a 3.5 mm depth from the end face 7.
    intent.requirements.push(map(json!({
        "kind": "location", "faces": [16], "reference": [7], "distance": 3.5,
        "upper": 0.1, "lower": -0.1,
    })));
    let bytes = common::whole_intent::write_bytes(shaft.bytes.to_vec(), &[(intent, None)])
        .unwrap()
        .0;
    let written = load_bytes("shaft.step", bytes).unwrap();
    assert!(
        specify_pmi::existing::read_existing(&written)
            .unwrap()
            .iter()
            .any(|e| e.r#type.starts_with("Location_")
                && (e.faces.contains(&16) || e.faces2.contains(&16))),
        "the depth is written"
    );
    let (t, _) = table(&written);
    assert_eq!(row(&t, "hole.position:holes:15.16")["state"], "gap");
}

#[test]
fn a_size_on_a_hole_floor_is_not_a_bore_size() {
    let shaft = fixture("parts/GRM-02_shaft.step");
    let mut intent = specify_pmi::rules::Intent::new(json!(shaft.binding));
    intent.requirements.push(map(json!({
        "kind":"size", "size_kind":"size", "faces":[16], "nominal":3.5, "general":true
    })));
    let (bytes, _) =
        common::whole_intent::write_bytes(shaft.bytes.to_vec(), &[(intent, None)]).unwrap();
    let saved = load_bytes("shaft.step", bytes).unwrap();
    let (table, _) = table(&saved);
    let hole = row(&table, "hole.function:holes:15.16");
    assert_eq!(hole["state"], "gap", "{hole}");
    assert!(
        table["file_pmi"].as_array().unwrap().iter().any(|r| {
            r["type"].as_str().unwrap().starts_with("Size_") && r["faces"] == json!([16])
        }),
        "{table}"
    );
}

/// A file whose datums the rules cannot take as answers still analyses (a table problem never
/// fails analyse): NIST FTC-09 part 0's datum E is four faces that form no one datum feature.
#[test]
fn nist_ftc09_part_0_analyses_and_lists_its_pmi() {
    let path = common::fixtures().join("nist/nist_ftc_09_asme1_ap242-e1.stp.gz");
    let analysis = api::analyse(&load(&path, Some(0)).unwrap()).unwrap();
    let existing = analysis["existing"].as_array().unwrap();
    assert!(!existing.is_empty());
    let table = &analysis["table"];
    let listed =
        table["rows"].as_array().unwrap().len() + table["file_pmi"].as_array().unwrap().len();
    assert!(listed > 0, "{table}");
    agree(&analysis);
}

/// NIST CTC-02 (its datums form questions the rules refused before) analyses too.
#[test]
fn nist_ctc02_analyses_and_lists_its_pmi() {
    let path = common::fixtures().join("nist/nist_ctc_02_asme1_ap242.stp.gz");
    let analysis = api::analyse(&load(&path, None).unwrap()).unwrap();
    assert!(!analysis["existing"].as_array().unwrap().is_empty());
    agree(&analysis);
}

/// P9 / D1 (Paul): a general-tolerance answer writes only its note. Answering the material
/// and "ISO 2768-m" and saving as the editor does (the preview, plus the unasked rows) adds no
/// dimension; every hole's size and location stays a gap with its suggestion, to be approved
/// one by one or with "accept suggestions".
fn the_general_tolerance_writes_only_its_note(loaded: &LoadedPart, name: &str) {
    let analysis = api::analyse(loaded).unwrap();
    // Every dimension in the file, those written under the general tolerance included.
    let dimensions = |l: &LoadedPart| {
        specify_pmi::existing::read(l)
            .unwrap()
            .model()
            .dimensions
            .len()
    };
    let before = dimensions(loaded);
    let answers = map(json!({"part.material": "6082-T6", "part.general_tolerance": "ISO 2768-m"}));
    let mut intent = api::preview(&analysis, &answers).unwrap();
    intent
        .requirements
        .extend(specify_pmi::rules::unasked_rows(&analysis, &answers).unwrap());
    let (bytes, report) =
        specify_pmi::writer::write_bytes(loaded, &intent, Some(&answers)).unwrap();
    let saved = load_bytes(name, bytes).unwrap();
    assert_eq!(dimensions(&saved), before, "{:?}", report.written);
    let reopened = api::analyse(&saved).unwrap();
    assert_eq!(reopened["part"]["general_tolerance"], "ISO 2768-m");
    let rows: Vec<&Value> = reopened["table"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| {
            [
                "hole.position:",
                "hole.location:",
                "hole.function:",
                "diameter.fit:",
            ]
            .iter()
            .any(|p| r["id"].as_str().unwrap().starts_with(p))
        })
        .collect();
    assert!(
        rows.iter()
            .any(|r| r["id"].as_str().unwrap().starts_with("hole.function:")),
        "no hole size rows: {rows:?}"
    );
    // Every size and location row the save could have stated is a gap with its suggestion,
    // unless the file stated it before the save.
    let (old, _) = table(loaded);
    for r in rows {
        let id = r["id"].as_str().unwrap();
        if old["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["id"] == id && o["state"] == "stated")
        {
            continue;
        }
        assert_eq!(r["state"], "gap", "{r}");
        assert!(r["suggestion"].is_string(), "{r}");
    }
}

#[test]
fn a_general_tolerance_answer_writes_only_its_note_on_the_plate() {
    the_general_tolerance_writes_only_its_note(&plate(), "plate.step");
}

#[test]
fn a_general_tolerance_answer_writes_only_its_note_on_the_alpha7_part() {
    the_general_tolerance_writes_only_its_note(
        &fixture("thread-depth-alpha7.step.gz"),
        "alpha7.step",
    );
}

// --- D8: one location dimension locates a whole line, per direction ------------------------

/// The plate with `datums` and the location `dimensions` (located faces, reference faces,
/// distance) written by another tool's intent, its locating choice stored as `locating`.
fn located_plate(
    datums: &[(&str, &[u64])],
    dimensions: &[(&[u64], &[u64], f64)],
    locating: &str,
) -> LoadedPart {
    let p = plate();
    let mut intent = specify_pmi::rules::Intent::new(serde_json::to_value(&p.binding).unwrap());
    for (letter, faces) in datums {
        intent
            .datums
            .push(map(json!({"letter": letter, "faces": faces})));
    }
    for (faces, reference, distance) in dimensions {
        intent.requirements.push(map(json!({
            "kind": "location", "faces": faces, "reference": reference,
            "distance": distance, "upper": 0.1, "lower": -0.1,
        })));
    }
    let answers = map(json!({"part.locating": locating}));
    let bytes = common::whole_intent::write_bytes(p.bytes.to_vec(), &[(intent, Some(answers))])
        .unwrap()
        .0;
    load_bytes("plate.step", bytes).unwrap()
}

const ABC: [(&str, &[u64]); 3] = [("A", &[2]), ("B", &[1]), ("C", &[0])];
const PATTERN: &str = "hole_patterns.grid:6.7.8.10.11.13";

/// The location dimensions `loaded` states (those under the general tolerance too), as
/// (located faces, reference faces).
fn locations(loaded: &LoadedPart) -> Vec<(Vec<usize>, Vec<usize>)> {
    let ids = |v: &Value| -> Vec<usize> {
        v.as_array()
            .into_iter()
            .flatten()
            .map(|f| f.as_u64().unwrap() as usize)
            .collect()
    };
    api::analyse(loaded).unwrap()["existing"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"].as_str().unwrap().starts_with("Location_"))
        .map(|e| (ids(&e["faces2"]), ids(&e["faces"])))
        .collect()
}

/// Paul's example: one 50 from the left edge (datum C) to the 6× pattern's centre line. The
/// pattern is located in x by it, and so is the Ø8 hole, whose axis lies on that line: both
/// are asked y alone, and a save with every suggestion taken writes no second x location.
#[test]
fn one_dimension_locates_every_hole_on_its_line() {
    let loaded = located_plate(&ABC, &[(&[6, 7, 8, 10, 11, 13], &[0], 50.)], "± dimensions");
    let analysis = api::analyse(&loaded).unwrap();
    let t = &analysis["table"];
    for id in [
        format!("hole.location:{PATTERN}"),
        "hole.location:holes:9".to_string(),
    ] {
        let r = row(t, &id);
        assert_eq!(r["state"], "gap", "{r}");
        assert_eq!(r["missing"], json!(["y"]), "{r}");
        assert!(
            r["requirements"][0]["text"]
                .as_str()
                .unwrap()
                .starts_with("50 "),
            "{r}"
        );
    }
    agree(&analysis);
    let answers = map(json!({"part.material": "6082-T6", "part.locating": "± dimensions"}));
    let intent = api::apply(&analysis, &answers, true).unwrap();
    let (saved, report) =
        common::whole_intent::write_bytes(loaded.bytes.to_vec(), &[(intent, Some(answers))])
            .unwrap();
    let saved = load_bytes("plate.step", saved).unwrap();
    let on_the_line = [6, 7, 8, 9, 10, 11, 13];
    // Measured along x: from the end faces 0 and 5, or between two holes at the same y.
    let along_x = |(to, from): &(Vec<usize>, Vec<usize>)| {
        to.iter().any(|f| on_the_line.contains(f))
            && (from.iter().any(|f| [0, 5].contains(f))
                || (from.iter().all(|f| on_the_line.contains(f))
                    && from.iter().chain(to).all(|f| [6, 7, 8].contains(f))
                    || from.iter().chain(to).all(|f| [10, 11, 13].contains(f))))
    };
    let x: Vec<_> = locations(&saved).into_iter().filter(along_x).collect();
    assert_eq!(
        x,
        [(vec![6, 7, 8, 10, 11, 13], vec![0])],
        "{:?}",
        report.written
    );
    let (after, _) = table(&saved);
    for id in [
        format!("hole.location:{PATTERN}"),
        "hole.location:holes:9".into(),
    ] {
        assert_eq!(row(&after, &id)["state"], "stated", "{}", row(&after, &id));
    }
}

/// A dimension from hole A (the Ø8) to hole B (the Ø4.2) locates B, not A.
#[test]
fn a_dimension_from_one_hole_to_another_locates_the_second() {
    let loaded = located_plate(&ABC, &[(&[12], &[9], 45.)], "± dimensions");
    let (t, _) = table(&loaded);
    let b = row(&t, "hole.location:holes:12");
    assert_eq!(
        (&b["state"], &b["missing"]),
        (&json!("gap"), &json!(["y"])),
        "{b}"
    );
    assert!(
        b["requirements"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("45 "),
        "{b}"
    );
    let a = row(&t, "hole.location:holes:9");
    assert_eq!(a["state"], "gap", "{a}");
    assert!(
        a.get("requirements").is_none() && a.get("missing").is_none(),
        "{a}"
    );
}

/// A hole that only ever appears on a reference side (the Ø8, the 45's "from") is not the
/// origin the part is measured from: it is still asked its location.
#[test]
fn a_hole_only_ever_on_a_reference_side_is_still_asked() {
    let loaded = located_plate(&ABC, &[(&[12], &[9], 45.)], "± dimensions");
    let analysis = api::analyse(&loaded).unwrap();
    let hole = "hole.location:holes:9";
    assert_eq!(row(&analysis["table"], hole)["open"], true);
    let (questions, open) = asked(&analysis);
    assert!(questions.contains(&hole.to_string()), "{questions:?}");
    assert!(open.contains(&hole.to_string()), "{open:?}");
    agree(&analysis);
}

/// Position mode, a hole located in x alone: a gap whose suggestion is its y location only.
/// Taking it writes no position tolerance (a second location in x) and no second x location.
#[test]
fn a_hole_located_in_x_only_is_asked_y_only() {
    let loaded = located_plate(&ABC, &[(&[12], &[0], 95.)], "position tolerances");
    let analysis = api::analyse(&loaded).unwrap();
    let hole = "hole.position:holes:12";
    let r = row(&analysis["table"], hole);
    assert_eq!(r["state"], "gap", "{r}");
    assert_eq!(r["missing"], json!(["y"]), "{r}");
    assert_eq!(r["located"], json!(["x"]), "{r}");
    assert_eq!(r["open"], true, "{r}");
    let (questions, _) = asked(&analysis);
    assert!(questions.contains(&hole.to_string()), "{questions:?}");
    agree(&analysis);
    let answers = map(json!({"part.material": "6082-T6", "part.locating": "position tolerances"}));
    let save = api::apply(&analysis, &answers, true).unwrap();
    let (saved, report) =
        common::whole_intent::write_bytes(loaded.bytes.to_vec(), &[(save, Some(answers))]).unwrap();
    let saved = load_bytes("plate.step", saved).unwrap();
    let on_twelve: Vec<_> = locations(&saved)
        .into_iter()
        .filter(|(to, _)| to.contains(&12))
        .collect();
    // The file's 95 in x, and one new location in y (from datum B or the far side).
    assert_eq!(on_twelve.len(), 2, "{on_twelve:?} {:?}", report.written);
    assert!(on_twelve.contains(&(vec![12], vec![0])), "{on_twelve:?}");
    assert!(
        on_twelve
            .iter()
            .any(|(_, from)| from.iter().all(|f| [1, 3].contains(f))),
        "{on_twelve:?}"
    );
    let positions = specify_pmi::existing::read_existing(&saved)
        .unwrap()
        .into_iter()
        .filter(|e| e.r#type == "Position" && e.faces == [12])
        .count();
    assert_eq!(positions, 0, "{:?}", report.written);
    let (after, _) = table(&saved);
    assert_eq!(
        row(&after, hole)["state"],
        "stated",
        "{}",
        row(&after, hole)
    );
}

/// The datum hole the part is measured from is not asked its location in the directions it
/// is the origin of; in a direction another datum plane measures, it is.
#[test]
fn the_origin_hole_is_not_asked_its_origin_directions() {
    let hole = "hole.location:holes:9";
    let origin = located_plate(
        &[("A", &[2]), ("B", &[9])],
        &[(&[12], &[9], 45.)],
        "± dimensions",
    );
    let analysis = api::analyse(&origin).unwrap();
    let r = row(&analysis["table"], hole);
    assert_eq!(r["state"], "stated", "{r}");
    assert!(r["value"].as_str().unwrap().contains("datum B"), "{r}");
    let (questions, _) = asked(&analysis);
    assert!(!questions.contains(&hole.to_string()), "{questions:?}");
    agree(&analysis);
    // Datum C, the end face 0, measures x: the hole is the origin of y alone.
    let partly = located_plate(
        &[("A", &[2]), ("B", &[9]), ("C", &[0])],
        &[(&[12], &[9], 45.)],
        "± dimensions",
    );
    let (t, _) = table(&partly);
    let r = row(&t, hole);
    assert_eq!(
        (&r["state"], &r["missing"]),
        (&json!("gap"), &json!(["x"])),
        "{r}"
    );
}

/// The open rows a Save with every default takes: what `cli_write` accepts.
fn accepted(analysis: &Value, answers: &Map<String, Value>) -> BTreeSet<String> {
    analysis["table"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| {
            answers.contains_key(r["id"].as_str().unwrap())
                || (r["state"] == "gap"
                    && !r["suggestion"].is_null()
                    && (r["open"] == true
                        || specify_pmi::feature_table::is_none_value(&r["suggestion"])))
        })
        .map(|r| r["id"].as_str().unwrap().to_string())
        .collect()
}

/// Whether the holes a `location:holes:` row locates have a stated position row, which holds
/// the written location (a pattern's counterbore entries, CTC-04's 94.113.136.137).
fn positioned(rows: &[&Value], id: &str) -> bool {
    let Some(sides) = id.strip_prefix("location:holes:") else {
        return false;
    };
    let to: BTreeSet<u64> = sides
        .split('-')
        .nth(1)
        .unwrap()
        .split('.')
        .map(|n| n.parse().unwrap())
        .collect();
    let on = |faces: &Value| {
        to.iter()
            .all(|f| faces.as_array().unwrap().contains(&json!(f)))
    };
    rows.iter().any(|r| {
        r["id"].as_str().unwrap().starts_with("hole.position:")
            && r["state"] == "stated"
            && (on(&r["faces"])
                || r["requirements"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|q| q["type"] == "Location_LinearDistance" && on(&q["faces"])))
    })
}

/// A location from a datum's plane is named by the datum's own face (decision 2) and written
/// from it, so the row keeps its id across Save and its saved answer binds to it on reopen.
#[test]
fn ctc04_a_length_from_datum_e_keeps_its_id_across_save() {
    let part = fixture("nist/nist_ctc_04_asme1_ap242.stp.gz");
    let analysis = api::analyse(&part).unwrap();
    let id = "length:planes:330-395";
    let before = row(&analysis["table"], id);
    assert_eq!(before["open"], true, "{before}");
    let answer = before["suggestion"].clone();
    assert_eq!(answer, "25 ±0.2 from E");
    let scratch = scratch("ctc04-datum-e");
    let output = scratch.join("ctc04.step");
    cli_write(
        &part,
        &analysis,
        &map(json!({"part.material":"6061-T6", id: answer})),
        &output,
        true,
    );
    let reopened = load(&output, None).unwrap();
    let after = api::analyse(&reopened).unwrap();
    let r = row(&after["table"], id);
    assert_eq!(r["state"], "stated", "{r}");
    assert_eq!(r["value"], "25", "{r}");
    let written = |analysis: &Value| {
        analysis["existing"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| {
                item["type"] == "Location_LinearDistance"
                    && common::near_json(&item["value"], 25.0)
                    && item["faces"] == json!([330])
                    && item["faces2"] == json!([395])
            })
            .count()
    };
    assert_eq!(
        written(&after),
        1,
        "the 25 is written from datum E's face 330"
    );
    // The four lengths from E to the step shoulders' stations are their rows too, not file PMI.
    for (id, value) in [
        ("length:planes:330-394.400", "90"),
        ("length:planes:330-394.399", "20"),
        ("length:planes:330-401.407", "170"),
        ("length:planes:330-401.406", "100"),
    ] {
        let r = row(&after["table"], id);
        assert_eq!(
            (&r["state"], &r["value"]),
            (&json!("stated"), &json!(value)),
            "{r}"
        );
    }
    // The same answer, given again by its id to the saved file, binds to the stated row.
    let again = scratch.join("again.step");
    cli_write(&reopened, &after, &map(json!({id: answer})), &again, false);
    let twice = api::analyse(&load(&again, None).unwrap()).unwrap();
    let r = row(&twice["table"], id);
    assert_eq!(r["state"], "stated", "{r}");
    assert_eq!(
        written(&twice),
        1,
        "the answer bound to the stated row, not a second 25"
    );
    std::fs::remove_dir_all(scratch).unwrap();
}

/// Every row a Save accepts has the same id when the saved file is read again (the ids
/// contract: a saved answer is keyed by it), unless the row's requirement is now stated by
/// another row of the table.
#[test]
fn accepted_rows_keep_their_ids_across_save() {
    let mut lost = Vec::new();
    for name in [
        "parts/plate.step",
        "parts/GRM-02_shaft.step",
        "nist/nist_ctc_04_asme1_ap242.stp.gz",
        // Its datums A and C are set up by targets on faces 411 and 18 (#317).
        "nist/nist_ctc_02_asme1_ap242.stp.gz",
        "nist/nist_ctc_01_asme1_ap242.stp.gz",
        "nist/nist_ctc_03_asme1_ap242.stp.gz",
        "nist/nist_ctc_05_asme1_ap242.stp.gz",
        "parts/general_locations_plate.step",
    ] {
        let part = fixture(name);
        let analysis = api::analyse(&part).unwrap();
        let answers = map(json!({"part.material":"6061-T6"}));
        let mut ids = accepted(&analysis, &answers);
        // An uncited shoulder's empty B is a suggestion, not a decision: accepting it stores
        // nothing, so B stays free to return (GRM-02).
        let uncited_b = specify_pmi::rules::questions(&analysis, &answers)
            .unwrap()
            .iter()
            .any(|q| {
                q.id == "datum.B"
                    && q.basis
                        .starts_with("No tolerance refers to a shoulder datum")
            });
        if uncited_b {
            ids.remove("datum.B");
        }
        let scratch = scratch(&format!("ids-{}", name.replace('/', "-")));
        let output = scratch.join("saved.step");
        cli_write(&part, &analysis, &answers, &output, true);
        let after = api::analyse(&load(&output, None).unwrap()).unwrap();
        let rows: Vec<_> = after["table"]["rows"].as_array().unwrap().iter().collect();
        for id in &ids {
            match rows.iter().find(|r| r["id"] == id.as_str()) {
                Some(r) if r["state"] != "gap" => {}
                Some(r) => lost.push(format!("{name}: {id} is still a gap: {r}")),
                // A shared location of unpositioned holes is the holes' position row once the
                // Save has positioned them.
                None if positioned(&rows, id) => {}
                None => lost.push(format!("{name}: {id} has no row after Save")),
            }
        }
        if uncited_b {
            let b = rows.iter().find(|r| r["id"] == "datum.B").unwrap();
            assert_eq!(b["state"], "gap", "{name}: {b}");
        }
        std::fs::remove_dir_all(scratch).unwrap();
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

/// A change to a stated length the plan no longer plans (the spindle's 3 from 10 to 8: since
/// decision 3 the plan locates 8 from 2.6) applies to the file's own dimension, as any change
/// to a stated row does: never "unchanged" while it does nothing. An id the file states no
/// length for is refused with a reason.
#[test]
fn a_change_to_a_stated_length_the_plan_no_longer_plans_rewrites_the_files_dimension() {
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/test/fixtures/spindle_pmi_after.step.gz"),
    )
    .unwrap();
    let mut step = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&bytes[..]), &mut step).unwrap();
    let loaded = load_bytes("spindle.step", step).unwrap();
    let (before, _) = table(&loaded);
    let stated = row(&before, "length:planes:8-10");
    assert_eq!(stated["state"], "stated");
    assert_eq!(stated["value"], "3");
    let number = stated["requirements"][0]["number"].clone();
    let list = json!({"change": {"length:planes:8-10": {"to": "±0.05", "expect": "3"}}});
    let applied = specify_pmi::writer::apply::apply(
        &loaded,
        &specify_pmi::edits::read(&list.to_string()).unwrap(),
    )
    .unwrap();
    assert!(!applied.unchanged, "the change does something");
    let reopened = load_bytes("spindle.step", applied.bytes).unwrap();
    let analysis = api::analyse(&reopened).unwrap();
    let n = number
        .as_str()
        .unwrap()
        .trim_start_matches('#')
        .parse::<u64>()
        .unwrap();
    let item = analysis["existing"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["number"] == n)
        .unwrap();
    common::assert_near_msg(
        [&item["value"], &item["upper"], &item["lower"]],
        [3.0, 0.05, -0.05],
        item,
    );
    let (after, _) = table(&reopened);
    assert_eq!(row(&after, "length:planes:8-10")["value"], "3 ±0.05");
    // No stated length for the id: refused, with why.
    let list = json!({"change": {"length:planes:8-12": {"to": "±0.05", "expect": "3"}}});
    let refused = specify_pmi::writer::apply::apply(
        &loaded,
        &specify_pmi::edits::read(&list.to_string()).unwrap(),
    );
    assert!(refused.is_err(), "an id with no stated length is refused");
}

/// A change to a stated length reads its tolerance as Call Out does (#319): "±0.05 mm", with its
/// unit, writes the same ±0.05 as "±0.05"; a tolerance Call Out refuses is refused here too,
/// with the reason.
#[test]
fn a_change_to_a_stated_length_reads_the_tolerance_as_call_out_does() {
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/test/fixtures/spindle_pmi_after.step.gz"),
    )
    .unwrap();
    let mut step = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&bytes[..]), &mut step).unwrap();
    let loaded = load_bytes("spindle.step", step).unwrap();
    let change = |to: &str| {
        let list = json!({"change": {"length:planes:8-10": {"to": to, "expect": "3"}}});
        specify_pmi::writer::apply::apply(
            &loaded,
            &specify_pmi::edits::read(&list.to_string()).unwrap(),
        )
    };
    for to in ["±0.05 mm", "± 0.05mm", "±0.05"] {
        let applied = change(to).unwrap_or_else(|f| panic!("{to}: refused {f:?}"));
        assert!(!applied.unchanged, "{to}: the change does something");
        let (after, _) = table(&load_bytes("spindle.step", applied.bytes).unwrap());
        assert_eq!(
            row(&after, "length:planes:8-10")["value"],
            "3 ±0.05",
            "{to}"
        );
    }
    for to in ["±0 mm", "±-0.05", "± mm", "±abc"] {
        let failures = match change(to) {
            Ok(a) => panic!("{to}: applied {} {:?}", a.unchanged, a.report),
            Err(f) => f,
        };
        assert!(
            failures.iter().any(|f| f
                .reason
                .contains("give a positive ± tolerance in millimetres")),
            "{to}: {failures:?}"
        );
    }
}

/// Call Out of a planned length tolerances that dimension in place: the planned row is written
/// with its own supports (the curved end's tangent point and face, #314) and planned nominal,
/// under the tolerance called out, never measured again between flat faces. The gramil shaft's
/// 7.4 to its curved end is written and read back as 7.4, and the 6.375 from the curved end
/// (face 0) saves. A user-picked distance from the curved face still refuses, with its reason.
#[test]
fn a_called_out_planned_length_is_written_as_planned_even_to_a_curved_end() {
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/test/fixtures/gramil_shaft_before.step.gz"),
    )
    .unwrap();
    let mut step = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&bytes[..]), &mut step).unwrap();
    let loaded = load_bytes("shaft.step", step).unwrap();
    let (before, _) = table(&loaded);
    assert_eq!(
        row(&before, "length:planes:0-2.6")["suggestion"],
        "7.4 ±0.2 from faces 2, 6"
    );
    assert_eq!(
        row(&before, "length:planes:0-12")["suggestion"],
        "6.375 ±0.2 from A"
    );
    let apply = |list: Value| {
        specify_pmi::writer::apply::apply(
            &loaded,
            &specify_pmi::edits::read(&list.to_string()).unwrap(),
        )
    };
    let applied = apply(json!({"fill": {
        "part.material": "Steel", "part.general_tolerance": "ISO 2768-m",
        "length:planes:0-2.6": "±0.05", "length:planes:0-12": "±0.05",
    }}))
    .unwrap();
    let reopened = load_bytes("shaft.step", applied.bytes).unwrap();
    let (after, _) = table(&reopened);
    assert_eq!(row(&after, "length:planes:0-2.6")["value"], "7.4 ±0.05");
    assert_eq!(row(&after, "length:planes:0-12")["value"], "6.375 ±0.05");
    let analysis = api::analyse(&reopened).unwrap();
    let to_end = analysis["existing"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "Location_LinearDistance" && e["faces2"] == json!([0]))
        .unwrap();
    common::assert_near_msg([&to_end["value"], &to_end["upper"]], [7.4, 0.05], to_end);
    // A distance the person picks from the curved end is not measurable from it: refused, never
    // written with another value.
    let picked = apply(json!({"fill": {"part.material": "Steel", "extra.1":
        {"faces": [12], "kind": "distance", "reference": [0], "value": "±0.2"}}}));
    let Err(refused) = picked else {
        panic!("a picked distance from the curved face is refused")
    };
    let refused = format!("{refused:?}");
    assert!(
        refused.contains("measure a distance from flat faces"),
        "{refused}"
    );
}

/// NIST CTC-02 sets up datums A, B, C and K by datum targets (#317). As haecceity reports them,
/// A's three point targets lie on face 411, C's on 18 and K's circle on 635, so those are the
/// file's datums on those faces; B's four targets lie on the drafted faces 4, 6, 13 and 19, and
/// B is their centre plane x = 0 (haecceity's simulated datum, its faces inclined 2° to it). No
/// default places them, holes are located from A and B (written from the file's datum B
/// itself, not from its faces), new positions cite A|B|C, and Save keeps the file's datums and
/// targets. Accepted "none"s for A's flatness and B's control
/// survive reopening (#307).
#[test]
fn ctc02_datums_set_up_by_targets_are_the_files_on_their_faces_across_save() {
    let name = "nist/nist_ctc_02_asme1_ap242.stp.gz";
    let part = fixture(name);
    let analysis = api::analyse(&part).unwrap();
    let datums = |analysis: &Value| -> Vec<(String, Value)> {
        analysis["existing"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| {
                e["kind"] == "datum" && ["A", "B", "C", "K"].contains(&e["type"].as_str().unwrap())
            })
            .map(|e| (e["type"].as_str().unwrap().to_string(), e["faces"].clone()))
            .collect()
    };
    let stated = vec![
        ("A".to_string(), json!([411])),
        ("B".to_string(), json!([4, 6, 13, 19])),
        ("C".to_string(), json!([18])),
        ("K".to_string(), json!([635])),
    ];
    assert_eq!(datums(&analysis), stated);
    let b = analysis["existing"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "datum" && e["type"] == "B")
        .unwrap();
    let plane = &b["plane"];
    // x = 0 to the precision of the file's targets, which CTC-02 writes as single-precision
    // floats (about 6e-5 mm at 700 mm, as haecceity's FRAME_LINEAR_TOLERANCE notes).
    let x = plane["point"][0].as_f64().unwrap();
    assert!(x.abs() < 1e-3, "{plane}");
    common::assert_near_msg(
        [
            &plane["normal"][0],
            &plane["normal"][1],
            &plane["normal"][2],
        ],
        [1.0, 0.0, 0.0],
        plane,
    );
    assert_eq!(
        plane["basis"],
        "centre plane from opposed targets (equalizing)"
    );
    assert_eq!(plane["grade"], "quoted_unverified");
    assert_eq!(
        plane["inclined"],
        json!([
            "face 4 inclined 2° to datum B",
            "face 19 inclined 2° to datum B",
            "face 6 inclined 2° to datum B",
            "face 13 inclined 2° to datum B"
        ])
    );
    for e in analysis["existing"].as_array().unwrap() {
        if e["kind"] == "datum" && e["type"] != "B" {
            assert!(e["plane"].is_null(), "{e}");
        }
    }
    let rows = analysis["table"]["rows"].as_array().unwrap();
    // No default places A, B or C: before #317 the bare plan guessed A on 74 and B on 362
    // (and C on 363, a face the plan may still measure from as a face, not as datum C). Now
    // the plan locates from the file's A and B.
    let (mut from_a, mut from_b) = (0, 0);
    for r in rows {
        let id = r["id"].as_str().unwrap();
        if r["state"] != "gap" {
            continue;
        }
        if let Some(from) = id.strip_prefix("location:holes:") {
            let from = from.split('-').next().unwrap();
            assert!(
                !["74", "362"].contains(&from),
                "{id} is located from a guess"
            );
            let suggestion = r["suggestion"].as_str().unwrap_or("");
            assert!(!suggestion.ends_with("from C"), "{r}");
            from_a += usize::from(from == "411" && suggestion.ends_with("from A"));
            from_b += usize::from(from == "4.6.13.19" && suggestion.ends_with("from B"));
        }
        if id.starts_with("hole.frame:") {
            assert_eq!(r["suggestion"], "A|B|C", "{r}");
        }
    }
    assert!(from_a > 0, "a hole is located from the file's datum A");
    assert!(from_b > 0, "a hole is located from the file's datum B");
    for letter in ["A", "B", "C"] {
        assert_eq!(
            row(&analysis["table"], &format!("datum.{letter}"))["state"],
            "stated"
        );
    }
    let answers = map(json!({"part.material":"6061-T6"}));
    let accepted_here = accepted(&analysis, &answers);

    let scratch = scratch("ctc02-targets");
    let output = scratch.join("saved.step");
    let report = cli_write(&part, &analysis, &answers, &output, true);
    assert_eq!(report["not_written"], json!([]), "{report}");
    assert_eq!(report["warnings"], json!([]), "{report}");
    let entities = |bytes: &str| -> Vec<usize> {
        [
            "=DATUM(",
            "=DATUM_FEATURE(",
            "=PLACED_DATUM_TARGET_FEATURE(",
            "=FEATURE_FOR_DATUM_TARGET_RELATIONSHIP(",
            "=DATUM_SYSTEM(",
        ]
        .iter()
        .map(|e| bytes.matches(e).count())
        .collect()
    };
    let mut input = String::new();
    std::io::Read::read_to_string(
        &mut flate2::read::GzDecoder::new(
            &std::fs::read(common::fixtures().join(name)).unwrap()[..],
        ),
        &mut input,
    )
    .unwrap();
    let saved = std::fs::read_to_string(&output).unwrap();
    assert_eq!(entities(&input), [10, 6, 9, 9, 14]);
    // The file's datums, datum features, targets and datum systems are kept, with no datum
    // feature made on 411, 18 or B's faces; the new positions cite the file's own A|B|C system.
    assert_eq!(entities(&saved), [10, 6, 9, 9, 14]);
    // The locations from B are measured from the file's datum B itself: the
    // dimensional_location's relating shape aspect is its DATUM entity, not a feature of the
    // faces [4, 6, 13, 19] its targets lie on.
    let b = input
        .lines()
        .find(|l| l.contains("=DATUM(") && l.ends_with(",'B');"))
        .and_then(|l| l.split('=').next())
        .unwrap()
        .to_string();
    let from_b = saved
        .lines()
        .filter(|l| l.contains("=DIMENSIONAL_LOCATION(") && l.contains(&format!(",{b},")))
        .count();
    assert!(from_b > 20, "{from_b} locations from {b}");
    let model = specify_pmi::existing::read(&load(&output, None).unwrap())
        .unwrap()
        .model()
        .clone();
    let on_b_faces = model
        .dimensions
        .iter()
        .filter(|d| {
            matches!(&d.kind, haecceity::pmi::DimensionKind::Location { from, to, .. }
                if [from, to].iter().any(|f| specify_pmi::existing::faces_of(&model, &[**f])
                    == vec![4, 6, 13, 19]))
        })
        .count();
    let from_datum = model
        .dimensions
        .iter()
        .filter(|d| {
            matches!(&d.kind, haecceity::pmi::DimensionKind::Location { from, to, .. }
                if [from, to].iter().any(|f| matches!(model.features.get(f.0),
                    Some(haecceity::pmi::Feature::Datum(_)))))
        })
        .count();
    assert_eq!((on_b_faces, from_datum), (0, from_b));

    let reopened = load(&output, None).unwrap();
    let after = api::analyse(&reopened).unwrap();
    assert_eq!(datums(&after), stated);
    assert_eq!(
        row(&after["table"], "datum.B")["value"],
        "datum B: centre plane from opposed targets (equalizing); source as quoted, unverified"
    );
    for id in ["datum.A.flatness", "datum.B.control"] {
        assert_eq!(row(&after["table"], id)["state"], "decided_none", "{id}");
    }
    let rows: Vec<&Value> = after["table"]["rows"].as_array().unwrap().iter().collect();
    for id in &accepted_here {
        let r = rows.iter().find(|r| r["id"] == id.as_str());
        assert!(
            r.is_some_and(|r| r["state"] != "gap") || positioned(&rows, id),
            "{id} changed across Save"
        );
    }
    let cited = after["existing"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "Position" && e["datums"] == json!(["A", "B", "C"]))
        .count();
    assert!(cited > 0, "the new positions cite the file's A, B and C");
    std::fs::remove_dir_all(scratch).unwrap();
}

#[test]
fn a_fitted_holes_position_has_its_stated_row_when_its_answers_are_not_stored() {
    // ⌀8 fits no clearance or tap size, so the plan takes hole 9 for a general-purpose hole,
    // which is asked no position. The file's ⌀8 H7 says it is fitted: its ⌖ ⌀0.05 states the
    // position row rather than landing in the file's other PMI (the draftwright editor's
    // legacy fixture, the same plate written by an older Specify with no answers stored).
    let answers = map(json!({
        "part.material": "6082-T6",
        "hole.function:holes:9": "fit:H7",
        "hole.position:holes:9": "0.05",
    }));
    let specify = write(&plate(), &answers, false);
    for (who, bytes) in [
        ("specify", specify.clone()),
        ("another tool", as_another_tool(&specify)),
    ] {
        let (t, _) = table(&load_bytes("plate.step", bytes).unwrap());
        let position = row(&t, "hole.position:holes:9");
        assert_eq!(position["state"], "stated", "{who}: {t}");
        assert!(
            position["value"]
                .as_str()
                .unwrap()
                .contains("⌖ ⌀0.05 A B C"),
            "{who}: {t}"
        );
        assert_eq!(row(&t, "hole.function:holes:9")["state"], "stated", "{who}");
        for id in [
            "hole.position:holes:12",
            "hole.position:hole_patterns.grid:6.7.8.10.11.13",
        ] {
            assert_eq!(row(&t, id)["state"], "stated", "{who}: {id}: {t}");
        }
        assert!(t["file_pmi"].as_array().unwrap().is_empty(), "{who}: {t}");
    }
}

/// Lengths as (decimal text, unit name).
type Lengths = Vec<(String, String)>;

/// The lengths a part's semantic PMI states, as (decimal text, unit): every `{value, unit}` of
/// a length unit in its dimensions, tolerances, threads, knurls and attributes. Derived and
/// supplemental geometry (the reader's millimetres) and surface textures (µm) are not PMI
/// lengths the writer chooses a unit for.
fn pmi_lengths(bytes: &[u8]) -> Lengths {
    fn walk(v: &Value, out: &mut Vec<(String, String)>) {
        match v {
            Value::Object(o) => {
                if let (Some(Value::String(value)), Some(Value::String(unit))) =
                    (o.get("value"), o.get("unit"))
                    && [
                        "millimetre",
                        "micrometre",
                        "centimetre",
                        "metre",
                        "inch",
                        "foot",
                    ]
                    .contains(&unit.as_str())
                {
                    out.push((value.clone(), unit.clone()));
                }
                o.values().for_each(|v| walk(v, out));
            }
            Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let defs = haecceity::step::read_part_definitions(bytes).unwrap();
    let doc = haecceity::p21::Document::parse(bytes.to_vec()).unwrap();
    let parts = haecceity::pmi::read(&doc, &defs).unwrap().parts;
    let mut out = Vec::new();
    for part in parts {
        let mut json = serde_json::to_value(&part).unwrap();
        let o = json.as_object_mut().unwrap();
        for key in ["derived_geometry", "geometry", "surface_textures"] {
            o.remove(key);
        }
        walk(&json, &mut out);
    }
    out.sort();
    out
}

/// `all` without one of each of `some` (a multiset difference), and what of `some` was not in it.
fn without(all: &[(String, String)], some: &[(String, String)]) -> (Lengths, Lengths) {
    let mut rest = all.to_vec();
    let mut missing = Vec::new();
    for x in some {
        match rest.iter().position(|y| y == x) {
            Some(i) => {
                rest.remove(i);
            }
            None => missing.push(x.clone()),
        }
    }
    (rest, missing)
}

/// An inch part's new PMI is stated in inches, as its own PMI is (NIST STEP File Analyzer on
/// CTC-05: "Dimensions use both MM and INCH units" when Specify wrote millimetres).
#[test]
fn ctc05_new_lengths_are_written_in_the_files_inches() {
    let part = fixture("nist/nist_ctc_05_asme1_ap242.stp.gz");
    let answers = map(json!({"part.material":"6061-T6"}));
    let analysis = api::analyse(&part).unwrap();
    let intent = api::apply(&analysis, &answers, true).unwrap();
    let (bytes, _) =
        common::whole_intent::write_bytes(part.bytes.to_vec(), &[(intent.clone(), None)]).unwrap();
    let before = pmi_lengths(&part.bytes);
    let after = pmi_lengths(&bytes);
    assert!(before.iter().all(|(_, unit)| unit == "inch"), "{before:?}");
    // The file's own PMI is all still there, as stated.
    let (new, missing) = without(&after, &before);
    assert!(missing.is_empty(), "the file's PMI lost {missing:?}");
    assert!(new.len() > 20, "too few new lengths: {new:?}");
    let not_inch: Vec<_> = new.iter().filter(|(_, unit)| unit != "inch").collect();
    assert!(
        not_inch.is_empty(),
        "new lengths not in inches: {not_inch:?}"
    );
    // Each new length is a millimetre value of the intent divided by 25.4: within the
    // written precision (1e-9 in) plus the six places measured values are kept to in mm.
    let mut numbers = Vec::new();
    fn numbers_of(v: &Value, out: &mut Vec<f64>) {
        match v {
            Value::Number(n) => out.extend(n.as_f64()),
            Value::Array(a) => a.iter().for_each(|v| numbers_of(v, out)),
            Value::Object(o) => o.values().for_each(|v| numbers_of(v, out)),
            _ => {}
        }
    }
    for row in intent
        .requirements
        .iter()
        .chain(&intent.general)
        .chain(&intent.datums)
    {
        numbers_of(&Value::Object(row.clone()), &mut numbers);
    }
    // Half of 1e-9 in from the written precision, half of 1e-6 mm from measured values kept
    // to six places in mm, and the suite's `NEAR` for the float arithmetic.
    let tolerance = 0.5e-9 + 0.5e-6 / 25.4 + common::NEAR;
    for (value, _) in &new {
        let inches: f64 = value.parse().unwrap();
        assert!(
            numbers
                .iter()
                .any(|mm| (inches - mm / 25.4).abs() <= tolerance),
            "{value} in is no millimetre value of the intent"
        );
        assert!(
            value.ends_with('.') || value.split('.').nth(1).unwrap().len() <= 9,
            "{value} has more than nine places"
        );
    }
    // No new millimetre unit, and nothing new refers to the file's: the only millimetre
    // reference is the inch's own definition (25.4 mm).
    let text = |b: &[u8]| {
        regex::Regex::new(r"\s+")
            .unwrap()
            .replace_all(&String::from_utf8_lossy(b), "")
            .into_owned()
    };
    let (was, now) = (text(&part.bytes), text(&bytes));
    let mm_unit = regex::Regex::new(
        r"#(\d+)=\(LENGTH_UNIT\(\)NAMED_UNIT\(\*\)SI_UNIT\(\.MILLI\.,\.METRE\.\)\);",
    )
    .unwrap();
    let ids =
        |t: &str| -> Vec<String> { mm_unit.captures_iter(t).map(|c| c[1].to_string()).collect() };
    assert_eq!(ids(&was), ids(&now));
    for id in ids(&was) {
        let refs = |t: &str| {
            regex::Regex::new(&format!(r"#{id}[,)]"))
                .unwrap()
                .find_iter(t)
                .count()
        };
        assert_eq!(
            refs(&was),
            refs(&now),
            "new references to the millimetre unit #{id}"
        );
    }
}

/// A millimetre part's new lengths stay millimetres, each the shortest text of the intent's
/// number, as before lengths followed the file's unit (its bytes were checked identical to
/// main's when that change was made).
#[test]
fn plate_new_lengths_stay_in_millimetres() {
    let part = plate();
    let answers = map(json!({"part.material":"6061-T6"}));
    let analysis = api::analyse(&part).unwrap();
    let intent = api::apply(&analysis, &answers, true).unwrap();
    let (bytes, _) =
        common::whole_intent::write_bytes(part.bytes.to_vec(), &[(intent, None)]).unwrap();
    let (new, _) = without(&pmi_lengths(&bytes), &pmi_lengths(&part.bytes));
    assert!(!new.is_empty());
    for (value, unit) in &new {
        assert_eq!(unit, "millimetre", "{value}");
        let x: f64 = value.parse().unwrap();
        assert_eq!(
            haecceity::p21::encode_real(x).unwrap(),
            *value,
            "not the shortest text of its number"
        );
    }
}

/// A host re-sending its stored answers to an inch file Specify saved writes nothing: the
/// file states its general dimensions in inches (`11` for 279.4 mm), and approving the same
/// default is no change (before, every such row was refused: "the file already states 11").
#[test]
fn reapplying_the_same_answers_to_a_saved_inch_file_changes_nothing() {
    let part = fixture("nist/nist_ctc_05_asme1_ap242.stp.gz");
    let analysis = api::analyse(&part).unwrap();
    let mut answers = map(json!({"part.material": "6061-T6"}));
    for r in analysis["table"]["rows"].as_array().unwrap() {
        if r["state"] == "gap"
            && !r["suggestion"].is_null()
            && (r["open"] == true || specify_pmi::feature_table::is_none_value(&r["suggestion"]))
        {
            answers.insert(r["id"].as_str().unwrap().into(), r["suggestion"].clone());
        }
    }
    let scratch = scratch("ctc05-reapply");
    let first = scratch.join("ctc05.step");
    cli_write(&part, &analysis, &answers, &first, false);
    let saved = load(&first, None).unwrap();
    let reopened = api::analyse(&saved).unwrap();
    let again = scratch.join("ctc05.again.step");
    let report = cli_write(&saved, &reopened, &answers, &again, false);
    assert_eq!(report["unchanged"], true, "{report}");
}

/// Datum A given on a face other than its default: the defaults for B and C are taken square to
/// that A (B square to A, C square to A and B), never on A's own face, so Accept all saves
/// (before, C kept its default face 0 when A was given face 0, and Save was refused:
/// "datum_feature.WR1: 2 relationships to a datum").
#[test]
fn defaults_for_b_and_c_follow_a_datum_the_person_gave() {
    let part = plate();
    let analysis = api::analyse(&part).unwrap();
    let defaults = specify_pmi::rules::with_all_defaults(&analysis, &Map::new()).unwrap();
    assert_eq!(defaults["datum.C"], json!([0]), "the plate's default C");
    let given = map(json!({"part.material": "6061-T6", "datum.A": [0]}));
    let all = specify_pmi::rules::with_all_defaults(&analysis, &given).unwrap();
    let faces = |x: &str| -> Vec<i64> {
        all[&format!("datum.{x}")]
            .as_array()
            .unwrap_or_else(|| panic!("datum.{x}: {all:?}"))
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect()
    };
    let (a, b, c) = (faces("A"), faces("B"), faces("C"));
    assert_eq!(a, [0]);
    assert!(
        !b.is_empty() && !c.is_empty(),
        "B and C still defaulted: {all:?}"
    );
    for (x, y) in [(&a, &b), (&a, &c), (&b, &c)] {
        assert!(
            x.iter().all(|f| !y.contains(f)),
            "one datum per face: {all:?}"
        );
    }
    // Written and read back: three datums on three faces.
    let bytes = write(&part, &all, true);
    let (t, _) = table(&load_bytes("plate.step", bytes).unwrap());
    for (x, f) in [("A", &a), ("B", &b), ("C", &c)] {
        let r = row(&t, &format!("datum.{x}"));
        assert_eq!(r["state"], "stated", "datum.{x}: {r}");
        assert_eq!(r["faces"], json!(f), "datum.{x}: {r}");
    }
}

/// A datum given on another datum's default face displaces it: the displaced letter is chosen
/// again by the same rule (never left empty, which dropped datum A and every hole position),
/// and C given alone still has B defaulted.
#[test]
fn a_datum_given_on_another_datums_default_face_reselects_it() {
    let part = plate();
    let analysis = api::analyse(&part).unwrap();
    let positions = |answers: &Map<String, Value>| {
        api::apply(&analysis, answers, true)
            .unwrap()
            .requirements
            .iter()
            .filter(|r| r.get("kind") == Some(&json!("position")))
            .count()
    };
    let base =
        specify_pmi::rules::with_all_defaults(&analysis, &map(json!({"part.material": "6061-T6"})))
            .unwrap();
    let expected = positions(&base);
    assert!(expected > 0, "the plate's holes are positioned: {base:?}");
    for given in [
        json!({"datum.B": [2]}),
        json!({"datum.C": [2]}),
        json!({"datum.C": [1]}),
    ] {
        let mut answers = map(given.clone());
        answers.insert("part.material".into(), json!("6061-T6"));
        let all = specify_pmi::rules::with_all_defaults(&analysis, &answers).unwrap();
        let faces: Vec<Vec<i64>> = ["A", "B", "C"]
            .iter()
            .map(|x| {
                all[&format!("datum.{x}")]
                    .as_array()
                    .unwrap_or_else(|| panic!("{given}: datum.{x}: {all:?}"))
                    .iter()
                    .map(|v| v.as_i64().unwrap())
                    .collect()
            })
            .collect();
        for (x, f) in ["A", "B", "C"].iter().zip(&faces) {
            assert!(!f.is_empty(), "{given}: datum.{x} defaulted: {all:?}");
        }
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            assert!(
                faces[i].iter().all(|f| !faces[j].contains(f)),
                "{given}: one datum per face: {all:?}"
            );
        }
        assert_eq!(
            positions(&all),
            expected,
            "{given}: hole positions kept: {all:?}"
        );
        let bytes = write(&part, &all, true);
        let (t, _) = table(&load_bytes("plate.step", bytes).unwrap());
        for x in ["A", "B", "C"] {
            assert_eq!(
                row(&t, &format!("datum.{x}"))["state"],
                "stated",
                "{given}: {x}"
            );
        }
    }
}

/// On a turned part the defaults are the seat axis (A) and a shoulder (B): the seat given to B
/// makes the shoulder A, and the shoulder given to A makes the seat B, rather than leaving a
/// letter empty (which dropped datum A and the positions located from it).
#[test]
fn a_turned_parts_seat_and_shoulder_swap_when_given_to_the_other_letter() {
    let part = fixture("parts/GRM-02_shaft.step");
    let analysis = api::analyse(&part).unwrap();
    let material = map(json!({"part.material": "416 stainless"}));
    let base = specify_pmi::rules::with_all_defaults(&analysis, &material).unwrap();
    let count = |answers: &Map<String, Value>| {
        api::apply(&analysis, answers, true)
            .unwrap()
            .requirements
            .len()
    };
    // Nothing on GRM-02 cites its shoulder, so B is not proposed (the norm); the shoulder is
    // still the candidate B, and the swap is of the seat and that candidate.
    let ctx = specify_pmi::rules::records::Ctx::new(&analysis).unwrap();
    let (_, candidate, _) = ctx.default_datums_with(&material).unwrap();
    let (seat, shoulder) = (base["datum.A"].clone(), json!(candidate));
    // Its empty suggestion is not stored: B comes back once something cites the shoulder.
    assert!(!base.contains_key("datum.B"), "{base:?}");
    assert!(
        seat.as_array().is_some_and(|f| !f.is_empty())
            && shoulder.as_array().is_some_and(|f| !f.is_empty()),
        "GRM-02 has a seat and a candidate shoulder: {base:?}"
    );
    for (given, a, b) in [
        ("datum.B", shoulder.clone(), seat.clone()),
        ("datum.A", shoulder.clone(), seat.clone()),
    ] {
        let mut answers = material.clone();
        answers.insert(
            given.into(),
            if given == "datum.B" {
                seat.clone()
            } else {
                shoulder.clone()
            },
        );
        let all = specify_pmi::rules::with_all_defaults(&analysis, &answers).unwrap();
        assert_eq!(
            (&all["datum.A"], &all["datum.B"]),
            (&a, &b),
            "{given}: {all:?}"
        );
        assert_eq!(
            count(&all),
            count(&base),
            "{given}: requirements kept: {all:?}"
        );
        write(&part, &all, true);
    }
}

/// NIST CTC-02 with datum C's only target, C1, moved off any one face (#317 review): onto a
/// vertex of the part, or off the part. haecceity finds no face for it, so C is the file's
/// datum on no faces, its row says why, no default places C and no frame cites it, and Save
/// with every suggestion accepted succeeds. Nothing is guessed.
#[test]
fn ctc02_a_datum_whose_targets_lie_on_no_face_is_said_never_guessed() {
    let mut text = String::new();
    std::io::Read::read_to_string(
        &mut flate2::read::GzDecoder::new(
            &std::fs::read(common::fixtures().join("nist/nist_ctc_02_asme1_ap242.stp.gz")).unwrap()
                [..],
        ),
        &mut text,
    )
    .unwrap();
    let c1 = "#20111=CARTESIAN_POINT('',(0.,9.777815458,-280.));";
    assert!(text.contains(c1));
    for (case, moved, why) in [
        (
            "vertex",
            "#20111=CARTESIAN_POINT('',(-150.,755.,-28.6051637141653));",
            "target C1 lies on an edge or vertex (faces ",
        ),
        (
            "off the part",
            "#20111=CARTESIAN_POINT('',(0.,9.777815458,-2800.));",
            "target C1 lies on no face of the part",
        ),
    ] {
        let part = load_bytes("ctc02.stp", text.replace(c1, moved).into_bytes()).unwrap();
        let analysis = api::analyse(&part).unwrap();
        let c = analysis["existing"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["kind"] == "datum" && e["type"] == "C")
            .unwrap();
        assert_eq!(c["faces"], json!([]), "{case}");
        let shown = c["text"].as_str().unwrap();
        assert!(
            shown.starts_with("datum C: on no faces found (") && shown.contains(why),
            "{case}: {shown}"
        );
        for r in analysis["table"]["rows"].as_array().unwrap() {
            let id = r["id"].as_str().unwrap();
            if id.starts_with("hole.frame:") && r["state"] == "gap" {
                let suggestion = r["suggestion"].as_str().unwrap();
                assert!(!suggestion.contains('C'), "{case}: {r}");
            }
        }
        let scratch = scratch(&format!("ctc02-c-{}", case.replace(' ', "-")));
        let output = scratch.join("saved.step");
        let answers = map(json!({"part.material":"6061-T6"}));
        let result = cli_write_result(
            &part_at(&part, &scratch),
            &analysis,
            &answers,
            &output,
            true,
        );
        assert!(
            result.status.success(),
            "{case}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let after = api::analyse(&load(&output, None).unwrap()).unwrap();
        assert!(
            !after["existing"].as_array().unwrap().iter().any(|e| {
                e["type"] == "Position"
                    && e["datums"]
                        .as_array()
                        .is_some_and(|d| d.contains(&json!("C")))
                    && e["provenance"] == "specify-core:written:v1"
            }),
            "{case}: a written position cites C"
        );
        std::fs::remove_dir_all(scratch).unwrap();
    }
}

/// `part`, written to a file in `dir` so the command line can read it.
fn part_at(part: &LoadedPart, dir: &Path) -> LoadedPart {
    let path = dir.join("input.stp");
    std::fs::write(&path, part.bytes.as_slice()).unwrap();
    load(&path, None).unwrap()
}
