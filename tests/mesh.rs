//! The mesh for the picker (`src/mesh.rs`, on haecceity's mesher): its behaviour on the
//! committed parts, and on every captured input each face's triangles against the exact
//! geometry: area within 1% of haecceity's `face_moments` area, every triangle's centroid within
//! the deflection of the surface, every triangle wound outward (`face_checks`).

mod common;

use std::path::{Path, PathBuf};

use common::{cases, corpus_dir};
use haecceity::geom::{self, V3};
use serde_json::{Value, json};
use specify_pmi::mesh::FaceMesh;
use specify_pmi::mesh::{self, ANGULAR_DEFLECTION};
use specify_pmi::part::{self, LoadedPart};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/parts")
        .join(name)
}

fn load(name: &str) -> LoadedPart {
    part::load(&fixture(name), None).unwrap()
}

/// The captured analysis of a synthetic part (for face kinds, directions and areas).
fn analysis(case: &str) -> Value {
    common::case(case).artifact("analysis").unwrap()
}

fn numbers(value: &Value) -> Vec<f64> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
}

fn usizes(value: &Value) -> Vec<usize> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as usize)
        .collect()
}

/// A mesh in the JSON format, its arrays read once.
struct Mesh {
    positions: Vec<f64>,
    indices: Vec<usize>,
    faces: Vec<(usize, usize)>,
}

impl Mesh {
    fn new(m: &Value) -> Self {
        Mesh {
            positions: numbers(&m["positions"]),
            indices: usizes(&m["indices"]),
            faces: m["faces"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    let r = usizes(r);
                    (r[0], r[1])
                })
                .collect(),
        }
    }

    /// Triangle `t`'s corners.
    fn triangle(&self, t: usize) -> [V3; 3] {
        let p = &self.positions;
        [0, 1, 2].map(|k| {
            let v = self.indices[3 * t + k];
            [p[3 * v], p[3 * v + 1], p[3 * v + 2]]
        })
    }

    /// The mesh's area on `face` (Python's `_area`).
    fn area(&self, face: usize) -> f64 {
        let (start, count) = self.faces[face];
        (start..start + count)
            .map(|t| geom::norm(normal(self.triangle(t))) / 2.0)
            .sum()
    }

    /// Signed volume of the mesh: positive and near the solid's only if every triangle, on
    /// curved and reversed faces too, winds outward (Python's `_volume`).
    fn volume(&self) -> f64 {
        (0..self.indices.len() / 3)
            .map(|t| {
                let [a, b, c] = self.triangle(t);
                geom::dot(a, geom::cross(b, c))
            })
            .sum::<f64>()
            / 6.0
    }
}

fn normal(tri: [V3; 3]) -> V3 {
    let [a, b, c] = tri;
    geom::cross(geom::sub(b, a), geom::sub(c, a))
}

#[test]
fn the_mesh_is_bound_to_the_file() {
    let loaded = load("plate.step");
    let m = mesh::mesh(&loaded);
    assert_eq!(m["format"], "pmi-assist-mesh");
    assert_eq!(m["version"], 2);
    assert_eq!(m["binding"], serde_json::to_value(&loaded.binding).unwrap());
}

#[test]
fn every_face_owns_a_contiguous_run_of_triangles() {
    let loaded = load("plate.step");
    let m = Mesh::new(&mesh::mesh(&loaded));
    assert_eq!(m.faces.len(), loaded.binding.face_count);
    let mut expected = 0;
    for (face, &(start, count)) in m.faces.iter().enumerate() {
        assert!(
            start == expected && count > 0,
            "face {face}: {start} {count}"
        );
        expected += count;
    }
    assert_eq!(expected * 3, m.indices.len());
    assert!(*m.indices.iter().max().unwrap() < m.positions.len() / 3);
}

/// A face's triangles wind with its outward side, reversed faces included.
#[test]
fn triangles_face_outward() {
    let loaded = load("plate.step");
    let m = Mesh::new(&mesh::mesh(&loaded));
    for face in analysis("parts/plate")["faces"].as_array().unwrap() {
        if face["kind"] != "plane" {
            continue;
        }
        let id = face["id"].as_u64().unwrap() as usize;
        let direction = numbers(&face["direction"]);
        let (start, count) = m.faces[id];
        for t in start..start + count {
            let n = normal(m.triangle(t));
            assert!(geom::dot(n, [direction[0], direction[1], direction[2]]) > 0.0);
        }
    }
}

