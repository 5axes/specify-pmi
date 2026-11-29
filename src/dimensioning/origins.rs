//! Pattern origins from a per-pattern re-plan (joint list 1.8).
use quiddity::dimensioning::{self as shared, Input, Kind, Support};

pub(super) fn pattern_origins(input: &Input, holes: &Input) -> Vec<Support> {
    let mut group_supports = Vec::new();
    for p in &input.patterns {
        let mut pattern = holes.clone();
        pattern
            .holes
            .retain(|h| p.members.contains(&h.support.feature));
        pattern.patterns = vec![p.clone()];
        for r in shared::plan(&pattern).0 {
            if let Kind::Location { to, .. } = r.kind
                && to.feature == p.id()
                && !group_supports.contains(&to)
            {
                group_supports.push(to);
            }
        }
    }
    group_supports
}
