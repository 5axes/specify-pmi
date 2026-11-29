//! Faces and features (`src/features.rs`).
//!
//! The behaviour of recognition on the committed parts, and the reading parts of loading (face
//! indices are stable: the same bytes always describe the same faces).

mod common;

use std::path::{Path, PathBuf};

use common::corpus_dir;
use serde_json::{Value, json};
use specify_pmi::features::{self, Feature};
use specify_pmi::part;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/parts")
        .join(name)
}

/// The spool of specify-core's `conftest.py`, if the corpus is here.
fn spool() -> Option<PathBuf> {
    let path = corpus_dir()?.join("cadgenbench/flanged_spool_132.step");
    assert!(
        path.is_file() || std::env::var_os("QUIDDITY_CORPUS_REQUIRED").is_none(),
        "QUIDDITY_CORPUS_REQUIRED: missing corpus input {}",
        path.display()
    );
    path.is_file().then_some(path)
}

fn analyse(path: &Path) -> (Vec<Value>, Vec<Feature>) {
    let loaded = part::load(path, None).unwrap();
    let faces = features::describe_faces(&loaded).unwrap();
    let found = features::recognise(&loaded).unwrap();
    (
        faces
            .iter()
            .map(|f| serde_json::to_value(f).unwrap())
            .collect(),
        found,
    )
}

fn patterns(found: &[Feature]) -> Vec<&Feature> {
    found
        .iter()
        .filter(|f| f.family == "hole_patterns")
        .collect()
}

// --- test_features.py ------------------------------------------------------------------------

/// test_xcaf_load_recognises_what_quiddity_load_does: the loaded part is recognised as
/// quiddity recognises the file read directly.
#[test]
fn the_loaded_part_is_recognised_as_quiddity_recognises_the_file() {
    for path in [fixture("plate.step"), fixture("pin.step")]
        .into_iter()
        .chain(spool())
    {
        let loaded = part::load(&path, None).unwrap();
        let ours = quiddity::correspondence::recognise(&loaded.part);
        let theirs =
            quiddity::correspondence::recognise(&haecceity::read_step_file(&path).unwrap());
        assert_eq!(
            serde_json::to_value(&ours.features).unwrap(),
            serde_json::to_value(&theirs.features).unwrap(),
            "{}",
            path.display()
        );
    }
}

/// test_analysis_is_json_and_ids_are_unique.
#[test]
fn features_are_json_and_ids_are_unique() {
    for path in [fixture("plate.step"), fixture("pin.step")]
        .into_iter()
        .chain(spool())
    {
        let (_, found) = analyse(&path);
        // Python's `json.dumps(allow_nan=False)`: the text is strict JSON (no NaN or Infinity
        // tokens, which serde_json would refuse to read back) and reads back to the same value.
        let value = serde_json::to_value(&found).unwrap();
        let text = serde_json::to_string(&found).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), value);
        let mut ids: Vec<&str> = found.iter().map(|f| f.id.as_str()).collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "{}: duplicate ids", path.display());
    }
}

/// test_hole_patterns_link_every_member: the spool's three bolt circles, every member linked.
#[test]
fn hole_patterns_link_every_member() {
    let Some(spool) = spool() else {
        eprintln!("skipped: no corpus");
        return;
    };
    let (_, found) = analyse(&spool);
    let ids: Vec<&str> = found.iter().map(|f| f.id.as_str()).collect();
    let patterns = patterns(&found);
    assert_eq!(patterns.len(), 3, "{ids:?}");
    for p in patterns {
        assert!(p.notes.is_empty(), "{:?}", p.notes);
        assert_eq!(p.members.len(), p.record["holes"].as_array().unwrap().len());
        assert!(p.members.iter().all(|m| ids.contains(&m.as_str())));
    }
}

/// test_grid_is_linked.
#[test]
fn the_plates_grid_is_linked() {
    let (_, found) = analyse(&fixture("plate.step"));
    let grids = patterns(&found);
    let kinds: Vec<&Value> = grids.iter().map(|g| &g.record["kind"]).collect();
    assert_eq!(kinds, [&json!("grid")]);
    assert_eq!(grids[0].members.len(), 6);
    // The pattern's faces are its members' faces.
    let mut faces: Vec<usize> = found
        .iter()
        .filter(|f| grids[0].members.contains(&f.id))
        .flat_map(|f| f.faces.clone())
        .collect();
    faces.sort_unstable();
    assert_eq!(grids[0].faces, faces);
}