#[test]
fn a_part_inside_an_assembly_is_meshed_in_its_own_numbering() {
    let loaded = load("wrapped.step");
    let m = mesh::mesh(&loaded);
    assert_eq!(m["faces"].as_array().unwrap().len(), 7);
    assert_eq!(loaded.binding.face_count, 7);
    let edges = m["edges"].as_array().unwrap();
    assert!(!edges.is_empty());
    assert!(edges.iter().all(|l| l.as_array().unwrap().len() % 3 == 0));
}

fn solid_volume(loaded: &LoadedPart) -> f64 {
    (0..loaded.part.solids.len())
        .map(|s| loaded.part.solid_mass(s).unwrap().0)
        .sum()
}

#[test]
fn every_triangle_winds_outward() {
    let mut parts = vec![("plate".to_owned(), load("plate.step"))];
    let spool = corpus_dir().map(|d| d.join("cadgenbench/flanged_spool_132.step"));
    if let Some(path) = &spool {
        assert!(
            path.is_file() || std::env::var_os("QUIDDITY_CORPUS_REQUIRED").is_none(),
            "QUIDDITY_CORPUS_REQUIRED: missing corpus input {}",
            path.display()
        );
    }
    match spool {
        Some(spool) if spool.is_file() => {
            parts.push(("spool".to_owned(), part::load(&spool, None).unwrap()))
        }
        _ => println!("skipped spool: no corpus (set QUIDDITY_CORPUS)"),
    }
    for (name, loaded) in parts {
        let (meshed, solid) = (
            Mesh::new(&mesh::mesh(&loaded)).volume(),
            solid_volume(&loaded),
        );
        assert!(
            (meshed - solid).abs() <= 0.01 * solid,
            "{name}: mesh volume {meshed}, solid {solid}"
        );
    }
}

/// The faces meshed are numbered as the analysis numbers them: each range's triangles have the
/// area of the face the analysis gives that index.
#[test]
fn each_face_range_covers_that_face() {
    let loaded = load("plate.step");
    let m = Mesh::new(&mesh::mesh(&loaded));
    for face in analysis("parts/plate")["faces"].as_array().unwrap() {
        let id = face["id"].as_u64().unwrap() as usize;
        let expected = face["area"].as_f64().unwrap();
        let got = m.area(id);
        assert!(
            (got - expected).abs() <= 0.02 * expected,
            "face {id}: {got} against {expected}"
        );
    }
}

/// Meshing reads the part and changes nothing: the same mesh before and after anything else
/// (anchors, which triangulate faces too; meshing again).
#[test]
fn meshing_is_independent_of_what_ran_before() {
    let fresh = mesh::mesh(&load("plate.step"));
    let used = load("plate.step");
    let groups: Vec<Vec<usize>> = (0..used.binding.face_count).map(|f| vec![f]).collect();
    specify_pmi::anchors::anchors(&used, &groups, mesh::diagonal(&used));
    assert_eq!(mesh::mesh(&used), fresh);
    assert_eq!(mesh::mesh(&used), fresh);
}

#[test]
fn meshing_twice_gives_the_same_text() {
    for name in ["plate.step", "pin.step", "assembly.step"] {
        let path = fixture(name);
        for loaded in part::load_all(&path).unwrap() {
            let a = serde_json::to_string(&mesh::mesh(&loaded)).unwrap();
            let b = serde_json::to_string(&mesh::mesh(
                &part::load(&path, Some(loaded.binding.part)).unwrap(),
            ))
            .unwrap();
            assert_eq!(a, b, "{name}#{}", loaded.binding.part);
        }
    }
}

/// A face that does not triangulate has an empty range and is listed in `missing`. Built two
/// ways: a face whose surface is recorded as unresolved (the real path), and a triangulation
/// that fails on one face (Python's monkeypatched `_triangulation`).
#[test]
fn a_face_that_does_not_triangulate_is_reported() {
    let mut loaded = load("plate.step");
    loaded.unresolved_faces.push(2);
    let m = mesh::mesh(&loaded);
    assert_eq!(m["missing"], json!([2]));
    assert_eq!(Mesh::new(&m).faces[2].1, 0);
    assert!(Mesh::new(&m).faces[3].1 > 0);

    let loaded = load("plate.step");
    let m = mesh::mesh_with(&loaded, |face, deflection| {
        if face == 2 {
            Err("refused for the test".into())
        } else {
            mesh::face_mesh(&loaded, face, deflection)
        }
    });
    assert_eq!(m["missing"], json!([2]));
    assert_eq!(Mesh::new(&m).faces[2].1, 0);
}

