//! The part model (`src/part.rs`, port of `load.py`): parts, bindings, face numbering and the
//! U1 stand-in, checked against specify-pmi's own outputs.
//!
//! Ports `tests/test_load.py`'s behavioural tests and `tests/test_assembly.py`'s parts listing.
//! Expected faces of the committed synthetic parts are written below as literals (with the
//! command that produced them).

mod common;

use std::path::{Path, PathBuf};

use haecceity::Part;
use haecceity::geom::Surface;
use haecceity::step::Placement;
use specify_pmi::part::{self, Binding, LOADER_VERSION, LoadedPart};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/parts")
        .join(name)
}

const SYNTHETIC: [&str; 5] = [
    "assembly.step",
    "pin.step",
    "plate.step",
    "stack.step",
    "wrapped.step",
];

/// A corpus file, only from the explicitly configured corpus roots.
fn corpus(relative: &str) -> Option<PathBuf> {
    let path = common::corpus_dir()?.join(relative);
    assert!(
        path.is_file() || std::env::var_os("QUIDDITY_CORPUS_REQUIRED").is_none(),
        "QUIDDITY_CORPUS_REQUIRED: missing corpus input {}",
        path.display()
    );
    path.is_file().then_some(path)
}

/// Python's `describe_faces` kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    P,
    C,
    K,
    T,
    O,
}
use Kind::{C, K, O, P};

impl Kind {
    fn of(surface: &Surface) -> Kind {
        match surface {
            Surface::Plane { .. } => P,
            Surface::Cylinder { .. } => C,
            Surface::Cone { .. } => K,
            Surface::Torus { .. } => Kind::T,
            _ => O,
        }
    }
}

/// A face's kind and area centroid, as Python's `describe_faces` gives them.
fn face(part: &Part, index: usize) -> (Kind, [f64; 3]) {
    let centroid = part
        .face_moments(index)
        .unwrap_or_else(|| panic!("face {index} has no moments"))
        .centroid;
    (Kind::of(&part.faces[index].surface), centroid)
}

/// Python rounds centroids to 6 decimals; within half that unit plus noise is the same point.
fn same_point(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(&b).all(|(x, y)| (x - y).abs() <= 1e-6)
}

/// Face-by-face mismatches between a loaded part and Python's faces: `(index, why)`.
fn mismatches(loaded: &LoadedPart, python: &[(Kind, [f64; 3])]) -> Vec<String> {
    let mut out = Vec::new();
    if loaded.part.faces.len() != python.len() {
        out.push(format!(
            "{} faces, Python {}",
            loaded.part.faces.len(),
            python.len()
        ));
    }
    for (i, &(kind, centroid)) in python.iter().enumerate().take(loaded.part.faces.len()) {
        let (k, c) = face(&loaded.part, i);
        if k != kind || !same_point(c, centroid) {
            out.push(format!(
                "face {i}: {k:?} {c:?}, Python {kind:?} {centroid:?}"
            ));
        }
    }
    out
}

// --- the synthetic parts, against literals from Python ---------------------------------------

