//! A triangle mesh of the part whose faces carry specify-core's face indices (port of
//! `mesh.py`).
//!
//! A picker shows the part and reports which face was clicked. It must report the index the
//! analysis, questions and intent use, so the mesh is made here, from the same loaded part and
//! face numbering, rather than by a viewer re-reading the STEP file and numbering faces its own
//! way. The mesh carries the analysis binding, so a mesh and an analysis of different files
//! cannot be paired.
//!
//! Triangles are stored face by face: face `i` owns triangles `faces[i][0] .. faces[i][0] +
//! faces[i][1] - 1`, so a hit triangle maps to its face by a search over the starts. Vertices
//! are not shared between faces, which keeps each face's shading and highlight its own. A face
//! that does not triangulate has an empty range and is listed in `missing`, so a picker can say
//! so rather than show a hole.
//!
//! Coordinates are the part's own, the frame the analysis describes; for a part stored inside
//! an assembly that is not necessarily where a CAD viewer places it.
//!
//! What differs from Python: the triangles come from haecceity's mesher (`Part::mesh`, in place
//! of OpenCascade's `BRepMesh`), so they are not Python's triangles
//! (the format promises faces, not a particular triangulation). The box is the exact geometry's
//! (haecceity's `Part::bounds`), where OpenCascade's `BRepBndLib` box may be loose. Meshing
//! reads the part and changes nothing, so it is independent of what ran before (Python meshes a
//! copy for that reason).

use std::collections::BTreeMap;

use haecceity::geom::{self, V3};
use serde_json::{Value, json};

use crate::part::LoadedPart;
use crate::pyfmt::round_half_even;

/// A wire format readers check for: its name stays as first published.
pub const MESH_FORMAT: &str = "pmi-assist-mesh";
pub const MESH_VERSION: u32 = 2;

/// Chordal deflection as a share of the part's diagonal: fine enough that small holes are
/// round, coarse enough that a 300-face part stays a few megabytes.
pub const DEFLECTION: f64 = 0.001;
/// Angular deflection, radians.
pub const ANGULAR_DEFLECTION: f64 = 0.3;

/// Coordinates are written to this many decimals of the model unit (mm).
pub const DECIMALS: i32 = 4;

/// The diagonal of the part's exact bounding box, or 1.0 for a part with no extent (Python's
/// `lo.Distance(hi) or 1.0`). Anchors scale their reach by it too.
pub fn diagonal(loaded: &LoadedPart) -> f64 {
    let d = loaded.part.bounds().diagonal();
    if d > 0.0 && d.is_finite() { d } else { 1.0 }
}

/// The chordal deflection the mesh is made to (mm).
pub fn deflection(loaded: &LoadedPart) -> f64 {
    diagonal(loaded) * DEFLECTION
}

/// One face's triangles, wound outward (haecceity's `FaceMesh` without its edge labels, as a
/// plain value a test can build).
#[derive(Clone, Debug, PartialEq)]
pub struct FaceMesh {
    /// Vertices on the exact surface.
    pub points: Vec<V3>,
    /// Each vertex's surface parameters (a vertex the face meets twice, on a seam or a cut,
    /// carries one side's).
    pub uv: Vec<(f64, f64)>,
    /// Vertex indices, counter-clockwise seen from outside the solid.
    pub triangles: Vec<[usize; 3]>,
    /// Whether refinement met the deflections everywhere.
    pub converged: bool,
    /// Triangles left out because they faced against the surface, and their total area.
    pub folded_dropped: (usize, f64),
}

impl FaceMesh {
    /// The triangle's area in space.
    pub fn triangle_area(&self, t: usize) -> f64 {
        // Triangles index into points by construction (haecceity's mesher, or a test's mesh).
        let [a, b, c] = self.triangles[t].map(|i| self.points[i]);
        0.5 * geom::norm(geom::cross(geom::sub(b, a), geom::sub(c, a)))
    }

    /// The total area of the triangles.
    pub fn area(&self) -> f64 {
        (0..self.triangles.len())
            .map(|t| self.triangle_area(t))
            .sum()
    }
}

impl From<haecceity::mesh::FaceMesh> for FaceMesh {
    fn from(k: haecceity::mesh::FaceMesh) -> Self {
        FaceMesh {
            points: k.points,
            uv: k.uv,
            triangles: k.triangles,
            converged: k.converged,
            folded_dropped: k.folded_dropped,
        }
    }
}