/// The plate's 12 box edges and the bore's two circles; not the bore's seam.
#[test]
fn seams_are_not_drawn_as_edges() {
    assert_eq!(
        mesh::mesh(&load("wrapped.step"))["edges"]
            .as_array()
            .unwrap()
            .len(),
        14
    );
}

/// A solid placed inside an assembly: the mesh's planes are the analysis's.
#[test]
fn a_placed_part_is_meshed_in_the_frame_the_analysis_uses() {
    let name = "a_placed_part_is_meshed_in_the_frame_the_analysis_uses";
    let loaded = load(&format!("{name}.step"));
    let m = Mesh::new(&mesh::mesh(&loaded));
    let (p, ix) = (&m.positions, &m.indices);
    let mut planes = 0;
    for face in analysis(&format!("parts/{name}"))["faces"]
        .as_array()
        .unwrap()
    {
        if face["kind"] != "plane" {
            continue;
        }
        planes += 1;
        let id = face["id"].as_u64().unwrap() as usize;
        let (centroid, direction) = (numbers(&face["centroid"]), numbers(&face["direction"]));
        let (start, count) = m.faces[id];
        for &v in &ix[3 * start..3 * (start + count)] {
            let offset: f64 = (0..3)
                .map(|i| (p[3 * v + i] - centroid[i]) * direction[i])
                .sum();
            assert!(
                offset.abs() < 1e-3,
                "face {id}: a vertex {offset} off its plane"
            );
        }
    }
    assert!(planes > 0);
}

/// The length of a face's boundary (each loop's edges, a seam twice).
fn perimeter(loaded: &LoadedPart, face: usize) -> f64 {
    let part = &loaded.part;
    part.faces[face]
        .loops
        .iter()
        .flat_map(|l| &l.edges)
        .map(|&(e, _)| {
            part.edges[e]
                .samples
                .windows(2)
                .map(|w| geom::dist(w[0], w[1]))
                .sum::<f64>()
        })
        .sum()
}

/// Known haecceity meshing issues, by corpus file stem and face: each may fail only the one
/// check named. Every other face must pass every check in `face_checks`.
const KNOWN_MESH_ISSUES: &[(&str, usize, &str)] = &[
    // A freeform face whose boundary samples cross at a narrow neck (self-crossing uv loops).
    ("cgb202", 399, "triangulated"),
    // A folded freeform surface: refinement does not settle.
    ("13975", 1, "converged"),
];

/// A triangle this small (about 12 µm across) wound inward at a degenerate corner of a
/// freeform face is a known speck of haecceity's triangulation, not a wrong face.
const SPECK_AREA: f64 = 1e-4;

/// Each face's triangles against the exact geometry, as failures `(face, check, detail)`:
///
/// - `triangulated`: the face triangulates, unless its exact area is below one deflection
///   square (a zero-area face has nothing to draw);
/// - `converged`: refinement reached the deflection;
/// - `folded_dropped`: triangles left out as folded against the surface leave a gap of at most
///   one deflection square in all (below what the mesh resolves);
/// - `area`: the mesh's area within 1% of haecceity's `face_moments` area, or within what the
///   boundary's chords may cut off or add (its length times the deflection) on a slender face;
/// - `centroid_deviation`: every triangle's centroid within the deflection of the surface
///   (0.1% over is float noise at the deflection's scale);
/// - `inward_triangles`: every triangle wound outward, but for specks (`SPECK_AREA`).
fn face_checks(
    loaded: &LoadedPart,
    faces: &[Result<FaceMesh, String>],
) -> Vec<(usize, &'static str, String)> {
    let part = &loaded.part;
    let deflection = mesh::deflection(loaded);
    let mut out = Vec::new();
    for (face, result) in faces.iter().enumerate() {
        let exact = part.face_moments(face).map(|m| m.area);
        let fm = match result {
            Ok(fm) => fm,
            Err(why) => {
                if exact.is_none_or(|area| area > deflection * deflection) {
                    out.push((face, "triangulated", why.clone()));
                }
                continue;
            }
        };
        if !fm.converged {
            out.push((face, "converged", "stopped short of the deflection".into()));
        }
        if fm.folded_dropped.0 > 0 && fm.folded_dropped.1 > deflection * deflection {
            out.push((
                face,
                "folded_dropped",
                format!(
                    "{} triangles, {} mm2",
                    fm.folded_dropped.0, fm.folded_dropped.1
                ),
            ));
        }
        if let Some(exact) = exact {
            let got = fm.area();
            if (got - exact).abs() > 0.01 * exact
                && (got - exact).abs() > perimeter(loaded, face) * deflection
            {
                out.push((face, "area", format!("mesh {got}, exact {exact}")));
            }
        }
        let surface = &part.faces[face].surface;
        let (mut worst, mut wrong) = (0.0_f64, 0);
        for (t, tri) in fm.triangles.iter().enumerate() {
            let corners = tri.map(|k| fm.points[k]);
            let centre = geom::scale(
                geom::add(geom::add(corners[0], corners[1]), corners[2]),
                1.0 / 3.0,
            );
            // The surface point nearest the centroid, projected from each corner's parameters:
            // a vertex on a seam carries one side's, so their mean is no hint.
            let nearest = tri
                .iter()
                .filter_map(|&k| surface.parameters(centre, Some(fm.uv[k])))
                .map(|(u, v)| (geom::dist(surface.value(u, v), centre), (u, v)))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((off, (u, v))) = nearest else {
                continue;
            };
            worst = worst.max(off);
            if fm.triangle_area(t) > SPECK_AREA
                && let Some(n) = part.face_normal(face, u, v)
                && geom::dot(normal(corners), n) <= 0.0
            {
                wrong += 1;
            }
        }
        if worst > deflection * (1.0 + 1e-3) {
            out.push((
                face,
                "centroid_deviation",
                format!("{worst} over the deflection {deflection}"),
            ));
        }
        if wrong > 0 {
            out.push((face, "inward_triangles", format!("{wrong} triangles")));
        }
    }
    out
}