/// A part as `parts` lists it: name, faces, instances, placements.
type Listing<'a> = (&'a str, usize, usize, Vec<Placement>);
/// A part's expected name, face count and placements.
type Expected = (&'static str, usize, Vec<Placement>);
/// Python's faces of one part of a file.
type PythonFaces = (&'static str, usize, &'static [(Kind, [f64; 3])]);

/// `specify-pmi parts tests/fixtures/parts/<file>` with specify-pmi's venv, and each part's
/// `load_all(path)[k].binding.to_dict()`.
#[test]
fn parts_and_bindings_are_pythons() {
    let identity = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ];
    let at = |x: f64, z: f64| [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, z]];
    let expected: [(&str, &str, &[Expected]); 5] = [
        (
            "assembly.step",
            "8bcf7a6500f889884b09edecaa73a95953a41fe77d5c85785382eff8589cd716",
            &[
                ("plate", 13, vec![identity]),
                ("pin", 7, vec![at(-30.0, 5.0), at(30.0, 5.0)]),
            ],
        ),
        (
            "pin.step",
            "5315022e025b5167c01b059df0d3a0e4e402bc808ab45b19372e2db40f81868c",
            &[("COMPOUND", 7, vec![identity])],
        ),
        (
            "plate.step",
            "0336b397faae8d94757b1fb0c4a1eca152428559298c6da66c9134851667781e",
            &[("COMPOUND", 14, vec![identity])],
        ),
        (
            "stack.step",
            "1da640ef610f52637a8b898c744b44ac84b6d1051960f81437bc06a3448eaf38",
            &[
                ("base", 11, vec![identity]),
                ("cover", 11, vec![at(0.0, 8.0)]),
                ("pin", 5, vec![at(0.0, -5.0)]),
            ],
        ),
        (
            // Python names a part held alone by an assembly after the assembly.
            "wrapped.step",
            "dd7cc5ee17252e00b875b80b22e15e2c91b5e71e3604aecf140aad72e012f5d5",
            &[("assembly", 7, vec![identity])],
        ),
    ];
    for (file, sha, want) in expected {
        let path = fixture(file);
        let listed = part::parts(&path).unwrap();
        let got: Vec<Listing> = listed
            .iter()
            .map(|p| (p.name.as_str(), p.faces, p.instances, p.placements.clone()))
            .collect();
        let want_listed: Vec<Listing> = want
            .iter()
            .map(|(n, f, p)| (*n, *f, p.len(), p.clone()))
            .collect();
        assert_eq!(got, want_listed, "{file}");
        assert!(listed.iter().enumerate().all(|(i, p)| p.part == i));

        let loaded = part::load_all(&path).unwrap();
        for (k, lp) in loaded.iter().enumerate() {
            assert_eq!(
                lp.binding,
                Binding {
                    source_sha256: sha.into(),
                    face_count: want[k].1,
                    loader_version: 2,
                    part: k,
                },
                "{file} part {k}"
            );
            assert_eq!(lp.part_count, want.len());
            assert_eq!(lp.name, want[k].0);
            assert_eq!(lp.placements, want[k].2, "{file} part {k}");
        }
    }
}

/// The parts listing as JSON, in Python's key order (`api.parts` before it adds `written`), with
/// the product's id after the name (decision D1; not in Python's listing).
#[test]
fn a_parts_listing_serialises_as_pythons() {
    let listed = part::parts(&fixture("assembly.step")).unwrap();
    let json: serde_json::Value = serde_json::to_value(&listed[1]).unwrap();
    let expected: serde_json::Value = serde_json::from_str(
        r#"{"part":1,"name":"pin","product_id":"pin","faces":7,"instances":2,"placements":[[[1.0,0.0,0.0,-30.0],[0.0,1.0,0.0,0.0],[0.0,0.0,1.0,5.0]],[[1.0,0.0,0.0,30.0],[0.0,1.0,0.0,0.0],[0.0,0.0,1.0,5.0]]]}"#,
    )
    .unwrap();
    // Python's key order exactly; the placements are computed, so within common::NEAR.
    let keys = |v: &serde_json::Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&json), keys(&expected));
    common::assert_near(&json, &expected);
    let binding = part::load(&fixture("plate.step"), None).unwrap().binding;
    assert_eq!(
        serde_json::to_string(&binding).unwrap(),
        r#"{"source_sha256":"0336b397faae8d94757b1fb0c4a1eca152428559298c6da66c9134851667781e","face_count":14,"loader_version":2,"part":0}"#
    );
    assert_eq!(LOADER_VERSION, 2);
}