/// Whether face `face`'s surface did not resolve (also for a part a caller rebuilt,
/// `LoadedPart::rebuilt`, whose `Part` no longer lists it).
fn unresolved(loaded: &LoadedPart, face: usize) -> bool {
    loaded.unresolved_faces.contains(&face) || loaded.part.unresolved_faces().contains(&face)
}

/// Face `face` triangulated to the mesh's deflections, or why it cannot be. A face whose
/// surface haecceity could not resolve is refused here, also for a part a caller rebuilt
/// (`LoadedPart::rebuilt`, whose `Part` no longer lists it).
pub fn face_mesh(loaded: &LoadedPart, face: usize, deflection: f64) -> Result<FaceMesh, String> {
    if unresolved(loaded, face) {
        return Err("its surface did not resolve".into());
    }
    loaded
        .part
        .triangulate(face, deflection, ANGULAR_DEFLECTION)
        .map(FaceMesh::from)
        .map_err(|why| why.to_string())
}

/// The part as JSON-safe triangles, face-ranged by specify-pmi face index: the
/// `pmi-assist-mesh` version 2 format.
/// Faces are meshed together (haecceity's `Part::mesh`), so neighbours share their edges' points.
pub fn mesh(loaded: &LoadedPart) -> Value {
    let all = loaded.part.mesh(deflection(loaded), ANGULAR_DEFLECTION);
    mesh_with(loaded, |face, _| {
        if unresolved(loaded, face) {
            return Err("its surface did not resolve".into());
        }
        match all.get(face) {
            Some(Ok(m)) => Ok(m.clone().into()),
            Some(Err(why)) => Err(why.to_string()),
            None => Err(format!("no face {face} in the part")),
        }
    })
}

/// A sampled, measured mesh in mm. The default picker path is deliberately separate.
pub fn mesh_with_max_deviation(
    loaded: &LoadedPart,
    max_deviation_mm: f64,
) -> Result<Value, String> {
    validate_max_deviation(max_deviation_mm)?;
    let diagonal = diagonal(loaded);
    let initial = (diagonal * DEFLECTION).min(max_deviation_mm);
    let mut meshes = Vec::with_capacity(loaded.binding.face_count);
    let mut achieved = 0.0_f64;
    for face in 0..loaded.binding.face_count {
        let verified = (|| {
            let check = FaceCheck::new(loaded, face)?;
            refine_measured(initial, max_deviation_mm, check.margin(), |target| {
                let k = loaded
                    .part
                    .triangulate_for_deviation(face, target, ANGULAR_DEFLECTION)
                    .map_err(|e| e.to_string())?;
                let measured = check.measure(&k)?;
                Ok((FaceMesh::from(k), measured))
            })
        })()
        .map_err(|why| refusal(loaded, face, why))?;
        achieved = achieved.max(verified.1);
        meshes.push(verified.0);
    }
    let mut result = mesh_with_deflection(loaded, initial, |face, _| Ok(meshes[face].clone()));
    result["max_deviation_mm"] = json!(max_deviation_mm);
    result["achieved_deviation_mm"] = json!(achieved);
    Ok(result)
}

// This extra work is only done when verification has actually refused a mesh.
fn refusal(loaded: &LoadedPart, face: usize, why: String) -> String {
    let missing = match face_mesh(loaded, face, deflection(loaded)) {
        Ok(m) if !m.triangles.is_empty() => return format!("face {face}: {why}"),
        Ok(_) => "no triangles".into(),
        Err(e) => e,
    };
    format!(
        "face {face}: {why}; it does not triangulate at any supported tolerance (default mesh lists it as missing: {missing})"
    )
}

#[derive(Clone, Copy)]
struct Measured {
    deviation: f64,
    area_error: f64,
}
const AREA_TOLERANCE: f64 = 0.01;

