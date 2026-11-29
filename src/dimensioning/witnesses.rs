//! Aligned real-member witnesses for a projected pitch (joint list 1.2).
use quiddity::dimensioning::{self as shared, Input, Kind, Required, Support};

pub(super) fn pitch_witnesses(input: &Input, r: &Required) -> Result<Option<[Support; 2]>, String> {
    let Kind::Location { from, to, .. } = &r.kind else {
        return Ok(None);
    };
    let Some(ref axis) = r.kind.axis() else {
        return Ok(None);
    };
    if !matches!(r.pattern, Some(shared::PatternRole::Pitch { .. })) {
        return Ok(None);
    }
    let hole = input
        .holes
        .iter()
        .find(|h| h.support.feature == from.feature)
        .ok_or("pitch origin is not a recognised hole")?;
    let drill = hole
        .direction
        .iter()
        .position(|d| d.abs() > 0.999)
        .ok_or("pitch drilling direction is not principal")?;
    // A projected pitch may use diagonal lexical witnesses. Resolve the same
    // quantity to an aligned pair of real pattern members for semantic PMI.
    let target = input
        .holes
        .iter()
        .filter(|h| {
            r.covers.contains(&h.support.feature)
                && h.support.body == from.body
                && (h.support.at[*axis] - to.at[*axis]).abs() < 1e-4
                && (0..3)
                    .filter(|k| *k != *axis && *k != drill)
                    .all(|k| (h.support.at[k] - from.at[k]).abs() < 1e-4)
        })
        .min_by_key(|h| &h.support.feature)
        .ok_or("pitch has no aligned physical member witness")?;
    Ok((target.support.feature != to.feature).then(|| [from.clone(), target.support.clone()]))
}
