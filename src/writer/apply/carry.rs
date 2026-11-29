//! What `carry` compares and writes: a file's stated requirements, and added materials.
use super::*;

/// A file's requirements as `carry` compares a plan with them: the part's PMI, each
/// requirement located (with its number), and what each states, value included.
pub(crate) struct Stated {
    before: PartPmi,
    located: Vec<crate::characteristics::Located>,
    said: Vec<crate::characteristics::Statement>,
}

impl Stated {
    pub(crate) fn of(loaded: &LoadedPart) -> Result<Stated, String> {
        let source = Source::of(&loaded.bytes).map_err(|e| e.to_string())?;
        let k = loaded.binding.part;
        let before = source.read.parts[k].clone();
        let located =
            crate::characteristics::located(&before, &source.read.provenance.parts[k], &source.doc);
        let said = crate::characteristics::statements(&before);
        Ok(Stated {
            before,
            located,
            said,
        })
    }
}

impl Stated {
    pub(crate) fn by_number(&self, number: u64) -> Option<&crate::characteristics::Statement> {
        let index = self.located.iter().position(|l| l.number == Some(number))?;
        self.said.get(index)
    }

    /// What the row `row` of this file's table states: each of its requirements, value
    /// included, or `None` when one cannot be found among the file's requirements (a setting).
    pub(crate) fn of_row(
        &self,
        row: &crate::feature_table::Row,
    ) -> Option<Vec<&crate::characteristics::Statement>> {
        let mut taken = BTreeSet::new();
        let mut out = Vec::new();
        for req in &row.requirements {
            let at = locate(req, &self.located, &taken)?;
            let i = self
                .located
                .iter()
                .position(|l| (l.at.0.to_string(), l.at.1) == at)?;
            taken.insert(at);
            out.push(self.said.get(i)?);
        }
        Some(out)
    }
}

/// Whether answering the row `row` of `loaded`'s table with `value` states exactly what the
/// file states for it: the requirements the answer plans on this part, values included, are
/// the row's own. For a kind answered by a tolerance's magnitude, the tolerance frames alone
/// are compared (its basic dimensions are the planner's). `analysis` and `table` are the
/// part's, `choices` its stored answers that are not requirements.
pub(crate) fn restates(
    loaded: &LoadedPart,
    stated: &Stated,
    (analysis, table, choices): (&Json, &FeatureTable, &Map<String, Json>),
    row: &crate::feature_table::Row,
    value: &Json,
) -> bool {
    use crate::characteristics::Statement;
    let given = BTreeMap::from([(row.id.clone(), value.clone())]);
    // For a standalone measurement, recover the suggestion the file's dimension now
    // satisfies. Compare that plan to OLD below before carrying anything to NEW.
    let mut bare;
    let analysis = if crate::rules::general_rows::is_id(&row.id) {
        bare = analysis.clone();
        if let Some(object) = bare.as_object_mut() {
            object.remove("dimensioning_stated");
        }
        &bare
    } else {
        analysis
    };
    let Ok((intent, _)) = planned_intent(analysis, table, &given, choices, true) else {
        return false;
    };
    let Ok((planned, _)) = crate::writer::part_pmi(loaded, &intent, &stated.before, Mode::Add, &[])
    else {
        return false;
    };
    let frames_only = edits::answered_by_tolerance(&row.kind);
    // A planned depth is attached to the hole function for read-back. Let carry
    // find the bore's answer from its size or thread. The numbered audit checks
    // each attached depth against the final output and reports any omission.
    let depths = row
        .requirements
        .iter()
        .filter(|r| r.kind == "dimension" && r.r#type.starts_with("Location_"));
    let compare_bore = row.kind == "hole.function"
        && depths.clone().count() != 0
        && depths.clone().all(|r| r.number.is_some());
    let counted = |s: &Statement| {
        s.kind != "datum"
            && (!frames_only || s.kind == "geometric_tolerance")
            && (!compare_bore || !s.r#type.starts_with("Location_"))
    };
    let planned = crate::characteristics::statements(&planned);
    let planned: Vec<&Statement> = planned.iter().filter(|s| counted(s)).collect();
    let Some(own) = stated.of_row(row) else {
        return false;
    };
    let own: Vec<&Statement> = own.into_iter().filter(|s| counted(s)).collect();
    // A hole left to the general tolerance: its size has no tolerance of its own. (Planned
    // on the file that states it, the general tolerance's size is not planned again.)
    if value == "general"
        && row.kind == "hole.function"
        && !own.is_empty()
        && own.iter().all(|s| s.general_size())
    {
        return true;
    }
    if planned.is_empty() || planned.len() != own.len() {
        return false;
    }
    let mut used = vec![false; planned.len()];
    own.iter().all(|o| {
        let found = (0..planned.len()).find(|&j| !used[j] && planned[j] == *o);
        if let Some(j) = found {
            used[j] = true;
        }
        found.is_some()
    })
}

/// `bytes` with a material added to each part `materials` names (part index, material), for
/// `carry` onto an assembly's parts that state none: every entity of the file keeps its bytes,
/// or nothing is written.
pub(crate) fn add_materials(
    bytes: &[u8],
    materials: &[(usize, String)],
) -> Result<Vec<u8>, String> {
    if materials.is_empty() {
        return Ok(bytes.to_vec());
    }
    let source = Source::of(bytes).map_err(|e| e.to_string())?;
    let items: Vec<(haecceity::pmi::PartId, PartPmi)> = materials
        .iter()
        .map(|(k, material)| {
            (haecceity::pmi::PartId(*k), {
                let mut part = PartPmi::default();
                part.material = Some(haecceity::pmi::Material::new(material.clone()));
                part
            })
        })
        .collect();
    let modes: Vec<Mode> = materials
        .iter()
        // Anything the part has (stored answers too) is kept: added to, never replaced.
        .map(|(k, _)| {
            if source.read.parts[*k] != PartPmi::default() {
                Mode::Add
            } else {
                Mode::Replace
            }
        })
        .collect();
    let (back, _) = write_by_modes(&source, &items, &modes, &[]).map_err(|e| e.to_string())?;
    verify(&source, &items, &modes, &back).map_err(|e| e.to_string())?;
    let after = haecceity::p21::Document::parse(back.clone()).map_err(|e| e.to_string())?;
    if let Some(id) = source
        .doc
        .ids()
        .find(|&id| kept_bytes(&source.doc, id) != kept_bytes(&after, id))
    {
        return Err(format!(
            "writing the material would change #{id}; nothing was written"
        ));
    }
    Ok(back)
}