/// Every part of every captured input file meshes to its exact geometry (`face_checks`),
/// but for `KNOWN_MESH_ISSUES`; every known issue is still met (else it is fixed: remove it).
#[test]
fn every_captured_part_meshes_to_its_exact_geometry() {
    let mut inputs = std::collections::BTreeSet::new();
    let mut failures = Vec::new();
    let mut met = Vec::new();
    let (mut meshed, mut triangles, mut unconverged) = (0, 0, 0);
    for case in cases() {
        if case.part().is_some() {
            continue;
        }
        let Some(input) = case.input() else { continue };
        if !inputs.insert(input.clone()) {
            continue;
        }
        let stem = case.name.rsplit('/').next().unwrap().to_owned();
        let file = part::File::read(&input).unwrap_or_else(|e| panic!("{}: {e}", case.name));
        for loaded in file
            .load_all()
            .unwrap_or_else(|e| panic!("{}: {e}", case.name))
        {
            let k = loaded.binding.part;
            if let Some(why) = loaded.degraded() {
                println!("{}#{k}: degraded: {why}", case.name);
            }
            let deflection = mesh::deflection(&loaded);
            let faces: Vec<Result<FaceMesh, String>> = (0..loaded.binding.face_count)
                .map(|f| mesh::face_mesh(&loaded, f, deflection))
                .collect();
            let rust = mesh::mesh_with(&loaded, |f, _| faces[f].clone());
            meshed += 1;
            triangles += rust["indices"].as_array().unwrap().len() / 3;
            unconverged += faces.iter().flatten().filter(|f| !f.converged).count();
            for (face, check, detail) in face_checks(&loaded, &faces) {
                if KNOWN_MESH_ISSUES.contains(&(stem.as_str(), face, check)) {
                    met.push((stem.clone(), face, check));
                } else {
                    failures.push(format!("{}#{k} face {face} {check}: {detail}", case.name));
                }
            }
        }
    }
    println!(
        "meshed {meshed} parts, {triangles} triangles, {unconverged} faces stopped short of the \
         deflection (angular {ANGULAR_DEFLECTION})"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    for &(stem, face, check) in KNOWN_MESH_ISSUES {
        let selected = inputs.iter().any(|i| {
            i.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&format!("{stem}.")))
        });
        if selected {
            assert!(
                met.contains(&(stem.to_owned(), face, check)),
                "{stem} face {face} now passes {check}: remove it from KNOWN_MESH_ISSUES"
            );
        }
    }
}

