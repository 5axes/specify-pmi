//! The ends of a written depth (or any location) dimension, read back from the PMI: the faces a
//! feature names, and each end's station checked against the real hole it measures.

use std::collections::BTreeSet;

use haecceity::pmi;
use quiddity::dimensioning::{Input, Required};

pub fn faces(p: &pmi::PartPmi, id: pmi::FeatureId) -> BTreeSet<usize> {
    match &p.features[id.0] {
        pmi::Feature::Items(items) => items
            .iter()
            .filter_map(|a| match a {
                pmi::Anchor::Face(f) => Some(f.0),
                _ => None,
            })
            .collect(),
        pmi::Feature::Group { members, .. } => {
            members.iter().flat_map(|id| faces(p, *id)).collect()
        }
        pmi::Feature::Derived { from, .. } => from.iter().flat_map(|id| faces(p, *id)).collect(),
        _ => panic!("unrecognised variant"),
    }
}
pub struct DepthEnd {
    pub at: [f64; 3],
    pub normal: [f64; 3],
    pub faces: BTreeSet<usize>,
    pub edges: BTreeSet<usize>,
    pub plane: bool,
}
pub fn depth_ends(p: &pmi::PartPmi, part: &haecceity::Part, id: pmi::FeatureId) -> Vec<DepthEnd> {
    use haecceity::geom::{Curve, Surface};
    match &p.features[id.0] {
        pmi::Feature::Items(items) => {
            assert!(!items.is_empty(), "empty depth endpoint");
            items
                .iter()
                .map(|a| match a {
                    pmi::Anchor::Face(f) => {
                        let Surface::Plane { frame } = &part.faces[f.0].surface else {
                            panic!("depth face must be planar");
                        };
                        DepthEnd {
                            at: frame.origin,
                            normal: frame.z,
                            faces: BTreeSet::from([f.0]),
                            edges: BTreeSet::new(),
                            plane: true,
                        }
                    }
                    pmi::Anchor::Edge(e) => {
                        let Curve::Circle { frame, radius } = &part.edges[e.0].curve else {
                            panic!("depth edge must establish a circular centre");
                        };
                        assert!(*radius > 0.);
                        assert!(part.faces.iter().any(|f| {
                            f.loops
                                .iter()
                                .flat_map(|l| &l.edges)
                                .any(|(i, _)| *i == e.0)
                        }));
                        DepthEnd {
                            at: frame.origin,
                            normal: frame.z,
                            faces: BTreeSet::new(),
                            edges: BTreeSet::from([e.0]),
                            plane: false,
                        }
                    }
                    pmi::Anchor::Geometry(_) => {
                        panic!("a supplemental depth point needs a deriving aspect")
                    }
                    _ => panic!("unrecognised variant"),
                })
                .collect()
        }
        pmi::Feature::Group { members, .. } => {
            assert!(!members.is_empty());
            members
                .iter()
                .flat_map(|&f| depth_ends(p, part, f))
                .collect()
        }
        pmi::Feature::Derived { geometry, .. } => {
            let g = &p.derived_geometry[geometry
                .expect("depth derivation must read back geometrically")
                .0];
            assert_eq!(g.kind, pmi::DerivedGeometryKind::Axis);
            assert!(!g.deriving_faces.is_empty());
            assert_eq!(faces(p, id), g.deriving_faces.iter().map(|f| f.0).collect());
            assert!(!g.supplemental.is_empty());
            g.supplemental
                .iter()
                .map(|g_id| {
                    let geometry = &p.geometry[g_id.0];
                    assert_eq!(geometry.item.leaves.len(), 1);
                    assert_eq!(geometry.item.leaves[0].0, "CARTESIAN_POINT");
                    let pmi::GeometryValue::List(coords) = &geometry.item.leaves[0].1[1] else {
                        panic!("point coordinates");
                    };
                    assert_eq!(coords.len(), 3);
                    let unit = geometry
                        .length_unit
                        .as_ref()
                        .expect("point units")
                        .millimetres();
                    let at = std::array::from_fn(|i| match &coords[i] {
                        pmi::GeometryValue::Real(n) => n.to_f64() * unit,
                        _ => panic!("real coordinate"),
                    });
                    DepthEnd {
                        at,
                        normal: g.direction.0.each_ref().map(pmi::Decimal::to_f64),
                        faces: g.deriving_faces.iter().map(|f| f.0).collect(),
                        edges: BTreeSet::new(),
                        plane: false,
                    }
                })
                .collect()
        }
        _ => panic!("unrecognised variant"),
    }
}

pub fn checked_depth_ends(
    pmi: &pmi::PartPmi,
    part: &haecceity::Part,
    input: &Input,
    from: pmi::FeatureId,
    to: pmi::FeatureId,
    r: &Required,
    path: &str,
) -> (Vec<DepthEnd>, Vec<DepthEnd>) {
    use haecceity::geom::{cross, dot, norm, sub};
    let (from_ends, to_ends) = (depth_ends(pmi, part, from), depth_ends(pmi, part, to));
    assert!(!r.covers.is_empty());
    assert_eq!(
        input
            .holes
            .iter()
            .filter(|h| r.covers.contains(&h.support.feature))
            .count(),
        r.covers.len()
    );
    for h in input
        .holes
        .iter()
        .filter(|h| r.covers.contains(&h.support.feature))
    {
        let origin = input.frame.to_world(h.support.at);
        let direction = sub(
            input
                .frame
                .to_world(std::array::from_fn(|k| h.support.at[k] + h.direction[k])),
            origin,
        );
        let hole_edges: BTreeSet<_> = h
            .support
            .faces
            .iter()
            .flat_map(|&f| part.faces[f].loops.iter())
            .flat_map(|l| l.edges.iter().map(|&(e, _)| e))
            .collect();
        let stations = |ends: &[DepthEnd]| {
            ends.iter()
                .filter(|e| {
                    e.at.iter().chain(&e.normal).all(|v| v.is_finite())
                        && dot(e.normal, direction).abs() > 0.999999
                        && (e.plane || norm(cross(sub(e.at, origin), direction)) < 1e-6)
                        && (e.edges.iter().any(|i| hole_edges.contains(i))
                            || e.faces.iter().any(|f| {
                                // A depth starts on the surface the hole opens on, which a
                                // chamfer or counterbore can keep off the bore's own edges.
                                r.start.contains(f)
                                    || h.support.faces.contains(f)
                                    || part.faces[*f]
                                        .loops
                                        .iter()
                                        .flat_map(|l| &l.edges)
                                        .any(|(i, _)| hole_edges.contains(i))
                            }))
                })
                .map(|e| dot(sub(e.at, origin), direction))
                .collect::<Vec<_>>()
        };
        let (from_stations, to_stations) = (stations(&from_ends), stations(&to_ends));
        assert!(
            from_stations.iter().any(|a| to_stations
                .iter()
                .any(|b| ((b - a).abs() - r.nominal).abs() < 0.0051)),
            "{} {}: depth {} is not established by its real endpoints: {from_stations:?} -> {to_stations:?}",
            path,
            r.id,
            r.nominal
        );
    }
    (from_ends, to_ends)
}
