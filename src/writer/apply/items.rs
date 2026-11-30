//! The file's items: locating requirements, what a removal frees, and what must keep its
//! bytes.
use super::*;

/// The haecceity collections of each requirement of the part, with the features each refers
/// to (a removed requirement's own feature gives way with it unless something kept uses it).
pub(super) fn features_of(p: &PartPmi, (collection, i): (&str, usize)) -> Vec<usize> {
    let feature = |f: haecceity::pmi::FeatureId| f.0;
    match collection {
        "dimensions" => match &p.dimensions[i].kind {
            DimensionKind::Size { feature: f, .. } => vec![feature(*f)],
            DimensionKind::Location { from, to, .. } => vec![feature(*from), feature(*to)],
            // A kind this build does not know names no feature here, so none is freed with it.
            _ => vec![],
        },
        "tolerances" => match &p.tolerances[i].target {
            ToleranceTarget::Feature(f) => vec![feature(*f)],
            ToleranceTarget::Relation {
                relating, related, ..
            } => vec![feature(*relating), feature(*related)],
            ToleranceTarget::Dimension(_) | ToleranceTarget::WholePart => vec![],
            // Likewise for a target this build does not know.
            _ => vec![],
        },
        "datums" => p.datums[i].feature().map(feature).into_iter().collect(),
        "threads" => vec![feature(p.threads[i].feature)],
        "knurls" => vec![feature(p.knurls[i].feature)],
        "surface_textures" => p.surface_textures[i].on.map(feature).into_iter().collect(),
        _ => vec![],
    }
}

/// The items stating a part setting (`part.material` → `material`), by collection and index.
pub(super) fn setting_items(p: &PartPmi, key: &str) -> Result<Vec<(String, usize)>, String> {
    use haecceity::pmi::AttributeValue;
    let at = |c: &str, i: usize| (c.to_string(), i);
    let mut out = Vec::new();
    match key {
        "material" => out.extend(p.material.as_ref().map(|_| at("material", 0))),
        "general_tolerance" => {
            out.extend((0..p.general.len()).map(|i| at("general", i)));
            out.extend(p.attributes.iter().enumerate().filter_map(|(i, set)| {
                crate::existing::general_tolerance_text(set).map(|_| at("attributes", i))
            }));
        }
        "surface_finish" => out.extend(
            p.surface_textures
                .iter()
                .enumerate()
                .filter(|(_, t)| t.on.is_none())
                .map(|(i, _)| at("surface_textures", i)),
        ),
        _ => {
            let Some((_, kind)) = crate::existing::PART_NOTES.iter().find(|(k, _)| *k == key)
            else {
                return Err(format!(
                    "part.{key} is not a setting this writer can change"
                ));
            };
            for (i, set) in p.attributes.iter().enumerate() {
                if set.on.is_some() || set.name != crate::writer::SEMANTIC_TEXT {
                    continue;
                }
                let mine = set.items.iter().filter(|(name, _)| name == kind).count();
                if mine == 0 {
                    continue;
                }
                if !set.items.iter().all(|(name, value)| {
                    (name == kind
                        && matches!(value, AttributeValue::Text(_) | AttributeValue::Integer(_)))
                        || (key == "notes"
                            && name == crate::writer::NOTE_INDEX
                            && matches!(value, AttributeValue::Integer(_)))
                }) {
                    return Err(format!(
                        "part.{key} is stated in one set with other notes; remove them together"
                    ));
                }
                out.push(at("attributes", i));
            }
            out.extend(
                p.notes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| n.on.is_none() && n.kind == *kind)
                    .map(|(i, _)| at("notes", i)),
            );
        }
    }
    Ok(out)
}