fn refine_measured(
    initial: f64,
    limit: f64,
    margin: f64,
    mut attempt: impl FnMut(f64) -> Result<(FaceMesh, Measured), String>,
) -> Result<(FaceMesh, f64), String> {
    let (mut target, mut best, mut attempts) = (initial, f64::INFINITY, 0);
    let mut stopped = String::new();
    for round in 0..8 {
        attempts += 1;
        let (mesh, measured) = match attempt(target) {
            Ok(v) => v,
            Err(e) => {
                stopped = e;
                break;
            }
        };
        best = best.min(measured.deviation);
        if measured.area_error <= AREA_TOLERANCE && measured.deviation <= margin * limit {
            return Ok((mesh, measured.deviation));
        }
        stopped = format!(
            "area error {:.6}% (maximum {}%); deviation verification bound {} mm",
            100.0 * measured.area_error,
            100.0 * AREA_TOLERANCE,
            margin * limit
        );
        if !mesh.converged {
            stopped.push_str("; triangulator did not converge (vertex or round refinement limit)");
            break;
        }
        if round == 7 {
            stopped.push_str("; 8-attempt refinement limit");
            break;
        }
        target *= if measured.area_error > AREA_TOLERANCE {
            0.1
        } else {
            0.5
        };
    }
    let best = if best.is_finite() {
        format!("best measured {best} mm")
    } else {
        "no measurable attempt".into()
    };
    Err(format!(
        "cannot meet max_deviation_mm {limit} mm after {attempts} attempt(s) ({best}; {stopped})"
    ))
}

/// Mesh coordinates are written to 0.0001 mm, so a finer request cannot be met; the floor is ten
/// times that step, which also keeps the triangulators' boundary sampling bounded.
pub const MIN_MAX_DEVIATION_MM: f64 = 10.0 * OUTPUT_STEP_MM;
const OUTPUT_STEP_MM: f64 = 0.0001;

pub fn validate_max_deviation(max_deviation_mm: f64) -> Result<(), String> {
    if !(max_deviation_mm.is_finite() && max_deviation_mm > 0.0) {
        Err("max_deviation_mm must be a positive finite number in mm".into())
    } else if max_deviation_mm < MIN_MAX_DEVIATION_MM {
        Err(format!(
            "max_deviation_mm {max_deviation_mm} mm is below the minimum {MIN_MAX_DEVIATION_MM} mm (mesh coordinates are written to 0.0001 mm)"
        ))
    } else {
        Ok(())
    }
}

/// What a requested deviation is verified against for one face: its exact area (the mesh must
/// cover it) and haecceity's measure of the mesh's deviation (`Part::mesh_deviation`).
struct FaceCheck<'a> {
    loaded: &'a LoadedPart,
    face: usize,
    area: f64,
}

impl<'a> FaceCheck<'a> {
    fn new(loaded: &'a LoadedPart, face: usize) -> Result<Self, String> {
        if unresolved(loaded, face) {
            return Err("its surface did not resolve".into());
        }
        let part = &loaded.part;
        // A part a caller rebuilt lists unresolved curves only here, not in its `Part`.
        if let Some(edge) = part.faces[face]
            .loops
            .iter()
            .flat_map(|lp| &lp.edges)
            .map(|&(e, _)| e)
            .find(|e| loaded.unresolved_edges.contains(e))
        {
            return Err(format!("boundary edge {edge}: its curve did not resolve"));
        }
        let area = part
            .face_moments(face)
            .map(|m| m.area)
            .filter(|a| a.is_finite() && *a > 0.0)
            .ok_or("no positive exact face area for coverage verification")?;
        Ok(Self { loaded, face, area })
    }
    fn margin(&self) -> f64 {
        if matches!(
            self.loaded.part.faces[self.face].surface,
            geom::Surface::Sphere { .. }
                | geom::Surface::Torus { .. }
                | geom::Surface::Freeform { .. }
        ) {
            0.95
        } else {
            1.0
        }
    }
    /// The mesh as it will be written (its points rounded to [`DECIMALS`]) against the face:
    /// haecceity's deviation, with the mesh's edge labels so a rounded point does not turn a
    /// physical side into a periodic cut, and the area it misses or adds.
    fn measure(&self, mesh: &haecceity::mesh::FaceMesh) -> Result<Measured, String> {
        let mut rounded = mesh.clone();
        for p in &mut rounded.points {
            *p = point(*p);
        }
        let deviation = self
            .loaded
            .part
            .mesh_deviation(self.face, &rounded)
            .map_err(|why| why.to_string())?
            .max();
        let mut sides = BTreeMap::new();
        for t in &rounded.triangles {
            for (i, j) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *sides.entry((i.min(j), i.max(j))).or_insert(0_usize) += 1;
            }
        }
        let boundary: f64 = sides
            .into_iter()
            .filter(|&(_, count)| count == 1)
            .map(|((a, b), _)| geom::dist(rounded.points[a], rounded.points[b]))
            .sum();
        // Rounding vertices to the output step can move the area by about the boundary
        // length times that step; a sliver face is all rounding.
        let rounding = boundary * OUTPUT_STEP_MM;
        Ok(Measured {
            deviation,
            area_error: ((rounded.area() - self.area).abs() - rounding).max(0.0) / self.area,
        })
    }
}

