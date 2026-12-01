//! Applying the PMI part of a list: take out, plan, write, verify.
use super::*;

/// Explain which prerequisites can be filled alongside an edit that wrote no requirement.
#[cold]
/// What an unwritten answer waits for, when that is another answer the file lacks: the general
/// tolerance (a hole left to it), or the datums a hole's position or frame would cite. The
/// ids to fill, and the same in words.
pub(super) fn waits_for(
    table: &FeatureTable,
    given: &BTreeMap<String, Json>,
    id: &str,
) -> Option<(Vec<String>, String)> {
    if given[id] == "general"
        && let Some(row) = table.row("part.general_tolerance")
        && row.state != State::Stated
        // A declined general tolerance will not appear by waiting: refuse, saying how to
        // replace the decision.
        && row.state != State::DecidedNone
        && !given.contains_key(&row.id)
    {
        return Some((vec![row.id.clone()], "the general tolerance".into()));
    }
    if !(id.starts_with("hole.position:") || id.starts_with("hole.frame:")) {
        return None;
    }
    let datums: Vec<&str> = table
        .rows
        .iter()
        .filter(|row| {
            row.state != State::Stated
                && !given.contains_key(&row.id)
                && row
                    .kind
                    .strip_prefix("datum.")
                    .is_some_and(|letter| !letter.contains('.'))
        })
        .map(|row| row.id.as_str())
        .collect();
    if datums.is_empty() {
        return None;
    }
    let letters: Vec<&str> = datums
        .iter()
        .filter_map(|d| d.strip_prefix("datum."))
        .collect();
    Some((
        datums.iter().map(|d| d.to_string()).collect(),
        format!("the datums it cites ({})", letters.join(", ")),
    ))
}

pub(super) fn prerequisite_guidance(
    table: &FeatureTable,
    given: &BTreeMap<String, Json>,
    id: &str,
) -> String {
    let general = table.row("part.general_tolerance").filter(|row| {
        given[id] == "general" && row.state != State::Stated && !given.contains_key(&row.id)
    });
    let (rows, reason) = match general {
        Some(row) => (
            std::slice::from_ref(row),
            ": a hole left to the general tolerance needs one; ",
        ),
        None => (
            table.rows.as_slice(),
            ": the datums it would cite are not in the file; ",
        ),
    };
    let mut ids = String::new();
    let mut clear = Vec::new();
    for row in rows {
        if general.is_none()
            && (row.state == State::Stated
                || !row
                    .kind
                    .strip_prefix("datum.")
                    .is_some_and(|letter| !letter.contains('.'))
                || given.contains_key(&row.id))
        {
            continue;
        }
        if !ids.is_empty() {
            ids.push_str(", ");
        }
        ids.push_str(&row.id);
        if row.state == State::DecidedNone {
            clear.push(Json::from(row.id.as_str()));
        }
    }
    if ids.is_empty() {
        return ids;
    }
    let mut why = format!("{reason}fill {ids} in the same list");
    if !clear.is_empty() {
        why.push_str(&format!(" with \"clear\": {}", Json::Array(clear)));
    }
    why
}

pub(super) fn applied_pmi(
    loaded: &LoadedPart,
    list: &EditList,
    numbers: Option<&Map<String, Json>>,
    extra: &[haecceity::pmi::AttributeSet],
    analysis: Json,
    table: FeatureTable,
) -> Result<Applied, Vec<Failure>> {
    match prepared(
        loaded,
        list,
        numbers,
        extra,
        analysis,
        table,
        &mut |_, _, _| {},
    )? {
        Prepared::Unchanged(applied) => Ok(*applied),
        Prepared::Planned(plan) => written(loaded, *plan, extra),
    }
}

/// What a list writes, planned and not yet written: the part's PMI as Save writes it, and the
/// intent it was planned from.
pub(crate) struct Plan {
    pub(crate) pmi: PartPmi,
    /// The intent the requirements were planned from; `None` when the list plans none.
    pub(crate) intent: Option<crate::rules::Intent>,
    source: Source,
    original: Source,
    mode: Mode,
    keep: BTreeSet<(String, usize)>,
    lines: crate::writer::Lines,
    outcome: Outcome,
    retired: Vec<u64>,
}

pub(super) enum Prepared {
    /// The list changes nothing: the file is written back as it is.
    Unchanged(Box<Applied>),
    Planned(Box<Plan>),
}

/// What sees each requirement the planner makes: its collection, index and planned row.
pub(crate) type Observe<'a> = &'a mut dyn FnMut(&str, usize, &Map<String, Json>);