/// Independently check 66 barycentric lattice points per curved output triangle against
/// analytic radial distances. This lattice does not reuse the production samples.
#[test]
fn requested_deviation_is_measured_on_curved_output() {
    for (name, kind, radius) in [
        ("mesh_sphere.step", "sphere", 60.0),
        ("mesh_cylinder.step", "cylinder", 50.0),
        ("mesh_torus.step", "torus", 3.0),
    ] {
        let loaded = load(name);
        for limit in [0.1, 0.01, 1.0] {
            let value = mesh::mesh_with_max_deviation(&loaded, limit).unwrap();
            assert_eq!(value["max_deviation_mm"], limit);
            assert!(value["missing"].as_array().unwrap().is_empty());
            let parsed = Mesh::new(&value);
            let mut worst = 0.0_f64;
            let mut area = 0.0;
            for (face, &(start, count)) in parsed.faces.iter().enumerate() {
                if matches!(
                    loaded.part.faces[face].surface,
                    haecceity::geom::Surface::Plane { .. }
                ) {
                    continue;
                }
                for triangle in parsed.indices[3 * start..3 * (start + count)]
                    .as_chunks::<3>()
                    .0
                {
                    let p: Vec<V3> = triangle
                        .iter()
                        .map(|&i| parsed.positions[3 * i..3 * i + 3].try_into().unwrap())
                        .collect();
                    let normal = geom::cross(geom::sub(p[1], p[0]), geom::sub(p[2], p[0]));
                    if kind == "sphere" {
                        assert!(geom::dot(normal, geom::add(geom::add(p[0], p[1]), p[2])) > 0.0);
                    } else if kind == "cylinder" {
                        let centre = geom::add(geom::add(p[0], p[1]), p[2]);
                        assert!(normal[0] * centre[0] + normal[1] * centre[1] > 0.0);
                    } else if kind == "torus" {
                        let centre = geom::scale(geom::add(geom::add(p[0], p[1]), p[2]), 1.0 / 3.0);
                        let rho = centre[0].hypot(centre[1]);
                        let outward = [
                            centre[0] * (1.0 - 40.0 / rho),
                            centre[1] * (1.0 - 40.0 / rho),
                            centre[2],
                        ];
                        assert!(geom::dot(normal, outward) > 0.0);
                    }
                    area += 0.5 * geom::norm(normal);
                    for i in 0..=10 {
                        for j in 0..=10 - i {
                            let w = [i as f64 / 10.0, j as f64 / 10.0, (10 - i - j) as f64 / 10.0];
                            let q = geom::add(
                                geom::add(geom::scale(p[0], w[0]), geom::scale(p[1], w[1])),
                                geom::scale(p[2], w[2]),
                            );
                            let radial = match kind {
                                "sphere" => geom::norm(q),
                                "torus" => (q[0].hypot(q[1]) - 40.0).hypot(q[2]),
                                _ => q[0].hypot(q[1]),
                            };
                            worst = worst.max((radius - radial).abs());
                        }
                    }
                }
            }
            if kind == "sphere" {
                let exact = 4.0 * std::f64::consts::PI * radius * radius;
                assert!(
                    (area - exact).abs() / exact < 0.01,
                    "whole sphere area: {area} vs {exact}"
                );
            }
            if kind == "cylinder" {
                let exact = 2.0 * std::f64::consts::PI * radius * 40.0;
                assert!(
                    (area - exact).abs() / exact < 0.01,
                    "complete cylinder area {area} vs {exact}"
                );
            }
            if kind == "torus" {
                let exact = 4.0 * std::f64::consts::PI.powi(2) * 40.0 * radius;
                assert!(
                    (area - exact).abs() / exact < 0.01,
                    "whole torus area {area} vs {exact}"
                );
            }
            let reported = value["achieved_deviation_mm"].as_f64().unwrap();
            assert!(worst > 0.0 && worst <= limit, "{name}: {worst} > {limit}");
            // The independent lattice and production quadrature sample different
            // points, and the reported maximum also includes planar cap trim sag.
            // These fixtures must not report less than the dense curved reference.
            assert!(
                reported >= worst - 1e-10,
                "{name}: reported {reported} < dense {worst}"
            );
            // Both maxima independently have to meet the requested bound.
            assert!(
                reported > 0.0 && reported <= limit,
                "{name}: reported {reported} > {limit}"
            );
            println!(
                "{name}: requested {limit}, reported {reported}, dense {worst}, {} bytes, {} triangles",
                value.to_string().len(),
                parsed.indices.len() / 3
            );
            assert_ne!(reported, limit, "must not echo the requested bound");
        }
        assert_eq!(
            specify_pmi::api::mesh_with_max_deviation(&loaded, None)
                .unwrap()
                .to_string(),
            mesh::mesh(&loaded).to_string(),
        );
    }
}

