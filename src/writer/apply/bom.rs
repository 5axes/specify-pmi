//! BOM edits, separated from PMI planning.
use super::*;

pub(super) fn is_bom_id(id: &str) -> bool {
    id.starts_with("bom.")
}

pub(super) fn take_bom_entries<T>(entries: &mut BTreeMap<String, T>) -> BTreeMap<String, T> {
    let mut bom = BTreeMap::new();
    for (id, value) in std::mem::take(entries) {
        let dest = if is_bom_id(&id) {
            &mut bom
        } else {
            &mut *entries
        };
        dest.insert(id, value);
    }
    bom
}

pub(super) fn take_bom_ids(ids: &mut BTreeSet<String>) -> BTreeSet<String> {
    let mut bom = BTreeSet::new();
    for id in std::mem::take(ids) {
        let dest = if is_bom_id(&id) { &mut bom } else { &mut *ids };
        dest.insert(id);
    }
    bom
}

pub(super) fn bom_key(id: &str) -> &str {
    id.trim_start_matches("bom.")
}

pub(super) struct BomState<'a> {
    table: &'a FeatureTable,
    proposals: Option<&'a Json>,
}

impl edits::FileState for BomState<'_> {
    fn kind(&self, id: &str) -> Option<edits::KindState> {
        let mut state = edits::FileState::kind(self.table, id)?;
        if let (edits::KindState::Gap { suggestion }, Some(proposals)) =
            (&mut state, self.proposals)
        {
            *suggestion = proposals.get(bom_key(id)).cloned();
        }
        Some(state)
    }

    fn requirement(&self, _: u64) -> Option<edits::Requirement> {
        None
    }
}

/// Separate BOM edits from PMI planning and validate them against the published BOM rows.
pub(super) fn bom_edits(
    list: &EditList,
    analysis: &Json,
    table: &FeatureTable,
) -> (EditList, Outcome, Option<crate::rules::Intent>) {
    let mut rest = list.clone();
    let bom = EditList {
        fill: take_bom_entries(&mut rest.fill),
        change: take_bom_entries(&mut rest.change),
        clear: take_bom_ids(&mut rest.clear),
        none: take_bom_ids(&mut rest.none),
        accept_suggestions: take_bom_ids(&mut rest.accept_suggestions),
        items: edits::Items {
            remove_ids: take_bom_ids(&mut rest.items.remove_ids),
            ..edits::Items::default()
        },
        ..EditList::default()
    };
    let writable = analysis["bom"].is_object();
    // Stock can follow a make/buy value supplied by this same list.
    let mut intent = crate::rules::Intent::new(analysis["binding"].clone());
    if writable && !bom.accept_suggestions.is_empty() {
        let mut answers = Map::new();
        for (id, value) in &bom.fill {
            answers.insert(id.clone(), value.clone());
        }
        for (id, change) in &bom.change {
            answers.insert(id.clone(), change.to.clone());
        }
        let _ = crate::bom::accept_suggestions(analysis, &answers, &mut intent);
    }
    let state = BomState {
        table,
        proposals: intent.part.get("bom"),
    };
    let mut outcome = edits::validate(&bom, &state);
    if !writable {
        for failure in &mut outcome.failures {
            failure.reason = format!(
                "{}: the file has no assembly structure, so there is no BOM to write",
                crate::bom::NO_ASSEMBLY
            );
        }
    }
    if !outcome.applicable || bom.is_empty() {
        return (rest, outcome, None);
    }

    let mut fields = Map::new();
    for (section, id, value) in bom
        .fill
        .iter()
        .map(|(id, value)| ("fill", id, value))
        .chain(
            bom.change
                .iter()
                .map(|(id, change)| ("change", id, &change.to)),
        )
    {
        let entry = edits::key(section, id);
        let field = bom_key(id);
        let valid = crate::bom::validate(field, value).and_then(|()| {
            if section == "change" && value.as_str().is_some_and(|text| text.trim().is_empty()) {
                Err(format!("{id} needs a non-empty replacement value"))
            } else {
                Ok(())
            }
        });
        match valid {
            Ok(()) if !outcome.unchanged.contains(&entry) => {
                fields.insert(field.to_owned(), value.clone());
            }
            Ok(()) => {}
            Err(why) => outcome.failures.push(entry_failure(entry, why)),
        }
    }
    outcome.applicable = outcome.failures.is_empty();
    if !outcome.applicable {
        return (rest, outcome, None);
    }
    let mut suggestions = Vec::new();
    for id in &bom.accept_suggestions {
        if let Some(edits::KindState::Gap {
            suggestion: Some(value),
        }) = edits::FileState::kind(&state, id)
        {
            let field = bom_key(id).to_owned();
            fields.insert(field.clone(), value);
            suggestions.push(field);
        }
    }
    if fields.is_empty() {
        return (rest, outcome, None);
    }
    intent.part.insert("bom".into(), Json::Object(fields));
    intent
        .part
        .insert("bom_suggestions".into(), Json::from(suggestions));
    (rest, outcome, Some(intent))
}
