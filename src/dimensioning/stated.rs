//! Already-stated dimensions as planner authorities.
use serde_json::{Map, Value, json};

/// Already-stated dimensions are planner authorities, not fresh writer jobs. Their exact
/// tolerance is opaque to the planner; the original PMI remains the authority in Add mode.
pub(crate) fn stated(p: &haecceity::pmi::PartPmi) -> Vec<Map<String, Value>> {
    stated_where(p, |_| true)
}

pub(crate) fn stated_where(
    p: &haecceity::pmi::PartPmi,
    include: impl Fn(usize) -> bool,
) -> Vec<Map<String, Value>> {
    use haecceity::pmi::{DimTolerance, DimensionKind};
    p.dimensions
        .iter()
        .enumerate()
        .filter(|(i, _)| include(*i))
        .filter_map(|(_, d)| {
            let mut r = Map::new();
            // A location the file states without a value still joins its stations (D8: CTC-01
            // AP242's "linear distance, no value stated"), so it is an authority too, with no
            // distance; a size needs its value.
            let value = d.nominal.as_ref().map(crate::existing::value);
            match &d.kind {
                DimensionKind::Size {
                    feature,
                    kind,
                    angle,
                    ..
                } if angle.is_some()
                    || matches!(
                        kind,
                        haecceity::pmi::SizeKind::Diameter | haecceity::pmi::SizeKind::CurveLength
                    ) =>
                {
                    r.insert(
                        "size_kind".into(),
                        json!(if angle.is_some() {
                            "angle"
                        } else if *kind == haecceity::pmi::SizeKind::Diameter {
                            "diameter"
                        } else {
                            "length"
                        }),
                    );
                    r.insert("kind".into(), json!("size"));
                    r.insert(
                        "faces".into(),
                        json!(crate::existing::faces_of(p, &[*feature])),
                    );
                    r.insert("nominal".into(), json!(value?));
                }
                DimensionKind::Location {
                    from,
                    to,
                    kind: haecceity::pmi::LocationKind::LinearDistance,
                    ..
                } => {
                    r.insert("kind".into(), json!("location"));
                    r.insert("faces".into(), json!(crate::existing::faces_of(p, &[*to])));
                    r.insert(
                        "reference".into(),
                        json!(crate::existing::faces_of(p, &[*from])),
                    );
                    if let Some(value) = value {
                        r.insert("distance".into(), json!(value));
                    }
                }
                _ => return None,
            }
            r.insert("stored".into(), json!(true));
            r.insert(
                "stored_tolerance".into(),
                json!(format!("{:?}", d.tolerance)),
            );
            if matches!(d.tolerance, DimTolerance::Basic) {
                r.insert("basic".into(), json!(true));
            }
            Some(r)
        })
        .collect()
}