#[test]
fn requested_deviation_refuses_invalid_values_and_unresolved_faces() {
    let mut loaded = load("mesh_cylinder.step");
    for limit in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let reason = mesh::mesh_with_max_deviation(&loaded, limit).unwrap_err();
        assert!(reason.contains("positive finite"), "{reason}");
    }
    // Below the output rounding floor the request is refused before any meshing; 1e-9 on the
    // torus used to spend minutes in boundary sampling.
    let torus = load("mesh_torus.step");
    for limit in [1e-12, 1e-9, 1e-7, 0.000_999] {
        let start = std::time::Instant::now();
        let reason = mesh::mesh_with_max_deviation(&torus, limit).unwrap_err();
        assert!(reason.contains("below the minimum 0.001 mm"), "{reason}");
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
    }
    let cap = loaded
        .part
        .faces
        .iter()
        .find(|f| matches!(f.surface, haecceity::geom::Surface::Plane { .. }))
        .unwrap();
    loaded.unresolved_edges.push(cap.loops[0].edges[0].0);
    let reason = mesh::mesh_with_max_deviation(&loaded, 0.1).unwrap_err();
    assert!(
        reason.contains("boundary edge") && reason.contains("curve did not resolve"),
        "{reason}"
    );
    loaded.unresolved_edges.clear();
    loaded.unresolved_faces.push(0);
    let reason = mesh::mesh_with_max_deviation(&loaded, 0.1).unwrap_err();
    assert!(
        reason.contains("face 0") && reason.contains("surface did not resolve"),
        "{reason}"
    );
}

#[test]
fn reversed_whole_sphere_cavity_has_outward_winding_and_complete_area() {
    let loaded = load("mesh_spherical_cavity.step");
    let value = mesh::mesh_with_max_deviation(&loaded, 0.01).unwrap();
    let parsed = Mesh::new(&value);
    let mut spheres = 0;
    let mut area = 0.0;
    for (face, &(start, count)) in parsed.faces.iter().enumerate() {
        if !matches!(
            loaded.part.faces[face].surface,
            haecceity::geom::Surface::Sphere { .. }
        ) {
            continue;
        }
        spheres += 1;
        assert!(
            loaded.part.faces[face].reversed,
            "must exercise the reversed swap"
        );
        for triangle in parsed.indices[3 * start..3 * (start + count)]
            .as_chunks::<3>()
            .0
        {
            let p = triangle.map(|i| parsed.positions[3 * i..3 * i + 3].try_into().unwrap());
            let normal = geom::cross(geom::sub(p[1], p[0]), geom::sub(p[2], p[0]));
            assert!(
                geom::dot(normal, geom::add(geom::add(p[0], p[1]), p[2])) < 0.0,
                "cavity normals must point into the spherical void"
            );
            area += 0.5 * geom::norm(normal);
        }
    }
    assert_eq!(spheres, 1);
    let exact = 4.0 * std::f64::consts::PI * 60.0 * 60.0;
    assert!(
        (area - exact).abs() / exact < 0.01,
        "cavity area {area} vs {exact}"
    );
}

#[test]
fn planar_trim_chords_contribute_to_achieved_deviation() {
    let loaded = load("mesh_cylinder.step");
    let caps = mesh::mesh_with(&loaded, |face, deflection| {
        if matches!(
            loaded.part.faces[face].surface,
            haecceity::geom::Surface::Plane { .. }
        ) {
            mesh::face_mesh(&loaded, face, deflection)
        } else {
            Err("caps only".into())
        }
    });
    // The caps' surface distance is exactly zero. Their boundary polygon still sags
    // inside the true R50 rim, and must contribute to the achieved global value.
    let parsed = Mesh::new(&caps);
    let mut cap_sag = 0.0_f64;
    for &(start, count) in &parsed.faces {
        let mut edges = std::collections::BTreeMap::new();
        for &[a, b, c] in parsed.indices[3 * start..3 * (start + count)]
            .as_chunks::<3>()
            .0
        {
            for (i, j) in [(a, b), (b, c), (c, a)] {
                *edges.entry((i.min(j), i.max(j))).or_insert(0) += 1;
            }
        }
        for ((i, j), count) in edges {
            if count != 1 {
                continue;
            }
            let x = (parsed.positions[3 * i] + parsed.positions[3 * j]) * 0.5;
            let y = (parsed.positions[3 * i + 1] + parsed.positions[3 * j + 1]) * 0.5;
            cap_sag = cap_sag.max(50.0 - x.hypot(y));
        }
    }
    let value = mesh::mesh_with_max_deviation(&loaded, 1.0).unwrap();
    assert!(cap_sag > 0.01);
    assert!(value["achieved_deviation_mm"].as_f64().unwrap() >= cap_sag - 1e-10);
}