/// [`applied_pmi`] up to the write: the list validated and planned as Save plans it, each
/// requirement the planner makes passed to `observe` (its collection, index and planned row).
pub(super) fn prepared(
    loaded: &LoadedPart,
    list: &EditList,
    numbers: Option<&Map<String, Json>>,
    extra: &[haecceity::pmi::AttributeSet],
    analysis: Json,
    table: FeatureTable,
    observe: Observe<'_>,
) -> Result<Prepared, Vec<Failure>> {
    let named: BTreeSet<String> = list.fill.keys().cloned().collect();
    let (list, nominals) = field_changes(list, &table, &analysis)?;
    let (list, outcome) = validated(
        loaded,
        &list,
        &table,
        &analysis,
        &nominals.keys().cloned().collect(),
    );
    if !outcome.failures.is_empty() {
        return Err(outcome.failures);
    }
    // The datums an added requirement brought with it (`cited_datums`), said as written.
    let brought: Vec<String> = list
        .fill
        .iter()
        .filter(|(id, _)| id.starts_with("datum.") && !named.contains(*id))
        .map(|(id, faces)| {
            let letter = id.trim_start_matches("datum.");
            let citing: Vec<String> = list
                .fill
                .iter()
                .filter(|(key, extra)| {
                    is_extra(key)
                        && extra["datums"]
                            .as_array()
                            .is_some_and(|ds| ds.iter().any(|d| d.as_str() == Some(letter)))
                })
                .map(|(key, _)| edits::key("fill", key))
                .collect();
            format!(
                "datum {letter} added on face(s) {} for {}",
                faces
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|f| f.to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
                citing.join(", ")
            )
        })
        .collect();
    let unchanged: BTreeSet<&str> = outcome.unchanged.iter().map(String::as_str).collect();
    let skip = |section: &str, id: &str| unchanged.contains(edits::key(section, id).as_str());

    // What the list writes (by question id, with its value), and what it decides writes
    // nothing (with the answer stored for it).
    let mut given: BTreeMap<String, Json> = BTreeMap::new();
    let mut none: BTreeMap<String, Json> = BTreeMap::new();
    for (id, value) in &list.fill {
        if !skip("fill", id) {
            given.insert(id.clone(), value.clone());
        }
    }
    for (id, change) in &list.change {
        given.insert(id.clone(), change.to.clone());
    }
    let choices_asked = choice_questions(&table, &analysis);
    let dependent = dependent_questions(&list, &table, &analysis);
    let mut no_suggestion: Vec<String> = Vec::new();
    // An uncited shoulder's empty B is a suggestion, not a choice: accepting it stores nothing,
    // so B comes back once something cites the shoulder (as taking the defaults does).
    let unstored: BTreeSet<String> = if list
        .accept_suggestions
        .iter()
        .any(|id| id.starts_with("datum."))
    {
        crate::rules::questions(&bare(&analysis), &list_answers(&list, &table, &analysis))
            .unwrap_or_default()
            .iter()
            .filter(|q| crate::rules::datums::unstored_suggestion(q))
            .map(|q| q.id.clone())
            .collect()
    } else {
        BTreeSet::new()
    };
    for id in &list.accept_suggestions {
        if unstored.contains(id) {
            continue;
        }
        let suggestion = table
            .row(id)
            .and_then(|r| r.suggestion.clone())
            .or_else(|| choices_asked.get(id).cloned().flatten())
            .or_else(|| dependent.get(id).cloned().flatten());
        match suggestion {
            Some(s) => {
                given.insert(id.clone(), s);
            }
            None => no_suggestion.push(no_suggestion_line(id)),
        }
    }
    // A choice with no table row (how holes are located) writes nothing of its own: it is
    // stored, and the planner reads it for the rest of the list. One equal to what the file
    // stores changes nothing.
    let stored_choices = analysis["resume"]["answers"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let mut chosen: BTreeMap<String, Json> = BTreeMap::new();
    for id in list.none.iter().filter(|id| is_choice(&table, id)) {
        chosen.insert(id.clone(), none_answer(&table, id));
    }
    given.retain(|id, value| {
        if !is_choice(&table, id) {
            return true;
        }
        chosen.insert(id.clone(), value.clone());
        false
    });
    chosen.retain(|id, value| list.clear.contains(id) || stored_choices.get(id) != Some(&*value));
    // A value that writes nothing ("none"; "general", a hole left to the general tolerance)
    // is a decision, stored as given.
    given.retain(|id, value| {
        // A hole's location left to the general tolerance writes no ± of its own: decided.
        let nothing = crate::feature_table::leaves_nothing(value)
            || crate::feature_table::is_general_location(id, value);
        if nothing {
            let stored = if crate::feature_table::is_none_value(value) {
                none_answer(&table, id)
            } else {
                value.clone()
            };
            none.insert(id.clone(), stored);
        }
        !nothing
    });
    for id in list.none.iter().filter(|id| !is_choice(&table, id)) {
        if !skip("none", id) {
            none.insert(id.clone(), none_answer(&table, id));
        }
    }
    if extra.is_empty()
        && list.clear.is_empty()
        && given.is_empty()
        && none.is_empty()
        && chosen.is_empty()
        && list.change.is_empty()
        && list.items.remove.is_empty()
        && list.items.remove_ids.is_empty()
    {
        let mut lines = crate::writer::Lines::default();
        lines.not_written.extend(no_suggestion);
        if let Some(note) = analysis["resume_warning"].as_str() {
            lines.warnings.push(note.to_string());
        }
        return Ok(Prepared::Unchanged(Box::new(Applied {
            bytes: loaded.bytes.to_vec(),
            report: report(loaded, lines, Default::default()),
            outcome,
            retired: Vec::new(),
            unchanged: true,
        })));
    }

    let original = Source::of(&loaded.bytes).map_err(|e| whole(e.to_string()))?;
    let k = loaded.binding.part;
    let before = &original.read.parts[k];
    let prov = &original.read.provenance.parts[k];
    let located = crate::characteristics::located(before, prov, &original.doc);

    // The items to take out: the removed requirements, and the changed rows' requirements.
    let mut failures = Vec::new();
    // Each changed row: its faces, how many location dimensions of its own it replaces, and
    // the requirements it shares with other features' rows.
    let mut own_locations: BTreeMap<String, (BTreeSet<usize>, usize, Vec<String>)> =
        BTreeMap::new();
    // Rows changed to none that a requirement shared with another feature still states.
    let mut still_stated: Vec<String> = Vec::new();
    let mut remove: BTreeSet<(String, usize)> = BTreeSet::new();
    // Each changed row's items taken out, so its new items keep what the change does not touch.
    let mut changed_items: BTreeMap<String, Vec<(String, usize)>> = BTreeMap::new();
    for n in &list.items.remove {
        match located.iter().find(|l| l.number == Some(n.0)) {
            Some(l) => {
                remove.insert((l.at.0.to_string(), l.at.1));
            }
            None => failures.push(entry_failure(
                format!("items.remove[{}]", Json::String(n.to_string())),
                format!("{n} is not a requirement this writer can remove"),
            )),
        }
    }
    // Removals by id: an item of the file's other PMI by its entity, or a stated row whole
    // (its requirements that no other feature's row states too).
    for id in &list.items.remove_ids {
        let entry = edits::removal_entry(id);
        if let Some(entity) = id
            .strip_prefix(edits::FILE_PMI)
            .and_then(|e| e.strip_prefix('#'))
            .and_then(|e| e.parse::<u64>().ok())
        {
            match located.iter().find(|l| l.entity == entity) {
                Some(l) => {
                    remove.insert((l.at.0.to_string(), l.at.1));
                }
                None => failures.push(entry_failure(
                    entry,
                    format!("{id} is not an item this writer can remove"),
                )),
            }
            continue;
        }
        let Some(row) = table.row(id) else { continue };
        if let Some(key) = id.strip_prefix("part.") {
            match setting_items(before, key) {
                Ok(items) if !items.is_empty() => remove.extend(items),
                Ok(_) => failures.push(entry_failure(
                    entry,
                    format!("{id} is not stated in a form this writer can remove"),
                )),
                Err(why) => failures.push(entry_failure(entry, why)),
            }
            continue;
        }
        let shared =
            |req: &crate::feature_table::Requirement| shared_by_other_feature(&table, row, req);
        let own: Vec<_> = row.requirements.iter().filter(|r| !shared(r)).collect();
        if own.is_empty() {
            failures.push(entry_failure(
                entry,
                format!(
                    "{id} is stated only by requirements other features' rows state too; \
                     remove them by number"
                ),
            ));
            continue;
        }
        for req in own {
            match locate(req, &located, &remove) {
                Some(at) => {
                    remove.insert(at);
                }
                None => failures.push(entry_failure(
                    entry.clone(),
                    format!(
                        "its requirement {} is not one this writer can remove; remove it by \
                         number, or in your CAD tool",
                        req.text
                    ),
                )),
            }
        }
    }
    let explicitly_removed: BTreeSet<u64> = located
        .iter()
        .filter(|l| remove.contains(&(l.at.0.to_string(), l.at.1)))
        .filter_map(|l| l.number)
        .collect();
    for id in list.change.keys() {
        let entry = edits::key("change", id);
        let Some(row) = table.row(id) else { continue };
        if let Some(key) = id.strip_prefix("part.") {
            match setting_items(before, key) {
                Ok(items) if !items.is_empty() => remove.extend(items),
                Ok(_) => failures.push(entry_failure(
                    entry,
                    format!("{id} is not stated in a form this writer can replace"),
                )),
                Err(why) => failures.push(entry_failure(entry, why)),
            }
            continue;
        }
        // A tolerance's value is the frame alone: its basic dimensions stand. A requirement
        // another feature's row lists too (a shared location) stands for that feature.
        let frame_only = edits::answered_by_tolerance(&row.kind)
            && row
                .requirements
                .iter()
                .any(|r| r.kind == "geometric_tolerance");
        let shared =
            |req: &crate::feature_table::Requirement| shared_by_other_feature(&table, row, req);
        // Changed to none, the frame goes with the basic dimensions only it used (decision 1).
        let to_none = list
            .change
            .get(id)
            .is_some_and(|c| crate::feature_table::is_none_value(&c.to));
        let shared_texts: Vec<&str> = row
            .requirements
            .iter()
            .filter(|r| shared(r))
            .map(|r| r.text.as_str())
            .collect();
        if !row.requirements.is_empty() && row.requirements.iter().all(&shared) {
            failures.push(entry_failure(
                entry.clone(),
                format!(
                    "{id} is stated only by requirements other features' rows state too ({}); \
                     changing it would add a second requirement beside them. Remove them by \
                     number, or change them in your CAD tool",
                    shared_texts.join("; ")
                ),
            ));
            continue;
        }
        if to_none && !shared_texts.is_empty() {
            still_stated.push(format!(
                "{id}: changed to none, but {} it shares with another feature still states it; \
                 if that is removed later, {id} reads decided none",
                shared_texts.join("; ")
            ));
        }
        own_locations.insert(
            id.clone(),
            (
                row.faces.iter().copied().collect::<BTreeSet<usize>>(),
                row.requirements
                    .iter()
                    .filter(|r| {
                        r.r#type.starts_with("Location_") && !shared(r) && !(frame_only && !to_none)
                    })
                    .count(),
                shared_texts
                    .iter()
                    .map(|t| t.to_string())
                    .collect::<Vec<_>>(),
            ),
        );
        for req in &row.requirements {
            let frame_stands = frame_only
                && req.kind != "geometric_tolerance"
                // A basic dimension: `50 (basic)` in the file's notation, `… basic` read
                // without one.
                && !(to_none && (req.text.ends_with("(basic)") || req.text.ends_with(" basic")));
            if frame_stands || shared(req) {
                continue;
            }
            // A change replans the requirement: what only its text holds would be lost.
            if req.text_only {
                failures.push(entry_failure(
                    entry.clone(),
                    format!(
                        "{id} states {}, which has parts only its text holds; a change cannot \
                         carry them over, so it is refused rather than dropping them. Change it \
                         in your CAD tool, or remove it (items.remove) and fill the gap",
                        req.text
                    ),
                ));
                continue;
            }
            match locate(req, &located, &remove) {
                Some(at) => {
                    changed_items
                        .entry(id.clone())
                        .or_default()
                        .push(at.clone());
                    remove.insert(at);
                }
                None => failures.push(entry_failure(
                    entry.clone(),
                    format!(
                        "its requirement {} is not one this writer can replace yet; remove it \
                         by number, or change it in your CAD tool",
                        req.text
                    ),
                )),
            }
        }
    }
    if !failures.is_empty() {
        return Err(failures);
    }
    let removed_numbers: BTreeSet<u64> = located
        .iter()
        .filter(|l| remove.contains(&(l.at.0.to_string(), l.at.1)))
        .filter_map(|l| l.number)
        .collect();

    // Take them out, with Specify's bookkeeping (replaced below) and each removed item's own
    // features unless something kept uses them; every other item is protected.
    let mut all = requirements(before);
    // A general tolerance has no characteristic number. A change of that setting alone
    // leaves the complete number history in its original records.
    let preserve_history = list.len() == 1 && list.change.contains_key("part.general_tolerance");
    let record = |set: &haecceity::pmi::AttributeSet| set.name == crate::characteristics::PROPERTY;
    if preserve_history {
        all.extend(
            before
                .attributes
                .iter()
                .enumerate()
                .filter(|(_, set)| record(set))
                .map(|(i, _)| ("attributes".to_string(), i)),
        );
    }
    // Keep unrecognised, unmarked attributes as input data. A scoped payload supersedes
    // them when the file is read. Recognised legacy duplicates are removed on save (P11).
    // When Specify's own saved answers did not match this geometry (e.g. a part changed
    // before a direct material edit), keep the unrecognised attribute intact unless this
    // edit writes or clears stored decisions, so saved answers and the non-reuse warning
    // are never silently deleted.
    let mut unmarked_answers = false;
    let mut preserved_mismatched_answers = false;
    let edits_stored = !chosen.is_empty() || !none.is_empty() || !list.clear.is_empty();
    for (i, set) in before.attributes.iter().enumerate() {
        if crate::resume::is_answers(set)
            && crate::resume::unrecognised_attribute(loaded, set)
                .map_err(|e| whole(e.to_string()))?
        {
            if !crate::provenance::marked(&original.doc, &prov.attributes[i], "attribute") {
                all.insert(("attributes".to_string(), i));
                unmarked_answers = true;
            } else if !edits_stored {
                all.insert(("attributes".to_string(), i));
                preserved_mismatched_answers = true;
            }
        }
    }
    let bookkeeping: BTreeSet<(String, usize)> = (0..before.attributes.len())
        .map(|i| ("attributes".to_string(), i))
        .filter(|at| !all.contains(at))
        .collect();
    let mut give_way = bookkeeping.clone();
    // The attribute sets the extras replace.
    let replaced: BTreeSet<&str> = extra.iter().map(|set| set.name.as_str()).collect();
    give_way.extend(
        before
            .attributes
            .iter()
            .enumerate()
            .filter(|(_, set)| replaced.contains(set.name.as_str()))
            .map(|(i, _)| ("attributes".to_string(), i)),
    );
    give_way.extend(remove.iter().cloned());
    let mut features = BTreeSet::new();
    for (c, i) in &remove {
        features.extend(features_of(before, (c, *i)));
    }
    give_way.extend(features.iter().map(|&f| ("features".to_string(), f)));
    // Direct attachments belong to their dimension or tolerance. A feature can carry
    // several requirements, so sharing its carrier does not establish ownership.
    let owned = |on: &Option<haecceity::pmi::NoteOwner>| {
        use haecceity::pmi::NoteOwner;
        match on {
            Some(NoteOwner::Dimension(d)) => remove.contains(&("dimensions".to_string(), d.0)),
            Some(NoteOwner::Tolerance(t)) => remove.contains(&("tolerances".to_string(), t.0)),
            _ => false,
        }
    };
    for (i, set) in before.attributes.iter().enumerate() {
        let thread_removed = set.name == "thread manufacturing"
            && matches!(set.on, Some(haecceity::pmi::NoteOwner::Feature(f)) if {
                let mut removed = false;
                let mut kept = false;
                for (i, _) in before.threads.iter().enumerate().filter(|(_, thread)| {
                    before.same_target(&ToleranceTarget::Feature(f), &ToleranceTarget::Feature(thread.feature))
                }) {
                    if remove.contains(&("threads".to_string(), i)) {
                        removed = true;
                    } else {
                        kept = true;
                    }
                }
                removed && !kept
            });
        if owned(&set.on) || thread_removed {
            give_way.insert(("attributes".to_string(), i));
        }
    }
    for (i, note) in before.notes.iter().enumerate() {
        if owned(&note.on) {
            give_way.insert(("notes".to_string(), i));
        }
    }
    let keep: BTreeSet<(String, usize)> = all
        .iter()
        .filter(|at| !give_way.contains(*at))
        .cloned()
        .collect();
    let cleaned = crate::provenance::without_owned_except(
        &original.doc,
        &original.read,
        &[k],
        &BTreeMap::from([(k, keep.clone())]),
        &BTreeMap::from([(k, give_way)]),
    )
    .map_err(|why| whole(format!("the requirements named cannot be taken out: {why}")))?;
    let source = Source::of(&cleaned).map_err(|e| whole(e.to_string()))?;
    // Every requirement named was taken out, and nothing else.
    let counts = |p: &PartPmi| -> BTreeMap<&'static str, usize> {
        BTreeMap::from([
            ("datums", p.datums.len()),
            ("dimensions", p.dimensions.len()),
            ("tolerances", p.tolerances.len()),
            ("general", p.general.len()),
            ("threads", p.threads.len()),
            ("knurls", p.knurls.len()),
            ("surface_textures", p.surface_textures.len()),
            ("material", usize::from(p.material.is_some())),
        ])
    };
    let mut expected = counts(before);
    for (c, _) in &remove {
        if let Some(n) = expected.get_mut(c.as_str()) {
            *n -= 1;
        }
    }
    if counts(&source.read.parts[k]) != expected {
        let names: Vec<String> = list
            .items
            .remove
            .iter()
            .map(|n| n.to_string())
            .chain(list.items.remove_ids.iter().cloned())
            .chain(list.change.keys().cloned())
            .collect();
        return Err(whole(format!(
            "{} cannot be taken out on its own: a requirement the file keeps depends on it (a \
             tolerance on a dimension, a datum a frame cites); remove that one too",
            names.join(", ")
        )));
    }

    // Plan what is written, on the file without what was taken out: only the questions the
    // list names, with the file's items fixed.
    // When nothing was taken out the file is the part's own: it is not read and analysed again.
    let untouched = cleaned.as_slice() == loaded.bytes.as_slice();
    let loaded_reread;
    let loaded_clean: &LoadedPart = if untouched {
        loaded
    } else {
        loaded_reread = part::File::of_bytes(&loaded.path, cleaned.clone())
            .and_then(|f| f.load(Some(k)))
            .map_err(|e| whole(e.to_string()))?;
        &loaded_reread
    };
    let stored: Map<String, Json> = analysis["resume"]["answers"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let choices: Map<String, Json> = stored
        .iter()
        .filter(|(id, _)| {
            !crate::feature_table::is_requirement(id)
                && !id.starts_with('_')
                && !id.starts_with("bom.")
                && !list.clear.contains(*id)
        })
        .map(|(id, v)| (id.clone(), v.clone()))
        .chain(chosen.iter().map(|(id, v)| (id.clone(), v.clone())))
        .collect();
    let mode = if source.has_pmi(k) || unmarked_answers || preserved_mismatched_answers {
        Mode::Add
    } else {
        Mode::Replace
    };
    let mut lines = crate::writer::Lines::default();
    let mut planned_from = None;
    let mut pmi = if given.is_empty() {
        PartPmi::default()
    } else {
        let analysis_clean = if untouched {
            analysis.clone()
        } else {
            crate::api::analyse(loaded_clean).map_err(|e| whole(e.to_string()))?
        };
        let mut planned = given.clone();
        let mut lengths = Vec::new();
        for (id, change) in &list.change {
            if changes_plane_length(id, &change.to) {
                lengths
                    .push(plane_length_change(&table, &analysis, id, &change.to).map_err(whole)?);
                planned.remove(id);
            }
        }
        // The locations this list leaves general approve their dimensions, though they are
        // decided rather than given.
        let mut approving = choices.clone();
        approving.extend(
            stored
                .iter()
                .filter(|(id, _)| !list.clear.contains(*id))
                .chain(none.iter())
                .filter(|(id, value)| crate::feature_table::is_general_location(id, value))
                .map(|(id, v)| (id.clone(), v.clone())),
        );
        let (mut intent, general_approvals) = planned_intent(
            &analysis_clean,
            &table,
            &planned,
            &approving,
            !list.change.is_empty(),
        )
        .map_err(whole)?;
        intent.requirements.extend(lengths);
        let has_general_tolerance = intent.part.contains_key("general_tolerance")
            || table
                .row("part.general_tolerance")
                .is_some_and(|r| r.state == State::Stated);
        let unwritten_ids: Vec<&String> = given
            .keys()
            .filter(|id| {
                let written = general_approvals.contains(*id) || intent
                    .requirements
                    .iter()
                    .chain(&intent.general)
                    .any(|r| r.get("question").and_then(Json::as_str) == Some(id.as_str()))
                    || intent
                        .datums
                        .iter()
                        .any(|d| d.get("question") == Some(&Json::from(id.as_str())))
                    || id
                        .strip_prefix("part.")
                        .is_some_and(|key| intent.part.contains_key(key))
                    || id.strip_prefix("hole.frame:").is_some_and(|feature| {
                        given.contains_key(&format!("hole.position:{feature}"))
                    })
                    // A hole's full-thread depth is written in its thread, which the hole's
                    // function plans.
                    || id.strip_prefix("hole.full_thread:").is_some_and(|feature| {
                        let function = format!("hole.function:{feature}");
                        intent.requirements.iter().any(|r| {
                            r.get("question").and_then(Json::as_str) == Some(function.as_str())
                                && r.get("kind").and_then(Json::as_str) == Some("thread")
                        })
                    });
                let deferred_diameter = has_general_tolerance
                    && id.starts_with("diameter.fit:")
                    && given[*id] == "general";
                !(written || deferred_diameter)
            })
            .collect();
        let mut failing: Vec<Failure> = Vec::new();
        for id in unwritten_ids {
            let section = if list.change.contains_key(id) {
                "change"
            } else if list.fill.contains_key(id) {
                "fill"
            } else {
                "accept_suggestions"
            };
            // An answer that only waits on another answer is not an error: the rest saves,
            // this one stays open and is reported.
            if let Some((waits_for, what)) = waits_for(&table, &given, id) {
                lines.waiting.push(crate::writer::Waiting {
                    entry: edits::key(section, id),
                    id: id.clone(),
                    message: format!("{id}: waits for {what}"),
                    waits_for,
                });
                continue;
            }
            let why = prerequisite_guidance(&table, &given, id);
            failing.push(entry_failure(
                edits::key(section, id),
                format!(
                    "{id} with {} writes no requirement on this part as it is{why}",
                    given[id]
                ),
            ));
        }
        if !failing.is_empty() {
            return Err(failing);
        }
        let clean_before = &source.read.parts[k];
        for r in &mut intent.requirements {
            if r.get("kind").and_then(Json::as_str) == Some("size")
                && let Some(value) = r
                    .get("question")
                    .and_then(Json::as_str)
                    .and_then(|id| nominals.get(id))
                && let Some(fit) = r.get("fit").and_then(Json::as_str)
            {
                let (upper, lower) =
                    crate::standards::fit_limits(fit, *value).map_err(|e| whole(e.to_string()))?;
                r.insert("nominal".into(), Json::from(*value));
                r.insert("upper".into(), Json::from(upper));
                r.insert("lower".into(), Json::from(lower));
                if let Some(planner) = r.get_mut("planner") {
                    planner["required"]["nominal"] = Json::from(*value);
                }
            }
        }
        // A basic location the file states already, as part of a larger group (one
        // dimension to a pattern and this hole), is not stated again for one of its holes.
        let mut held = Vec::new();
        // The position itself then names no datums to locate from: its location contract keeps
        // only pitches (`crate::dimensioning`).
        for r in &mut intent.requirements {
            if r.get("kind").and_then(Json::as_str) == Some("position")
                && r.get("question").and_then(Json::as_str).is_some_and(|id| {
                    changed_items
                        .get(id)
                        .is_some_and(|items| items.iter().any(|(kind, _)| kind == "tolerances"))
                })
            {
                r.insert("locations_stated".into(), Json::Bool(true));
            }
        }
        intent.requirements.retain(|r| {
            // A position-frame change leaves the file's locating dimensions alone.
            let implicit_position_basic = r.get("kind").and_then(Json::as_str) == Some("location")
                && r.get("basic") == Some(&Json::Bool(true))
                && r.get("question").and_then(Json::as_str).is_some_and(|id| {
                    id.starts_with("hole.position:")
                        && changed_items
                            .get(id)
                            .is_some_and(|items| items.iter().any(|(kind, _)| kind == "tolerances"))
                });
            if implicit_position_basic {
                return false;
            }
            let covered = covered_by_file(r, clean_before);
            if covered {
                held.push(format!(
                    "location of {} from faces {}: the file already states it; not written again",
                    r.get("feature").and_then(Json::as_str).unwrap_or("faces"),
                    r.get("reference").map(Json::to_string).unwrap_or_default()
                ));
            }
            !covered
        });
        planned_from = Some(intent.clone());
        let mut made: Vec<Map<String, Json>> = Vec::new();
        let (mut pmi, planned) = crate::writer::part_pmi_observed(
            loaded_clean,
            &intent,
            clean_before,
            mode,
            &[],
            &mut |collection, index, r| {
                observe(collection, index, r);
                made.push(r.clone())
            },
        )
        .map_err(|e| whole(e.to_string()))?;
        let waiting = std::mem::take(&mut lines.waiting);
        lines = planned;
        lines.waiting = waiting;
        keep_untouched(
            &mut pmi,
            before,
            &changed_items,
            &nominals,
            &crate::existing::file_length_unit(loaded_clean),
        )
        .map_err(|e| whole(e.to_string()))?;
        // A change replaces its row's own items: it never adds a location dimension beside
        // one the row shares with another feature (another tool's group dimension, say).
        if mode == Mode::Add {
            let mut extra = Vec::new();
            for (id, (faces, own, shared)) in &own_locations {
                let planned = pmi
                    .dimensions
                    .iter()
                    .filter(|d| {
                        let DimensionKind::Location { from, to, .. } = &d.kind else {
                            return false;
                        };
                        [from, to].iter().any(|f| {
                            crate::existing::faces_of(&pmi, &[**f])
                                .iter()
                                .any(|x| faces.contains(x))
                        })
                    })
                    .count();
                if planned > *own && !shared.is_empty() {
                    extra.push(entry_failure(
                        edits::key("change", id),
                        format!(
                            "the new value would add a location beside one {id} shares with \
                             another feature ({}); remove that one by number first, or change \
                             it in your CAD tool",
                            shared.join("; ")
                        ),
                    ));
                }
            }
            if !extra.is_empty() {
                return Err(extra);
            }
        }
        // Only what the list names is planned, and it was validated against the table; an
        // item the plan makes that measures exactly what the file states (a planner's own
        // dimension) is not written twice.
        if mode == Mode::Add {
            for (_, what) in drop_stated(&mut pmi, clean_before, &BTreeSet::new()) {
                lines.not_written.push(format!(
                    "{what}: the file already states it; not written again"
                ));
            }
        }
        lines.not_written.extend(held);
        lines.not_written.extend(no_suggestion);
        let approved: Map<_, _> = given
            .iter()
            .filter(|(id, _)| !lines.waiting.iter().any(|w| &w.id == *id))
            .map(|(id, value)| (id.clone(), value.clone()))
            .collect();
        for id in crate::writer::unwritten_approvals(
            loaded_clean,
            &approved,
            &made,
            &pmi,
            &BTreeSet::new(),
            &intent.general,
        ) {
            lines.record_unwritten_approval(&id, &approved[&id]);
        }
        pmi
    };

    // The stored state: decided none, and the choices that are not requirements.
    let mut saved = choices;
    for id in &table.decided_none {
        if !given.contains_key(id) && !list.clear.contains(id) {
            let value = table
                .row(id)
                .and_then(|row| row.value.clone())
                .unwrap_or_else(|| none_answer(&table, id));
            saved.insert(id.clone(), value);
        }
    }
    // A none stored for a row that only requirements shared with other features state (a
    // change to none that left their dimension) is kept: once that goes, the row reads
    // decided none.
    let raw = crate::resume::answers_for(loaded)
        .map_err(|e| whole(e.to_string()))?
        .unwrap_or_default();
    for (id, value) in &raw {
        let shared_only = table.row(id).is_some_and(|row| {
            row.state == State::Stated
                && !row.requirements.is_empty()
                && row
                    .requirements
                    .iter()
                    .all(|req| shared_by_other_feature(&table, row, req))
        });
        if shared_only
            && crate::feature_table::leaves_nothing(value)
            && !given.contains_key(id)
            && !list.clear.contains(id)
        {
            saved.insert(id.clone(), value.clone());
        }
    }
    for (id, value) in &none {
        saved.insert(id.clone(), value.clone());
    }
    // Saved answers this part did not reuse are carried on, never replaced by the edit, unless
    // the edit names them.
    // (An attribute kept intact above already carries them.)
    let mut held = if preserved_mismatched_answers {
        Map::new()
    } else {
        crate::resume::held_back(loaded, &analysis)
    };
    held.retain(|id, _| {
        !saved.contains_key(id)
            && !given.contains_key(id)
            && !none.contains_key(id)
            && !list.clear.contains(id)
    });
    if !saved.is_empty() || unmarked_answers || !held.is_empty() {
        let mut payload =
            crate::resume::payload(loaded, &saved).map_err(|e| whole(e.to_string()))?;
        if !held.is_empty() {
            payload[crate::resume::UNREUSED] = Json::Object(held);
        }
        // Every stored answer that would write a requirement is one that wrote nothing (rule 2).
        let no_pmi: Vec<Json> = saved
            .iter()
            .filter(|(id, v)| {
                crate::feature_table::is_requirement(id) && !crate::feature_table::leaves_nothing(v)
            })
            .map(|(id, _)| Json::from(id.as_str()))
            .collect();
        if !no_pmi.is_empty() {
            payload[crate::feature_table::NO_PMI] = Json::Array(no_pmi);
        }
        if unmarked_answers || preserved_mismatched_answers {
            payload["pmi_scope"] = Json::String(crate::writer::PMI_PROVENANCE.into());
        }
        pmi.attributes.push(crate::resume::attribute_set(&payload));
    }
    pmi.attributes.extend_from_slice(extra);
    let retired = if preserve_history {
        Vec::new()
    } else {
        crate::characteristics::allocate(
            loaded,
            &mut pmi,
            before,
            prov,
            &original.doc,
            numbers,
            if mode == Mode::Replace && removed_numbers.is_empty() {
                crate::characteristics::Allocation::Replace
            } else {
                crate::characteristics::Allocation::Edit {
                    removed: &removed_numbers,
                    retired: &explicitly_removed,
                }
            },
        )
        .map_err(whole)?;
        // With nothing to number, the file's record is written back as it was.
        if !pmi.attributes.iter().any(record) {
            pmi.attributes
                .extend(before.attributes.iter().filter(|s| record(s)).cloned());
        }
        crate::characteristics::retired(before, prov, &original.doc, &pmi).map_err(whole)?
    };
    if !retired.is_empty() {
        lines.warnings.push(format!(
            "retired characteristic numbers: {}",
            retired
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    lines.warnings.extend(still_stated);
    if let Some(note) = analysis["resume_warning"].as_str() {
        lines.warnings.push(note.to_string());
    }
    for n in &list.items.remove {
        lines.written.push(format!("removed {n}"));
    }
    for id in &list.items.remove_ids {
        lines.written.push(format!("removed {id}"));
    }
    for (id, value) in &none {
        lines.written.push(format!(
            "{id}: decided {}",
            crate::choices::short_repr(value, 6)
        ));
    }

    // The datums the list brought for an added requirement, said as written (Save's report).
    lines.written.extend(brought);
    Ok(Prepared::Planned(Box::new(Plan {
        pmi,
        intent: planned_from,
        source,
        original,
        mode,
        keep,
        lines,
        outcome,
        retired,
    })))
}

/// A [`Plan`] written: the part's new bytes, every item it does not name kept as it was.
fn written(
    loaded: &LoadedPart,
    plan: Plan,
    extra: &[haecceity::pmi::AttributeSet],
) -> Result<Applied, Vec<Failure>> {
    let Plan {
        pmi,
        source,
        original,
        mode,
        keep,
        lines,
        outcome,
        retired,
        ..
    } = plan;
    let k = loaded.binding.part;
    let prov = &original.read.provenance.parts[k];
    let items = vec![(haecceity::pmi::PartId(k), pmi)];
    let (back, kernel) =
        write_by_modes(&source, &items, &[mode], extra).map_err(|e| whole(e.to_string()))?;
    verify(&source, &items, &[mode], &back).map_err(|e| whole(e.to_string()))?;

    // ADR P11: every item not named keeps its bytes, whoever wrote it: this part's kept items,
    // every item of the file's other parts, and every assembly-level record (decision D3: in
    // an assembly only the part edited is written; a part placed several times is one
    // definition, edited once).
    let after = haecceity::p21::Document::parse(back.clone()).map_err(|e| whole(e.to_string()))?;
    let others = original
        .read
        .provenance
        .parts
        .iter()
        .enumerate()
        .filter(|(j, _)| *j != k)
        .flat_map(|(j, p)| {
            requirements(&original.read.parts[j])
                .into_iter()
                .chain(
                    (0..original.read.parts[j].attributes.len())
                        .map(|i| ("attributes".to_string(), i)),
                )
                .flat_map(move |(c, i)| item_ids(p, &c, i).to_vec())
        });
    let touched: Vec<u64> = keep
        .iter()
        .flat_map(|(c, i)| item_ids(prov, c, *i).iter().copied())
        .chain(others)
        .chain(assembly_level(&original.doc, &original.defs))
        .filter(|&id| kept_bytes(&original.doc, id) != kept_bytes(&after, id))
        .collect::<BTreeSet<u64>>()
        .into_iter()
        .collect();
    if !touched.is_empty() {
        return Err(whole(format!(
            "the edit would change items the list does not name (#{}); nothing was written",
            touched
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(", #")
        )));
    }
    Ok(Applied {
        bytes: back,
        report: report(loaded, lines, kernel),
        outcome,
        retired,
        unchanged: false,
    })
}