/// [`mesh`] with the face triangulation supplied, so a test can make a face fail.
pub fn mesh_with(
    loaded: &LoadedPart,
    triangulate: impl FnMut(usize, f64) -> Result<FaceMesh, String>,
) -> Value {
    mesh_with_deflection(loaded, deflection(loaded), triangulate)
}

fn mesh_with_deflection(
    loaded: &LoadedPart,
    deflection: f64,
    mut triangulate: impl FnMut(usize, f64) -> Result<FaceMesh, String>,
) -> Value {
    let bounds = loaded.part.bounds();

    let mut positions: Vec<f64> = Vec::new();
    let mut indices: Vec<usize> = Vec::new();
    let mut ranges: Vec<[usize; 2]> = Vec::new();
    let mut missing: Vec<usize> = Vec::new();
    for face in 0..loaded.binding.face_count {
        let start = indices.len() / 3;
        let triangles = match triangulate(face, deflection) {
            Ok(m) if !m.triangles.is_empty() => m,
            _ => {
                ranges.push([start, 0]);
                missing.push(face);
                continue;
            }
        };
        let base = positions.len() / 3;
        for &p in &triangles.points {
            positions.extend(point(p));
        }
        for t in &triangles.triangles {
            indices.extend(t.iter().map(|&k| base + k));
        }
        ranges.push([start, indices.len() / 3 - start]);
    }

    json!({
        "format": MESH_FORMAT,
        "version": MESH_VERSION,
        "binding": loaded.binding,
        "bbox": [point(bounds.min), point(bounds.max)],
        "positions": positions,
        "indices": indices,
        "faces": ranges,
        "missing": missing,
        "edges": edges(loaded, deflection),
    })
}

/// A point rounded to [`DECIMALS`], as Python's `round`.
fn point(p: V3) -> [f64; 3] {
    p.map(|x| round_half_even(x, DECIMALS))
}

/// The boundaries between faces as flat polylines, each edge's samples thinned to the
/// deflection (Python samples the exact curve with `GCPnts_QuasiUniformDeflection`, chordal
/// deflection only). A seam (an edge a face uses twice, where a cylinder closes on itself) is no
/// boundary, and drawing it would make a bore look like two faces. A degenerate edge (no length)
/// and an edge whose curve did not resolve (only its chord is known) are left out.
pub fn edges(loaded: &LoadedPart, deflection: f64) -> Vec<Vec<f64>> {
    let part = &loaded.part;
    let mut out = Vec::new();
    for (e, edge) in part.edges.iter().enumerate() {
        if loaded.unresolved_edges.contains(&e) || part.unresolved_edges().contains(&e) {
            continue;
        }
        if is_seam(loaded, e) {
            continue;
        }
        let length: f64 = edge
            .samples
            .windows(2)
            // windows(2) yields exactly two samples.
            .map(|w| geom::dist(w[0], w[1]))
            .sum();
        if edge.samples.len() < 2 || length <= 1e-9 * deflection {
            continue;
        }
        let mut kept = Vec::new();
        haecceity::cloud::thin_chordal(&edge.samples, deflection, &mut kept);
        out.push(kept.into_iter().flat_map(point).collect());
    }
    out
}

/// Whether edge `e` is a seam: some face's loops use it twice (OpenCascade's
/// `BRep_Tool::IsClosed(edge, face)`).
fn is_seam(loaded: &LoadedPart, e: usize) -> bool {
    let part = &loaded.part;
    // e enumerates part.edges; the kernel builds one adjacency entry per edge.
    part.edge_faces()[e].iter().any(|&f| {
        // The kernel constructs edge_faces from validated topology face indices.
        part.faces[f]
            .loops
            .iter()
            .flat_map(|l| &l.edges)
            .filter(|&&(edge, _)| edge == e)
            .count()
            >= 2
    })
}

#[cfg(test)]
mod tolerance_tests {
    use super::*;

