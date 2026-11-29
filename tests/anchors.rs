//! Label anchors and their leaders (`src/anchors.rs`, `src/sightlines.rs`).

mod common;

use std::path::{Path, PathBuf};

use haecceity::geom::V3;
use serde_json::{Value, json};
use specify_pmi::anchors::{anchors, key};
use specify_pmi::mesh;
use specify_pmi::part;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/parts")
        .join(name)
}

fn point(value: &Value) -> V3 {
    let p: Vec<f64> = value
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect();
    [p[0], p[1], p[2]]
}

/// The first face of `kind` (and `radius`, if given) in the captured analysis of `case`.
fn face(case: &str, kind: &str, radius: Option<f64>) -> usize {
    let analysis = common::case(case).artifact("analysis").unwrap();
    analysis["faces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| {
            f["kind"] == kind
                && radius.is_none_or(|r| (f["radius"].as_f64().unwrap_or(0.0) - r).abs() < 1e-6)
        })
        .map(|f| f["id"].as_u64().unwrap() as usize)
        .unwrap()
}

#[test]
fn a_shaft_is_labelled_from_its_side_and_a_hole_from_its_open_end() {
    let loaded = part::load(&fixture("pin.step"), None).unwrap();
    let shaft = face("parts/pin", "cylinder", Some(3.0));
    let hole = face("parts/pin", "cylinder", Some(2.1));
    let found = anchors(&loaded, &[vec![shaft], vec![hole]], 40.0);
    let (s, h) = (&found[&key(&[shaft])], &found[&key(&[hole])]);
    // The pin stands along Z: the shaft's leader leaves sideways, square to it.
    let (s_at, s_out) = (point(&s["at"]), point(&s["out"]));
    assert!(s_out[2].abs() < 1e-6 && s["clear"] == true, "{s}");
    assert!((s_at[0].hypot(s_at[1]) - 3.0).abs() < 1e-3, "{s}"); // on its surface
    // The tapped hole opens at the top (Z = 32): its leader leaves up, out of it, from its rim,
    // so the label is not left inside the hole.
    let h_at = point(&h["at"]);
    assert_eq!(h["out"], json!([0.0, 0.0, 1.0]));
    assert_eq!(h["clear"], true);
    assert!((h_at[2] - 32.0).abs() < 1e-6, "{h}");
    assert!((h_at[0].hypot(h_at[1]) - 2.1).abs() < 1e-3, "{h}");
}

/// As in a turned part lying along X: the bore's centre, as build123d gives it, lies on its
/// wall, so a hole must be told by its normal and axis.
#[test]
fn a_hole_along_x_is_labelled_from_its_rim() {
    let name = "a_hole_along_x_is_labelled_from_its_rim";
    let loaded = part::load(&fixture(&format!("{name}.step")), None).unwrap();
    let case = format!("parts/{name}");
    let hole = face(&case, "cylinder", Some(0.8));
    let found = &anchors(&loaded, &[vec![hole]], 21.0)[&key(&[hole])];
    // The mouth: the face square to X with the least centre X (Python's `filter_by(Axis.X)`).
    let analysis = common::case(&case).artifact("analysis").unwrap();
    let mouth = analysis["faces"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["kind"] == "plane" && point(&f["direction"])[0].abs() > 1.0 - 1e-9)
        .map(|f| point(&f["centroid"])[0])
        .fold(f64::INFINITY, f64::min);
    let (at, out) = (point(&found["at"]), point(&found["out"]));
    assert!(
        (out[0].abs() - 1.0).abs() < 1e-9 && found["clear"] == true,
        "{found}"
    );
    assert!(
        (at[0] - mouth).abs() < 1e-6,
        "{found}, mouth at x = {mouth}"
    );
}

#[test]
fn keys_are_sorted_ids() {
    assert_eq!(key(&[3, 1, 12]), "1,3,12");
    assert_eq!(key(&[]), "");
}

#[test]
fn an_empty_group_and_a_repeated_one_are_skipped() {
    let loaded = part::load(&fixture("pin.step"), None).unwrap();
    let found = anchors(&loaded, &[vec![], vec![1, 3], vec![3, 1], vec![99]], 40.0);
    assert_eq!(found.keys().collect::<Vec<_>>(), vec!["1,3"]);
}

/// An unresolved face gets no anchor, nor does a group whose largest face it is (a smaller face
/// is not anchored in its place); a part whose solid is not trusted (rebuilt with unresolved
/// faces, `LoadedPart::degraded`) has no clear leader.
#[test]
fn untrusted_geometry_gives_no_anchor_or_no_clear_leader() {
    let mut loaded = part::load(&fixture("pin.step"), None).unwrap();
    let area = |f: usize| loaded.part.face_moments(f).unwrap().area;
    let (big, small) = if area(1) > area(0) { (1, 0) } else { (0, 1) };
    loaded.unresolved_faces.push(big);
    assert!(anchors(&loaded, &[vec![big]], 40.0).is_empty());
    assert!(anchors(&loaded, &[vec![small, big]], 40.0).is_empty());
    assert_eq!(anchors(&loaded, &[vec![small]], 40.0).len(), 1);
    loaded.unresolved_faces.clear();
    loaded.unresolved_faces.push(1);
    loaded.rebuilt = true;
    assert!(loaded.degraded().is_some());
    let found = anchors(&loaded, &[vec![0], vec![3]], 40.0);
    assert_eq!(found.len(), 2);
    assert!(found.values().all(|a| a["clear"] == false), "{found:?}");
}

#[test]
fn anchors_are_deterministic() {
    let loaded = part::load(&fixture("plate.step"), None).unwrap();
    let groups: Vec<Vec<usize>> = (0..loaded.binding.face_count).map(|f| vec![f]).collect();
    let d = mesh::diagonal(&loaded);
    let a = serde_json::to_string(&anchors(&loaded, &groups, d)).unwrap();
    let again = part::load(&fixture("plate.step"), None).unwrap();
    assert_eq!(
        a,
        serde_json::to_string(&anchors(&again, &groups, d)).unwrap()
    );
}