/// The requirement of a table row as an item of the file: by its number when it has one, else
/// by kind, type and faces.
pub(crate) fn locate(
    req: &crate::feature_table::Requirement,
    located: &[crate::characteristics::Located],
    taken: &BTreeSet<(String, usize)>,
) -> Option<(String, usize)> {
    if let Some(n) = req.number.as_deref().and_then(|n| n.strip_prefix('#')) {
        let n: u64 = n.parse().ok()?;
        return located
            .iter()
            .find(|l| l.number == Some(n))
            .map(|l| (l.at.0.to_string(), l.at.1));
    }
    let faces: BTreeSet<usize> = req.faces.iter().copied().collect();
    let (kind, r#type) = match (req.kind.as_str(), req.r#type.as_str()) {
        ("note", "internal thread") => ("thread", "Internal"),
        ("note", "external thread") => ("thread", "External"),
        ("note", "knurl") => ("knurl", "knurl"),
        (kind, t) => (kind, t),
    };
    located
        .iter()
        .find(|l| {
            let mut on: BTreeSet<usize> = l.faces.iter().copied().collect();
            on.extend(&l.reference);
            l.kind == kind
                && l.r#type == r#type
                && on == faces
                && !taken.contains(&(l.at.0.to_string(), l.at.1))
        })
        .map(|l| (l.at.0.to_string(), l.at.1))
}

/// Whether the intent row `row` is a basic location the file's PMI `before` states already: a
/// basic linear distance from the same faces to faces that include all of the row's (a
/// location of a group the row's feature belongs to).
pub(super) fn covered_by_file(row: &Map<String, Json>, before: &PartPmi) -> bool {
    use haecceity::pmi::{DimTolerance, LocationKind};
    let ids = |key: &str| -> BTreeSet<usize> {
        row.get(key)
            .and_then(Json::as_array)
            .into_iter()
            .flatten()
            .filter_map(Json::as_u64)
            .map(|f| f as usize)
            .collect()
    };
    if row.get("kind").and_then(Json::as_str) != Some("location")
        || row.get("basic") != Some(&Json::Bool(true))
    {
        return false;
    }
    let (faces, reference) = (ids("faces"), ids("reference"));
    if faces.is_empty() || reference.is_empty() {
        return false;
    }
    before.dimensions.iter().any(|d| {
        let DimensionKind::Location {
            from,
            to,
            kind: LocationKind::LinearDistance,
            path: None,
            angle: None,
            ..
        } = &d.kind
        else {
            return false;
        };
        let set = |f| -> BTreeSet<usize> {
            crate::existing::faces_of(before, &[f])
                .into_iter()
                .collect()
        };
        let (a, b) = (set(*from), set(*to));
        matches!(d.tolerance, DimTolerance::Basic)
            && ((a == reference && faces.is_subset(&b)) || (b == reference && faces.is_subset(&a)))
    })
}

/// Whether two requirements of the table are the same item: by number when both have one,
/// else by kind, type and faces.
pub(super) fn same_requirement(
    a: &crate::feature_table::Requirement,
    b: &crate::feature_table::Requirement,
) -> bool {
    match (&a.number, &b.number) {
        (Some(x), Some(y)) => x == y,
        _ => a.kind == b.kind && a.r#type == b.r#type && a.faces == b.faces,
    }
}

/// The general measurement rows can show that the file's location already covers their
/// direction. That readback must not make the original location or position uneditable.
pub(super) fn shared_by_other_feature(
    table: &FeatureTable,
    row: &crate::feature_table::Row,
    req: &crate::feature_table::Requirement,
) -> bool {
    table.rows.iter().any(|other| {
        other.feature != row.feature
            && !crate::rules::general_rows::is_id(&other.id)
            && other
                .requirements
                .iter()
                .any(|item| same_requirement(item, req))
    })
}