/// Python's faces, from `[(f.kind, f.centroid) for f in describe_faces(lp)]` for each `lp` of
/// `load_all(path)` with specify-core's venv (centroids rounded to 6 decimals as Python does).
#[rustfmt::skip]
const PYTHON_FACES: &[PythonFaces] = &[
    ("assembly.step", 0, &[
        (P, [-50.0, -0.0, -0.0]), (P, [0.0, -30.0, -0.0]), (P, [-0.107847, -0.0, 5.0]),
        (P, [0.0, 30.0, -0.0]), (P, [-0.107847, -0.0, -5.0]), (P, [50.0, -0.0, -0.0]),
        (C, [-30.0, -15.0, -0.0]), (C, [0.0, -15.0, -0.0]), (C, [30.0, -15.0, -0.0]),
        (C, [-30.0, 15.0, -0.0]), (C, [0.0, 15.0, -0.0]), (C, [45.0, -0.0, -0.0]),
        (C, [30.0, 15.0, -0.0]),
    ]),
    ("assembly.step", 1, &[
        (C, [0.0, 0.0, 22.0]), (P, [0.0, 0.0, 32.0]), (P, [-0.0, -0.0, 12.0]),
        (C, [0.0, -0.0, 28.0]), (C, [0.0, 0.0, 6.0]), (P, [-0.0, 0.0, 24.0]), (P, [0.0, 0.0, 0.0]),
    ]),
    ("pin.step", 0, &[
        (C, [0.0, 0.0, 22.0]), (P, [0.0, 0.0, 32.0]), (P, [-0.0, -0.0, 12.0]),
        (C, [0.0, -0.0, 28.0]), (C, [0.0, 0.0, 6.0]), (P, [-0.0, 0.0, 24.0]), (P, [0.0, 0.0, 0.0]),
    ]),
    ("plate.step", 0, &[
        (P, [-50.0, -0.0, -0.0]), (P, [0.0, -30.0, -0.0]), (P, [-0.108793, -0.0, 5.0]),
        (P, [0.0, 30.0, -0.0]), (P, [-0.108793, -0.0, -5.0]), (P, [50.0, -0.0, -0.0]),
        (C, [-30.0, -15.0, -0.0]), (C, [0.0, -15.0, -0.0]), (C, [30.0, -15.0, -0.0]),
        (C, [0.0, 0.0, -0.0]), (C, [-30.0, 15.0, -0.0]), (C, [0.0, 15.0, -0.0]),
        (C, [45.0, -0.0, -0.0]), (C, [30.0, 15.0, -0.0]),
    ]),
    ("stack.step", 0, &[
        (P, [-30.0, -0.0, -0.0]), (P, [-0.0, -20.0, -0.0]), (P, [-0.0, -0.0, 5.0]),
        (P, [-0.0, 20.0, -0.0]), (P, [-0.0, -0.0, -5.0]), (P, [30.0, -0.0, -0.0]),
        (C, [-20.0, -10.0, -0.0]), (C, [20.0, -10.0, -0.0]), (C, [-20.0, 10.0, -0.0]),
        (C, [0.0, 0.0, -0.0]), (C, [20.0, 10.0, -0.0]),
    ]),
    ("stack.step", 1, &[
        (P, [-30.0, 0.0, 0.0]), (P, [0.0, -20.0, 0.0]), (P, [-0.0, 0.0, 3.0]),
        (P, [0.0, 20.0, 0.0]), (P, [-0.0, 0.0, -3.0]), (P, [30.0, 0.0, 0.0]),
        (C, [-20.0, -10.0, -0.0]), (C, [20.0, -10.0, -0.0]), (C, [-20.0, 10.0, -0.0]),
        (C, [0.0, 0.0, 0.0]), (C, [20.0, 10.0, -0.0]),
    ]),
    ("stack.step", 2, &[
        (C, [0.0, 0.0, 17.5]), (P, [0.0, 0.0, 19.0]), (P, [0.0, 0.0, 16.0]), (C, [0.0, 0.0, 8.0]),
        (P, [0.0, 0.0, 0.0]),
    ]),
    ("wrapped.step", 0, &[
        (P, [-50.0, -0.0, -0.0]), (P, [0.0, -30.0, -0.0]), (P, [0.0, -0.0, 5.0]),
        (P, [0.0, 30.0, -0.0]), (P, [0.0, -0.0, -5.0]), (P, [50.0, -0.0, -0.0]),
        (C, [0.0, 0.0, -0.0]),
    ]),
];