#[test]
fn trim_measurement_distinguishes_cap_and_cone_parameter_cuts() {
    let cap = load("mesh_spherical_cap.step");
    let ctc = part::load(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/nist/nist_ctc_01_asme1_ap242.stp.gz"),
        None,
    )
    .unwrap();
    for loaded in [&cap, &ctc] {
        for limit in [0.1, 0.05] {
            let value = mesh::mesh_with_max_deviation(loaded, limit).unwrap();
            assert!(value["missing"].as_array().unwrap().is_empty());
            assert!(value["achieved_deviation_mm"].as_f64().unwrap() <= limit);
        }
    }
}

/// Regression for the toroidal patch whose worst point the fixed sample lattice missed.
/// Use an independent analytic distance and 66 lattice points per output triangle.
///
/// Ignored on Quiddity 0.6.0: the mesher now follows the STEP-selected boundary (quiddity #349,
/// so face 78 no longer disagrees with `face_moments`), but face 109 cannot be meshed to 0.1 mm
/// (best 0.0999 mm, "triangulator did not converge"), so the call returns an error before the
/// torus check runs. Re-enable when quiddity meshes cgb207 at 0.1 mm.
#[test]
#[ignore = "quiddity 0.6.0 cannot mesh cgb207 face 109 within 0.1 mm"]
fn cgb207_torus_dense_deviation() {
    let Some(root) = common::corpus_dir() else {
        return;
    };
    let loaded = part::load(&root.join("cadgenbench_inputs/cgb207.step"), None).unwrap();
    let value = mesh::mesh_with_max_deviation(&loaded, 0.1).unwrap();
    let parsed = Mesh::new(&value);
    let haecceity::geom::Surface::Torus {
        frame,
        major,
        minor,
    } = &loaded.part.faces[128].surface
    else {
        panic!("cgb207 face 128 must remain a torus");
    };
    let (_, count) = parsed.faces[128];
    assert!(count > 0);
    let (mut dense, mut dense_all) = (0.0_f64, 0.0_f64);
    let mut max_face = 0;
    for (face, &(start, count)) in parsed.faces.iter().enumerate() {
        let surface = &loaded.part.faces[face].surface;
        for triangle in parsed.indices[3 * start..3 * (start + count)]
            .as_chunks::<3>()
            .0
        {
            let corners = triangle.map(|i| parsed.positions[3 * i..3 * i + 3].try_into().unwrap());
            for i in 0..=10 {
                for j in 0..=10 - i {
                    let q = geom::add(
                        geom::add(
                            geom::scale(corners[0], i as f64 / 10.0),
                            geom::scale(corners[1], j as f64 / 10.0),
                        ),
                        geom::scale(corners[2], (10 - i - j) as f64 / 10.0),
                    );
                    let (u, v) = surface.parameters(q, None).unwrap();
                    let mut off = geom::dist(q, surface.value(u, v));
                    // At a collapsed B-spline pole the default seed can stop at
                    // the pole. Independent interior seeds seek the closer branch.
                    if off > 0.095
                        && let haecceity::geom::Surface::Freeform { surface: nurbs, .. } = surface
                    {
                        let (u0, u1, v0, v1) = nurbs.domain();
                        for a in [0.1, 0.5, 0.9] {
                            for b in [0.1, 0.5, 0.9] {
                                if let Some((u, v)) = surface
                                    .parameters(q, Some((u0 + a * (u1 - u0), v0 + b * (v1 - v0))))
                                {
                                    off = off.min(geom::dist(q, surface.value(u, v)));
                                }
                            }
                        }
                    }
                    if off > dense_all {
                        dense_all = off;
                        max_face = face;
                    }
                    if face == 128 {
                        let q = frame.to_local(q);
                        dense = dense.max(((q[0].hypot(q[1]) - major).hypot(q[2]) - minor).abs());
                    }
                }
            }
        }
    }
    let reported = value["achieved_deviation_mm"].as_f64().unwrap();
    println!(
        "cgb207: reported {reported} mm; dense all faces {dense_all} mm; face 128 dense {dense} mm ({count} triangles); whole max at face {max_face}: {:?}",
        std::mem::discriminant(&loaded.part.faces[max_face].surface)
    );
    assert!(dense > 0.0 && dense <= 0.095, "dense {dense}");
    assert!(
        reported >= dense_all && reported <= 0.1,
        "reported {reported}, dense {dense_all}"
    );
}