/// test_four_corner_holes_are_quiddity_rectangle_with_members.
#[test]
fn four_corner_holes_are_a_rectangle_with_members() {
    let (_, found) = analyse(&fixture(
        "four_corner_holes_are_quiddity_rectangle_with_members.step",
    ));
    let rects = patterns(&found);
    assert_eq!(rects.len(), 1);
    let rect = rects[0];
    assert_eq!(rect.record["kind"], "rectangle");
    assert!(rect.id.starts_with("hole_patterns.rectangle:"));
    assert!(rect.members.len() == 4 && rect.notes.is_empty());
}

/// test_identical_holes_no_pattern_claims_form_a_set.
#[test]
fn identical_holes_no_pattern_claims_form_a_set() {
    let (_, found) = analyse(&fixture(
        "identical_holes_no_pattern_claims_form_a_set.step",
    ));
    let pairs = patterns(&found);
    assert_eq!(pairs.len(), 1);
    assert_eq!(
        (pairs[0].record["kind"].as_str(), pairs[0].members.len()),
        (Some("set"), 2)
    );
}

// --- test_load.py (reading) ------------------------------------------------------------------

/// test_face_indices_are_stable_across_processes, and determinism: two loads of the same bytes
/// describe the same faces and recognise the same features, to the byte.
#[test]
fn two_runs_give_identical_json() {
    for path in [
        fixture("plate.step"),
        fixture("pin.step"),
        fixture("stack.step"),
    ]
    .into_iter()
    .chain(spool())
    {
        let run = || {
            part::load_all(&path)
                .unwrap()
                .iter()
                .map(|lp| {
                    serde_json::to_string(&(
                        features::describe_faces(lp).unwrap(),
                        features::recognise(lp).unwrap(),
                    ))
                    .unwrap()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(run(), run(), "{}", path.display());
    }
}

/// A part of an assembly with an unresolved face: haecceity's own `Part` of it records the face
/// (upstream need U1, met), so the part is not degraded, but its faces are not described, as
/// haecceity cannot integrate the unresolved face (no area or centroid is made up; the refusal
/// names the face). A part a caller rebuilt itself without that record (`rebuilt`) is still
/// refused by recognition, with the reason.
#[test]
fn recognition_refuses_a_degraded_part() {
    let text = std::fs::read_to_string(fixture("assembly.step")).unwrap();
    let plane = "#1181 = PLANE('',#1182);";
    assert!(text.contains(plane));
    let text = text.replace(
        plane,
        "#1181 = OFFSET_SURFACE('',#99999,0.,.F.);\n#99999 = PLANE('',#1182);",
    );
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("features-degraded.step");
    std::fs::write(&path, text).unwrap();
    let mut pin = part::load(&path, Some(1)).unwrap();
    assert_eq!(pin.degraded(), None);
    assert_eq!(pin.part.unresolved_faces(), [5]);
    assert_eq!(
        features::describe_faces(&pin).unwrap_err(),
        features::FeatureError::NoMoments { part: 1, face: 5 }
    );
    pin.rebuilt = true;
    let why = features::recognise(&pin).unwrap_err().to_string();
    assert!(why.contains("U1") && why.contains("[5]"), "{why}");
    assert!(features::recognise(&part::load(&path, Some(0)).unwrap()).is_ok());
}

/// quiddity #119: a refusal has source faces and a reason, but claims no feature.
#[test]
fn refusals_are_not_question_targets() {
    // quiddity 0.5.0 keeps refusal construction inside the crate (and tests its discovery
    // refusals there), so this uses parts whose recognition publishes refusal records:
    // a section recess refusal and two interior void refusals.
    let Some(dir) = corpus_dir() else {
        return;
    };
    for name in ["mfcadpp_holdout/467.step", "mfcadpp_regressions/11512.step"] {
        let loaded = part::load(&dir.join(name), None).unwrap();
        let recognition = quiddity::correspondence::recognise(&loaded.part);
        let document = quiddity::recognition::document(&recognition, loaded.part.faces.len());
        let refused: Vec<String> = document
            .records
            .iter()
            .filter(|r| r.is_refusal())
            .map(|r| {
                let mut faces = r.faces.clone();
                faces.sort_unstable();
                let faces: Vec<_> = faces.iter().map(usize::to_string).collect();
                format!("{}:{}", r.family, faces.join("."))
            })
            .collect();
        assert!(!refused.is_empty(), "{name} no longer publishes a refusal");
        let features = features::recognise_from(&loaded, &recognition).unwrap();
        assert!(
            features.iter().all(|f| !refused.contains(&f.id)),
            "a refusal became a feature: {refused:?}"
        );
        let analysis =
            json!({"faces": features::describe_faces(&loaded).unwrap(), "features": features});
        let questions = specify_pmi::rules::questions(&analysis, &Default::default()).unwrap();
        assert!(
            questions
                .iter()
                .filter_map(|q| q.feature.as_deref())
                .all(|id| !refused.iter().any(|r| r == id))
        );
    }
}