#[test]
fn every_synthetic_face_is_pythons_face_at_the_same_index() {
    let mut checked = 0;
    for file in SYNTHETIC {
        let loaded = part::load_all(&fixture(file)).unwrap();
        let want: Vec<_> = PYTHON_FACES.iter().filter(|(f, ..)| *f == file).collect();
        assert_eq!(loaded.len(), want.len(), "{file}");
        for (lp, (_, k, faces)) in loaded.iter().zip(want) {
            assert_eq!(lp.binding.part, *k);
            let bad = mismatches(lp, faces);
            assert!(bad.is_empty(), "{file} part {k}: {bad:#?}");
            checked += faces.len();
        }
    }
    assert_eq!(checked, 75);
}

// --- test_load.py ---------------------------------------------------------------------------

/// test_face_indices_are_stable_across_processes: the same bytes number faces the same way
/// every time, here two loads in one process (nothing in the load depends on the process).
#[test]
fn loading_twice_gives_the_same_faces_bindings_and_unresolved_lists() {
    let mut files: Vec<PathBuf> = SYNTHETIC.iter().map(|f| fixture(f)).collect();
    files.extend(corpus("cadgenbench/flanged_spool_132.step"));
    files.extend(corpus("nist/nist_ctc_02_asme1_rc.stp"));
    for path in files {
        let signature = |parts: &[LoadedPart]| -> Vec<String> {
            parts
                .iter()
                .map(|lp| {
                    let faces: Vec<String> = (0..lp.part.faces.len())
                        .map(|i| {
                            let (k, c) = face(&lp.part, i);
                            let bits = c.map(f64::to_bits);
                            format!("{i}:{k:?}:{bits:?}:{}", lp.face_entity(i))
                        })
                        .collect();
                    format!(
                        "{:?}|{}|{:?}|{:?}|{}",
                        lp.binding,
                        faces.join(","),
                        lp.unresolved_faces,
                        lp.unresolved_edges,
                        lp.rebuilt
                    )
                })
                .collect()
        };
        let a = signature(&part::load_all(&path).unwrap());
        let b = signature(&part::load_all(&path).unwrap());
        assert_eq!(a, b, "{}", path.display());
    }
}

/// test_binding_identifies_the_file.
#[test]
fn the_binding_identifies_the_file() {
    let a = part::load(&fixture("plate.step"), None).unwrap();
    let b = part::load(&fixture("pin.step"), None).unwrap();
    assert_ne!(a.binding.source_sha256, b.binding.source_sha256);
    assert_eq!(a.binding.face_count, a.part.faces.len());
    assert_eq!(a.binding.face_count, a.definition.faces.len());
}

/// test_index_of_round_trips, in haecceity's terms: face `i` is the face read from
/// `face_entity(i)`, and the definition finds `i` again from it.
#[test]
fn each_face_is_read_from_its_entity() {
    for file in SYNTHETIC {
        for lp in part::load_all(&fixture(file)).unwrap() {
            for i in 0..lp.binding.face_count {
                assert_eq!(lp.definition.face_index(lp.face_entity(i)), Some(i));
                assert_eq!(lp.part.face_source(i).unwrap().entity, lp.face_entity(i));
            }
        }
    }
}

