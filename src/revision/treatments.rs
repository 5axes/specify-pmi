//! Fold recognition measurements of the faces a new turned end chamfer only trimmed: which
//! faces those are is quiddity's (`end_chamfer_trims`, proved on the parts' edges); a flat
//! only trimmed is where it was, and the chamfer is placed by its boss.
use super::*;

/// For each of quiddity's end chamfer trims (*trims*; *new_records* maps its record IDs to
/// specify-pmi's): a flat whose faces were all only trimmed or carried has not moved, and the
/// chamfer is said to be on the end of the boss it meets.
pub(super) fn fold_end_chamfers(
    changes: &mut Vec<FeatureChange>,
    old_features: &[Feature],
    new_features: &[Feature],
    trims: &[qc::ChamferTrim],
    new_records: &BTreeMap<String, String>,
    new: &Part,
    corr: &Correspondence,
) {
    for trim in trims {
        let Some(chamfer) = new_records.get(&trim.chamfer) else {
            continue;
        };
        // Only a chamfer the report has as new.
        if !changes
            .iter()
            .any(|c| c.class == "new" && c.new.as_ref() == Some(chamfer))
        {
            continue;
        }
        let neighbours = new.neighbours(trim.cone);
        let mut mapped: BTreeMap<usize, usize> =
            trim.trimmed.iter().map(|&[i, j]| (i, j)).collect();
        let mut proven: BTreeSet<usize> = mapped.keys().copied().collect();
        // A carried face needs no proof.
        for e in &corr.faces {
            if e.class == Class::Carried
                && let Some(j) = e.new
            {
                mapped.insert(e.old, j);
                proven.insert(e.old);
            }
        }
        for c in changes.iter_mut() {
            let Some(was) = old_features.iter().find(|f| c.old.as_ref() == Some(&f.id)) else {
                continue;
            };
            if was.faces.is_empty() || !was.faces.iter().all(|f| proven.contains(f)) {
                continue;
            }
            // Across/normal changes still report. A centroid shift is explained only
            // when the mapped flat owns exactly these proven retained faces.
            if c.family == "flats"
                && c.class == "adapted"
                && new_features.iter().any(|f| {
                    c.new.as_ref() == Some(&f.id)
                        && f.faces.len() == was.faces.len()
                        && was.faces.iter().all(|i| f.faces.contains(&mapped[i]))
                })
            {
                c.changes.remove("position");
            }
        }
        // Locate the chamfer by its cylinder rather than by a point on the conical face.
        if let Some(boss) = new_features
            .iter()
            .find(|f| f.family == "bosses" && f.faces.iter().any(|j| neighbours.contains(j)))
            && let Some(d) = boss.record.get("diameter").and_then(Value::as_f64)
            && let Some(c) = changes.iter_mut().find(|c| c.new.as_ref() == Some(chamfer))
        {
            c.place = Place {
                on: format!("on the end of the Ø{} boss", num(d)),
                ..Place::default()
            };
        }
    }
    changes.retain(|c| {
        !(c.class == "adapted" && c.changes.keys().all(|k| CONTEXT.contains(&k.as_str())))
    });
}
