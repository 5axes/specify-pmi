//! Bore-only carriers for floor-bearing holes (joint list 1.3).
use quiddity::dimensioning::{Kind, Support};

use super::Planned;

impl Planned {
    /// Recognition support proves a hole's identity; a floor-bearing hole's PMI
    /// carriers leave out its planar floor. Do this after reconciliation so carriers cannot change
    /// the planner's quantities, conflicts or existing-PMI authorities.
    pub(crate) fn bore_supports(&mut self, part: &haecceity::Part) {
        let bore = |support: &mut Support| {
            // #216 adds a planar floor to an otherwise cylindrical support.
            // Preserve the existing conical-hole grammar and carriers: only
            // floor-bearing hole supports need this compatibility lowering.
            if support.feature.starts_with("hole:")
                && support.faces.iter().any(|&i| {
                    part.faces.get(i).is_some_and(|f| {
                        matches!(f.surface, haecceity::geom::Surface::Plane { .. })
                    })
                })
            {
                support.faces.retain(|&i| {
                    part.faces.get(i).is_some_and(|f| {
                        !matches!(f.surface, haecceity::geom::Surface::Plane { .. })
                    })
                });
            }
        };
        self.supports.iter_mut().for_each(bore);
        if let Kind::Location { from, to, .. } = &mut self.required.kind {
            bore(from);
            bore(to);
        }
        if let Some(pair) = &mut self.witnesses {
            pair.iter_mut().for_each(bore);
        }
    }
}