/// test_an_assembly_holding_one_solid_is_numbered_on_the_solid.
#[test]
fn an_assembly_holding_one_solid_is_numbered_on_the_solid() {
    let lp = part::load(&fixture("wrapped.step"), None).unwrap();
    assert_eq!(lp.binding.face_count, 7);
    assert_eq!(lp.part.solids.len(), 1);
    assert_eq!(lp.part.solids[0].faces, (0..7).collect::<Vec<_>>());
    assert!(
        !lp.rebuilt,
        "a part placed once at the origin is read_step's own Part"
    );
}

/// test_nist_ctc_03_loads_through_its_assembly.
#[test]
fn nist_ctc_03_loads_through_its_assembly() {
    let Some(path) = corpus("nist/nist_ctc_03_asme1_rc.stp") else {
        eprintln!("skipped: corpus not present");
        return;
    };
    let lp = part::load(&path, None).unwrap();
    assert_eq!(lp.binding.face_count, 139);
    assert!(!lp.rebuilt);
}

/// test_a_file_with_two_parts_must_say_which, on the committed two-part assembly.
#[test]
fn a_file_with_two_parts_must_say_which() {
    let path = fixture("assembly.step");
    let err = part::load(&path, None).unwrap_err().to_string();
    assert_eq!(
        err,
        format!(
            "{} is an assembly of 2 parts; choose one (0: plate, 1: pin)",
            path.display()
        )
    );
    assert_eq!(part::load(&path, Some(1)).unwrap().binding.part, 1);
    let err = part::load(&path, Some(2)).unwrap_err().to_string();
    assert_eq!(
        err,
        format!("{} has 2 part(s); there is no part 2", path.display())
    );
}

#[test]
fn unreadable_files_are_refused() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let missing = dir.join("no-such-file.step");
    let err = part::load(&missing, None).unwrap_err().to_string();
    assert!(
        err.starts_with(&format!("cannot read STEP file {}", missing.display())),
        "{err}"
    );

    // A gzipped file is read decompressed (tests/gzip.rs), no longer refused.
    let junk = dir.join("junk.step");
    std::fs::write(&junk, "not a STEP file").unwrap();
    let err = part::load(&junk, None).unwrap_err().to_string();
    assert!(err.starts_with("cannot read STEP file"), "{err}");
}

// --- test_assembly.py ------------------------------------------------------------------------

/// test_each_part_is_listed_once_with_where_its_instances_are (the `written` flag is the API's).
#[test]
fn each_part_is_listed_once_with_where_its_instances_are() {
    let listed = part::parts(&fixture("assembly.step")).unwrap();
    let [plate, pin] = listed.as_slice() else {
        panic!("{listed:?}")
    };
    assert_eq!(
        (plate.name.as_str(), plate.faces, plate.instances),
        ("plate", 13, 1)
    );
    assert_eq!((pin.name.as_str(), pin.faces, pin.instances), ("pin", 7, 2));
    let translations: Vec<Vec<f64>> = pin
        .placements
        .iter()
        .map(|p| p.iter().map(|row| row[3]).collect())
        .collect();
    common::assert_near(&translations, [[-30.0, 0.0, 5.0], [30.0, 0.0, 5.0]]);
}

// --- haecceity's own Part of every part, and its unresolved lists ----------------------------

/// A file of one part placed once at the origin is haecceity's own `Part`, not rebuilt.
#[test]
fn a_single_part_file_uses_read_steps_part() {
    for file in ["plate.step", "pin.step", "wrapped.step"] {
        let path = fixture(file);
        let lp = part::load(&path, None).unwrap();
        let whole = haecceity::read_step(&std::fs::read(&path).unwrap()).unwrap();
        assert!(!lp.rebuilt, "{file}");
        assert_eq!(lp.part.faces.len(), whole.faces.len());
        assert_eq!(lp.part.edges.len(), whole.edges.len());
        assert_eq!(lp.unresolved_faces, whole.unresolved_faces());
        assert_eq!(lp.unresolved_edges, whole.unresolved_edges());
        assert_eq!(lp.degraded(), None);
    }
}

