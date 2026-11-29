//! Existing PMI and part settings (`src/existing.rs`): what a file states is read (datums on a
//! set of faces, NIST CTC-01, the 0.2.x files of the synthetic parts).

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use common::case;
use serde_json::{Map, Value, json};
use specify_pmi::existing::{self, ExistingPmi};
use specify_pmi::part;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/parts")
        .join(name)
}

fn read(path: &Path, part: Option<usize>) -> (Vec<ExistingPmi>, Map<String, Value>) {
    let loaded = part::load(path, part).unwrap();
    (
        existing::read_existing(&loaded).unwrap(),
        existing::part_settings(&loaded).unwrap(),
    )
}

// --- test_merge.py (reading) -----------------------------------------------------------------

/// test_datums_on_a_set_of_faces_are_read_from_the_text: CTC-01's datums B and C are each a
/// hole's two half-cylinders (OpenCascade's reader gives them no faces; haecceity reads them).
#[test]
fn datums_on_a_set_of_faces_are_read() {
    let input = case("nist/nist_ctc_01_asme1_ap242").input().unwrap();
    let (found, _) = read(&input, None);
    let datums: BTreeMap<&str, &[usize]> = found
        .iter()
        .filter(|e| e.kind == "datum")
        .map(|e| (e.r#type.as_str(), e.faces.as_slice()))
        .collect();
    let want: BTreeMap<&str, &[usize]> =
        BTreeMap::from([("A", &[97][..]), ("B", &[89, 90][..]), ("C", &[75, 76][..])]);
    assert_eq!(datums, want);
}

/// test_only_a_part_with_pmi_is_merged / test_what_the_file_states_is_not_asked_again: a bare
/// part states nothing; the plate as specify-pmi wrote it states its datums, material,
/// general tolerance and part notes.
#[test]
fn what_a_written_file_states_is_read() {
    let (bare, settings) = read(&fixture("plate.step"), None);
    assert!(bare.is_empty() && settings.is_empty());
    let written = case("parts/plate").written_step().unwrap();
    let (found, settings) = read(&written, None);
    let letters: BTreeSet<&str> = found
        .iter()
        .filter(|e| e.kind == "datum")
        .map(|e| e.r#type.as_str())
        .collect();
    assert_eq!(letters, BTreeSet::from(["A", "B", "C"]));
    for key in ["material", "general_tolerance", "surface_finish", "edges"] {
        assert!(settings.contains_key(key), "{key}: {settings:?}");
    }
    assert_eq!(settings["material"], "steel");
}

/// A part of an assembly reports no part settings, as Python (its text scan cannot tell whose
/// they are), but its own PMI only.
#[test]
fn a_part_of_an_assembly_has_no_settings() {
    let written = case("parts/assembly").written_step().unwrap();
    for k in 0..2 {
        let (found, settings) = read(&written, Some(k));
        assert!(settings.is_empty());
        assert!(found.iter().any(|e| e.kind == "datum"), "part {k}");
    }
}

/// Two reads give identical JSON.
#[test]
fn two_reads_give_identical_json() {
    let input = case("nist/nist_ctc_01_asme1_ap242").input().unwrap();
    let written = case("parts/stack").written_step().unwrap();
    for (path, parts) in [(input, 1), (written, 3)] {
        for k in 0..parts {
            let part = (parts > 1).then_some(k);
            let run = || serde_json::to_string(&read(&path, part)).unwrap();
            assert_eq!(run(), run(), "{} part {k}", path.display());
        }
    }
}

#[test]
fn solid_edge_lost_datum_is_unresolved_in_existing_and_cli_output() {
    let path = common::fixtures().join("nist/solid-edge-ctc01.step.gz");
    let loaded = part::load(&path, None).unwrap();
    let reading = existing::read(&loaded).unwrap();
    let labels: BTreeSet<_> = reading
        .existing(&loaded)
        .unwrap()
        .into_iter()
        .filter(|e| e.kind == "datum")
        .map(|e| e.r#type)
        .collect();
    assert_eq!(labels, BTreeSet::from(["A".into(), "C".into()]));
    let unresolved: Vec<_> = reading
        .findings()
        .iter()
        .filter(|f| f.entity == "datum" && f.kind == haecceity::pmi::FindingKind::Unresolved)
        .collect();
    assert_eq!(unresolved.len(), 1);
    assert_eq!(
        unresolved[0].detail,
        "datum B is not read: what establishes it does not resolve"
    );
    let output = Command::new(env!("CARGO_BIN_EXE_specify-pmi"))
        .arg("analyse")
        .arg(&path)
        .arg("-o")
        .arg(std::env::temp_dir().join(format!("pin045-existing-{}.json", std::process::id())))
        .output()
        .unwrap();
    assert!(output.status.success());
    let warnings = String::from_utf8(output.stderr).unwrap();
    assert!(warnings.contains(&unresolved[0].detail), "{warnings}");
}

#[test]
fn basic_dimensions_are_marked_basic_in_existing_and_the_scene() {
    let loaded = part::load(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/nist/nist_ctc_04_asme1_ap242.stp.gz"),
        None,
    )
    .unwrap();
    let found = existing::read_existing(&loaded).unwrap();
    let basic: Vec<_> = found.iter().filter(|d| d.basic).collect();
    assert_eq!(basic.len(), 2);
    for d in &basic {
        assert_eq!(d.kind, "dimension");
        assert!(d.value.is_some());
        assert_eq!((d.upper, d.lower, d.limits), (None, None, None));
    }
    let analysis = specify_pmi::api::analyse(&loaded).unwrap();
    let records = analysis["existing"].as_array().unwrap();
    assert_eq!(
        records.iter().filter(|d| d["basic"] == json!(true)).count(),
        2
    );
    // Absent, not false, everywhere else.
    assert!(
        records
            .iter()
            .all(|d| d.get("basic").is_none() || d["basic"] == json!(true))
    );
    let scene = specify_pmi::pmi_scene::pmi_scene(&loaded.bytes, None).unwrap();
    let framed = scene["specify"]
        .as_object()
        .unwrap()
        .values()
        .filter(|m| m["basic"] == json!(true))
        .count();
    assert_eq!(framed, 2);
}