    #[test]
    fn refinement_refuses_with_best_attempt_after_limit() {
        let mut targets = Vec::new();
        let reason = refine_measured(1.0, 0.1, 1.0, |target| {
            targets.push(target);
            let mesh = FaceMesh {
                points: vec![],
                uv: vec![],
                triangles: vec![],
                converged: true,
                folded_dropped: (0, 0.0),
            };
            Ok((
                mesh,
                Measured {
                    deviation: 0.2 + target,
                    area_error: 0.0,
                },
            ))
        })
        .unwrap_err();
        assert_eq!(targets.len(), 8);
        assert!(reason.contains("after 8 attempt(s)"), "{reason}");
        assert!(reason.contains("refinement limit"), "{reason}");
        assert!(
            reason.contains(&format!("best measured {} mm", 0.2 + targets[7])),
            "{reason}"
        );
    }

    fn verified_face(
        loaded: &LoadedPart,
        face: usize,
        initial: f64,
        limit: f64,
        mut triangulate: impl FnMut(f64) -> Result<haecceity::mesh::FaceMesh, String>,
    ) -> Result<(FaceMesh, f64), String> {
        let check = FaceCheck::new(loaded, face)?;
        refine_measured(initial, limit, check.margin(), |target| {
            let mesh = triangulate(target)?;
            let measured = check.measure(&mesh)?;
            Ok((FaceMesh::from(mesh), measured))
        })
    }

    fn sphere() -> LoadedPart {
        crate::part::load_bytes(
            "sphere.step",
            include_bytes!("../tests/fixtures/parts/mesh_sphere.step").to_vec(),
        )
        .unwrap()
    }

    /// One unlabelled triangle `offset` inside the sphere's surface (haecceity's mesh has no
    /// public constructor: a real one is reshaped).
    fn offset_mesh(offset: f64, converged: bool) -> haecceity::mesh::FaceMesh {
        let mut mesh = sphere()
            .part
            .triangulate_for_deviation(0, 1.0, ANGULAR_DEFLECTION)
            .unwrap();
        mesh.points = vec![
            [60.0 - offset, 0.0, 0.0],
            [60.0 - offset, 0.01, 0.0],
            [60.0 - offset, 0.0, 0.01],
        ];
        mesh.uv = vec![(0.0, 0.0); 3];
        mesh.triangles = vec![[0, 1, 2]];
        mesh.boundary = vec![None; 3];
        mesh.converged = converged;
        mesh.folded_dropped = (0, 0.0);
        mesh
    }

    #[test]
    fn coverage_rejects_a_surface_correct_half_sphere() {
        let loaded = sphere();
        let mut mesh = loaded
            .part
            .triangulate_for_deviation(0, 0.1, ANGULAR_DEFLECTION)
            .unwrap();
        mesh.triangles.truncate(mesh.triangles.len() / 2);
        let measured = FaceCheck::new(&loaded, 0).unwrap().measure(&mesh).unwrap();
        assert!(measured.deviation < 0.1);
        assert!(measured.area_error > 0.4);
        let reason = verified_face(&loaded, 0, 0.1, 0.1, |_| Ok(mesh.clone())).unwrap_err();
        assert!(reason.contains("area error"), "{reason}");
    }

    #[test]
    fn exhausted_triangulation_stops_after_one_attempt() {
        let mut calls = 0;
        let error = verified_face(&sphere(), 0, 0.1, 0.1, |_| {
            calls += 1;
            Ok(offset_mesh(1.0, false))
        })
        .unwrap_err();
        assert_eq!(calls, 1);
        assert!(error.contains("best measured 1 mm"), "{error}");
        assert!(error.contains("did not converge"), "{error}");
    }

    #[test]
    fn refusal_keeps_best_measurement_when_later_mesh_worsens_or_fails() {
        for later_error in [false, true] {
            let mut calls = 0;
            let error = verified_face(&sphere(), 0, 0.1, 0.1, |_| {
                calls += 1;
                if calls == 1 {
                    Ok(offset_mesh(1.0, true))
                } else if later_error {
                    Err("vertex refinement limit".into())
                } else {
                    Ok(offset_mesh(2.0, false))
                }
            })
            .unwrap_err();
            assert_eq!(calls, 2);
            assert!(error.contains("best measured 1 mm"), "{error}");
        }
    }
}