/// A part of an assembly, or a part placed more than once, is haecceity's own `Part`
/// (`StepFile::part`, upstream need U1, met): its unresolved lists are its own `Part`'s and are
/// read_step's restricted to the part's first instance and re-indexed (faces by the `#N` they
/// were read from, edges likewise), and its topology is the instance's: the same faces, edges and
/// solids, by source. (Before U1 was met these parts were rebuilt by a stand-in; the same checks
/// held of it.)
fn check_own(path: &Path, lp: &LoadedPart, whole: &Part) {
    assert!(!lp.rebuilt, "{}", path.display());
    assert_eq!(lp.unresolved_faces, lp.part.unresolved_faces());
    assert_eq!(lp.unresolved_edges, lp.part.unresolved_edges());
    for i in 0..lp.binding.face_count {
        assert_eq!(lp.part.face_source(i).unwrap().entity, lp.face_entity(i));
    }
    let instances = &lp.definition.placements[0].instances;
    let ours =
        |s: Option<haecceity::brep::Source>| s.is_some_and(|s| instances.contains(&s.instance));
    // Faces: the instance's, in the definition's order.
    let face_of: std::collections::HashMap<u64, usize> = (0..whole.faces.len())
        .filter(|&f| ours(whole.face_source(f)))
        .map(|f| (whole.face_source(f).unwrap().entity, f))
        .collect();
    assert_eq!(face_of.len(), lp.part.faces.len(), "{}", path.display());
    let mut want_faces: Vec<usize> = whole
        .unresolved_faces()
        .iter()
        .filter(|&&f| ours(whole.face_source(f)))
        .map(|&f| {
            let entity = whole.face_source(f).unwrap().entity;
            lp.definition.face_index(entity).unwrap()
        })
        .collect();
    want_faces.sort_unstable();
    assert_eq!(lp.unresolved_faces, want_faces, "{}", path.display());
    // Edges: map the part's edges to the whole read's through the faces' loops.
    let mut edge_map = std::collections::HashMap::new();
    for (i, &entity) in lp.definition.faces.iter().enumerate() {
        let old = &whole.faces[face_of[&entity]];
        let new = &lp.part.faces[i];
        assert_eq!(old.loops.len(), new.loops.len());
        for (lo, ln) in old.loops.iter().zip(&new.loops) {
            assert_eq!(lo.edges.len(), ln.edges.len());
            for (&(eo, d0), &(en, d1)) in lo.edges.iter().zip(&ln.edges) {
                assert_eq!(d0, d1);
                assert_eq!(*edge_map.entry(eo).or_insert(en), en);
            }
        }
    }
    assert_eq!(edge_map.len(), lp.part.edges.len());
    let mut want_edges: Vec<usize> = whole
        .unresolved_edges()
        .iter()
        .filter(|&&e| ours(whole.edge_source(e)))
        .map(|e| edge_map[e])
        .collect();
    want_edges.sort_unstable();
    assert_eq!(lp.unresolved_edges, want_edges, "{}", path.display());
    let solids = whole
        .solids
        .iter()
        .enumerate()
        .filter(|(s, _)| instances.contains(s))
        .count();
    assert_eq!(lp.part.solids.len(), solids);
    assert_eq!(lp.degraded(), None);
}

#[test]
fn parts_of_assemblies_carry_their_instances_unresolved_lists() {
    let mut checked = 0;
    for file in SYNTHETIC {
        let path = fixture(file);
        let whole = haecceity::read_step(&std::fs::read(&path).unwrap()).unwrap();
        let parts = part::load_all(&path).unwrap();
        for lp in &parts {
            if parts.len() > 1 || lp.placements.len() > 1 {
                check_own(&path, lp, &whole);
                checked += 1;
            }
        }
    }
    // assembly.step: plate and pin; stack.step: base, cover, pin.
    assert_eq!(checked, 5);
}