/// Full real-part tolerance audit. Explicit opt-in keeps the normal mesh binary
/// quick; CI/maintainers can require the corpus with QUIDDITY_CORPUS_REQUIRED=1.
#[test]
#[ignore = "full corpus survey: cargo test --release --test mesh corpus_requested_deviation -- --ignored --nocapture"]
fn corpus_requested_deviation() {
    let root =
        common::corpus_dir().expect("set QUIDDITY_CORPUS to run the full mesh tolerance survey");
    fn visit(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                visit(&path, out);
            } else {
                let name = path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_ascii_lowercase();
                if [".step", ".stp", ".step.gz", ".stp.gz"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
                {
                    out.push(path);
                }
            }
        }
    }
    let mut paths = Vec::new();
    visit(&root, &mut paths);
    paths.sort();
    assert!(!paths.is_empty(), "the corpus has no STEP files");
    // Only independently investigated blockers that cannot be fixed in scope may be added here:
    // (relative path, part, face, exact diagnostic reason). Entries must be seen.
    const REMAINING: &[(&str, usize, usize, &str)] = &[
        // A band about 0.075 mm wide (0.475 mm2 inside 12.6 mm of boundary): deviation is met
        // (0.009 mm) but each mesh's area is 2.4-12% over the exact area, so the 1% coverage
        // check rejects it until a finer target's boundary crosses itself. The part also has
        // default-missing face 483, so it refuses at 0.1 mm either way.
        (
            "cadgenbench_inputs/cgb242.step.gz",
            0,
            430,
            "its boundary crosses itself in parameter space",
        ),
    ];
    let mut seen = std::collections::BTreeSet::new();
    let (mut parts, mut passed, mut missing, mut exceptions) = (0, 0, 0, 0);
    let mut unexpected = Vec::new();
    for path in &paths {
        let relative = path.strip_prefix(&root).unwrap().to_string_lossy();
        for loaded in part::load_all(path).unwrap() {
            parts += 1;
            println!("checking {relative} part {}", loaded.binding.part);
            let default = mesh::mesh(&loaded);
            let absent = usizes(&default["missing"]);
            match mesh::mesh_with_max_deviation(&loaded, 0.1) {
                Ok(value) => {
                    let achieved = value["achieved_deviation_mm"].as_f64().unwrap();
                    assert!(
                        achieved.is_finite() && achieved <= 0.1,
                        "{relative}: {achieved}"
                    );
                    assert!(value["missing"].as_array().unwrap().is_empty());
                    passed += 1;
                    println!(
                        "{relative} part {}: achieved {achieved} mm",
                        loaded.binding.part
                    );
                }
                Err(reason) => {
                    let face = reason
                        .strip_prefix("face ")
                        .and_then(|s| s.split(':').next())
                        .and_then(|s| s.parse::<usize>().ok());
                    println!(
                        "{relative} part {}: REFUSED default missing={absent:?}: {reason}",
                        loaded.binding.part
                    );
                    if face.is_some_and(|f| absent.contains(&f)) {
                        assert!(
                            reason.contains("does not triangulate at any supported tolerance"),
                            "{reason}"
                        );
                        missing += 1;
                    } else if let Some(&(file, part, face, why)) =
                        REMAINING.iter().find(|&&(file, part, f, _)| {
                            file == relative && part == loaded.binding.part && Some(f) == face
                        })
                    {
                        assert!(reason.contains(why), "{relative}: {reason}");
                        seen.insert((file, part, face));
                        exceptions += 1;
                    } else {
                        unexpected.push(format!(
                            "{relative} part {} default missing={absent:?}: {reason}",
                            loaded.binding.part
                        ));
                    }
                }
            }
        }
    }
    for &(file, part, face, _) in REMAINING {
        assert!(
            seen.contains(&(file, part, face)),
            "stale tolerance refusal: {file} part {part} face {face}"
        );
    }
    println!(
        "survey: {} files, {parts} parts, {passed} met 0.1 mm, {missing} default-missing refusals, {exceptions} documented exceptions, {} unexpected refusals",
        paths.len(),
        unexpected.len()
    );
    assert!(
        unexpected.is_empty(),
        "unexpected tolerance refusals:\n{}",
        unexpected.join("\n")
    );
}