/// A change keeps what it does not touch: each planned tolerance replacing one of a changed
/// row's takes the original's zone and modifiers (⌖ ⌀0.3Ⓜ changed to 0.2 is ⌖ ⌀0.2Ⓜ); a planned
/// size replacing a fitted one keeps its class and takes the nominal given field by field.
pub(super) fn keep_untouched(
    pmi: &mut PartPmi,
    before: &PartPmi,
    replaced: &BTreeMap<String, Vec<(String, usize)>>,
    nominals: &BTreeMap<String, f64>,
    written_unit: &haecceity::pmi::LengthUnit,
) -> Result<(), crate::writer::WriteError> {
    use haecceity::pmi::DimTolerance;
    let faces = |p: &PartPmi, f: haecceity::pmi::FeatureId| crate::existing::faces_of(p, &[f]);
    for (id, items) in replaced {
        for (collection, i) in items {
            match collection.as_str() {
                "tolerances" => {
                    let old = &before.tolerances[*i];
                    let ToleranceTarget::Feature(f) = old.target else {
                        continue;
                    };
                    let on = faces(before, f);
                    // A zone that refers to other features is text only, refused above.
                    let zone = old.zone.as_ref().filter(|z| {
                        z.projected.is_none()
                            && z.non_uniform.is_none()
                            && z.affected_plane.is_none()
                    });
                    let planned = pmi.tolerances.iter().position(|t| {
                        t.kind == old.kind
                            && matches!(t.target, ToleranceTarget::Feature(g) if faces(pmi, g) == on)
                    });
                    if let Some(j) = planned {
                        let new = &mut pmi.tolerances[j];
                        new.modifiers = old.modifiers.clone();
                        if let (Some(zone), Some(new_zone)) = (zone, new.zone.as_mut()) {
                            new_zone.form = zone.form.clone();
                        }
                    }
                }
                "dimensions" => {
                    let old = &before.dimensions[*i];
                    let DimensionKind::Size { feature, .. } = old.kind else {
                        continue;
                    };
                    let on = faces(before, feature);
                    let Some(j) = pmi.dimensions.iter().position(|d| {
                        matches!(d.kind, DimensionKind::Size { feature: g, .. } if faces(pmi, g) == on)
                    }) else {
                        continue;
                    };
                    let class = match &old.tolerance {
                        DimTolerance::Fit { class, .. } => Some(*class),
                        _ => None,
                    };
                    if let Some(value) = nominals.get(id) {
                        let new = &mut pmi.dimensions[j];
                        new.nominal = Some(crate::writer::mm(*value, written_unit)?);
                        if let Some(class) = class {
                            // The class alone, as the file had it: no deviations in its place.
                            new.tolerance = DimTolerance::Fit {
                                class,
                                limits: None,
                            };
                        }
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

/// The entities of item `i` of collection `c` of a part, as its provenance records them.
pub(super) fn item_ids<'a>(
    prov: &'a haecceity::pmi::PartProvenance,
    c: &str,
    i: usize,
) -> &'a [u64] {
    match c {
        "features" => &prov.features[i],
        "datums" => &prov.datums[i],
        "datum_targets" => &prov.datum_targets[i],
        "dimensions" => &prov.dimensions[i],
        "tolerances" => &prov.tolerances[i],
        "general" => &prov.general[i],
        "threads" => &prov.threads[i],
        "knurls" => &prov.knurls[i],
        "notes" => &prov.notes[i],
        "surface_textures" => &prov.surface_textures[i],
        "attributes" => &prov.attributes[i],
        "material" => &prov.material,
        _ => &[],
    }
}

/// The file's assembly-level entities: every record that refers, directly or through others,
/// to a product definition that is not one of the parts `defs` (an assembly's): its structure,
/// its placements, and any PMI or property on the assembly itself. A part edit never changes
/// them. Empty for a file of one part used once.
pub(super) fn assembly_level(
    doc: &haecceity::p21::Document,
    defs: &[haecceity::step::PartDefinition],
) -> BTreeSet<u64> {
    use haecceity::p21::RawEntity;
    let parts: BTreeSet<u64> = defs.iter().map(|d| d.product_definition).collect();
    let mut todo: Vec<u64> = doc
        .ids()
        .filter(|id| !parts.contains(id))
        .filter(|&id| {
            matches!(doc.get(id), Some(RawEntity::Simple { name, .. })
                if name == "PRODUCT_DEFINITION"
                    || name == "PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS")
        })
        .collect();
    let mut seen: BTreeSet<u64> = todo.iter().copied().collect();
    while let Some(id) = todo.pop() {
        for &by in doc.referrers(id) {
            if seen.insert(by) {
                todo.push(by);
            }
        }
    }
    seen
}

pub(super) fn kept_bytes(doc: &haecceity::p21::Document, id: u64) -> Option<&[u8]> {
    doc.span(id).map(|s| &doc.bytes()[s])
}