/// Every selected corpus file (a gzipped one decompressed first): loads or
/// is refused with a reason; no part is rebuilt or degraded; a part whose file holds more than
/// one instance of it or other parts beside it carries its first instance's unresolved lists
/// (`check_own`). Which parts have unresolved faces or edges is printed.
#[test]
fn corpus_parts_and_their_unresolved_faces() {
    let Some(root) = common::corpus_dir() else {
        eprintln!("skipped: corpus not present");
        return;
    };
    let mut files: Vec<_> = common::cases()
        .iter()
        .filter(|c| c.kind() == "corpus")
        .filter_map(|c| c.input())
        .collect();
    files.sort();
    files.dedup();
    let (mut loaded, mut refused) = (0, 0);
    for file in &files {
        let name = file
            .strip_prefix(&root)
            .unwrap_or(file)
            .display()
            .to_string();
        // Case::input already verifies hashes and decompresses once through the harness.
        let path = file.as_path();
        let parts = match part::load_all(path) {
            Ok(parts) => parts,
            Err(e) => {
                eprintln!("refused  {name}: {e}");
                refused += 1;
                continue;
            }
        };
        loaded += 1;
        let assembled = |lp: &LoadedPart| parts.len() > 1 || lp.placements.len() > 1;
        let whole = parts
            .iter()
            .any(assembled)
            .then(|| haecceity::read_step(&std::fs::read(path).unwrap()).unwrap());
        for lp in &parts {
            assert!(!lp.rebuilt, "{name} part {}", lp.binding.part);
            match &whole {
                Some(whole) if assembled(lp) => check_own(path, lp, whole),
                _ => assert!(lp.part.face_source(0).is_some() && lp.degraded().is_none()),
            }
            if !lp.unresolved_faces.is_empty() || !lp.unresolved_edges.is_empty() {
                eprintln!(
                    "unresolved {name} part {}: faces {:?} edges {:?} rebuilt {} degraded {}",
                    lp.binding.part,
                    lp.unresolved_faces,
                    lp.unresolved_edges,
                    lp.rebuilt,
                    lp.degraded().is_some()
                );
            }
        }
    }
    eprintln!("corpus: {loaded} loaded, {refused} refused");
    assert!(loaded > 0);
}

/// A part of an assembly with an unresolved face keeps haecceity's record of it in its own
/// `Part`, so it is not degraded (before U1 was met, the stand-in rebuilt it without the record
/// and reported it degraded); the other part of the same file has none. assembly.step with the
/// pin's drill floor (#1248, the pin's face 5) written on an `OFFSET_SURFACE`, which haecceity
/// does not model (as its own `unresolved_surface.step`).
#[test]
fn a_part_with_an_unresolved_face_keeps_haecceitys_record() {
    let text = std::fs::read_to_string(fixture("assembly.step")).unwrap();
    let plane = "#1181 = PLANE('',#1182);";
    assert!(text.contains(plane));
    let text = text.replace(
        plane,
        "#1181 = OFFSET_SURFACE('',#99999,0.,.F.);\n#99999 = PLANE('',#1182);",
    );
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("assembly-unresolved.step");
    std::fs::write(&path, text).unwrap();
    let whole = haecceity::read_step(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        whole.unresolved_faces().len(),
        2,
        "both instances of the pin"
    );

    let pin = part::load(&path, Some(1)).unwrap();
    assert_eq!(pin.face_entity(5), 1248);
    assert_eq!(pin.unresolved_faces, [5]);
    // The Part itself has the record, which recognition and solid validity read.
    assert_eq!(pin.part.unresolved_faces(), [5]);
    check_own(&path, &pin, &whole);

    let plate = part::load(&path, Some(0)).unwrap();
    assert!(plate.unresolved_faces.is_empty());
    check_own(&path, &plate, &whole);
}
