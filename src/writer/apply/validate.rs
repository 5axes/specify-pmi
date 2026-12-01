//! Validating an edit list against the file's feature table, stored choices and limits.
use super::*;

/// What this writer cannot apply yet, whatever the file states.
pub(super) fn limits(list: &EditList) -> Vec<Failure> {
    list.items
        .change
        .keys()
        .map(|n| {
            entry_failure(
                format!("items.change[{}]", Json::String(n.to_string())),
                format!(
                    "changing a single requirement by its number is not supported yet: change \
                     its feature-and-kind (change), or remove {n} (items.remove)"
                ),
            )
        })
        .collect()
}

/// The list validated against `table`, with this writer's limits.
/// Every value the list would write or store, checked as `analyse` checks answers when it
/// reads the file back: the questions of the part with its PMI set aside but for its datums
/// (every feature-and-kind asked), given that one answer. A value they refuse ("Choose one
/// of …", "'none' is not an answer") fails its entry.
/// The part's analysis with its PMI set aside but for its datums, as the feature table asks its
/// questions (every feature-and-kind asked).
pub(super) fn bare(analysis: &Json) -> Json {
    let mut bare = analysis.clone();
    if let Some(object) = bare.as_object_mut() {
        object.remove("table");
        if let Some(existing) = object.get_mut("existing").and_then(Json::as_array_mut) {
            existing.retain(|item| item["kind"] == "datum");
        }
        // As the feature table asks them: the file's settings set aside too, so a setting
        // the list changes is asked (its answer read) as it is once the setting has gone.
        object.insert("part".into(), Json::Object(Map::new()));
        object.remove("dimensioning_stated");
        object.remove("process");
    }
    bare
}

/// A guarded change preserves the original measurement and replaces its tolerance.
pub(super) fn plane_length_change(
    table: &FeatureTable,
    analysis: &Json,
    id: &str,
    value: &Json,
) -> Result<Map<String, Json>, String> {
    // Read as Call Out reads it ("±0.05", "±0.05 mm"): one parser, one set of refusals.
    let tolerance = crate::rules::general_rows::called_out(value)
        .ok_or_else(|| format!("{id}: give a positive ± tolerance in millimetres, such as ±0.2"))?;
    let row = table
        .row(id)
        .ok_or_else(|| format!("{id}: no such plane length"))?;
    let [req] = row.requirements.as_slice() else {
        return Err(format!(
            "{id}: a tolerance change needs one stated plane length"
        ));
    };
    if req.text_only {
        return Err(format!(
            "{id}: the stated length cannot be changed without losing its qualifiers"
        ));
    }
    let item = analysis["existing"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|item| {
            item["type"] == "Location_LinearDistance"
                && item["value"].as_f64().is_some()
                && crate::rules::general_rows::plane_length_id(
                    &crate::feature_table::faces_of(item, "faces"),
                    &crate::feature_table::faces_of(item, "faces2"),
                ) == id
                && match &req.number {
                    Some(number) => item["number"]
                        .as_u64()
                        .is_some_and(|n| format!("#{n}") == *number),
                    None => item["text"] == req.text,
                }
        })
        .ok_or_else(|| format!("{id}: cannot find its measured plane supports"))?;
    Ok(Map::from_iter([
        ("kind".into(), Json::from("location")),
        ("question".into(), Json::from(id)),
        ("feature".into(), Json::from(row.feature.as_str())),
        ("reference".into(), item["faces"].clone()),
        ("faces".into(), item["faces2"].clone()),
        ("distance".into(), item["value"].clone()),
        ("upper".into(), Json::from(tolerance)),
        ("lower".into(), Json::from(-tolerance)),
    ]))
}

pub(super) fn changes_plane_length(id: &str, value: &Json) -> bool {
    id.starts_with("length:planes:")
        && value
            .as_str()
            .is_some_and(|text| text.trim_start().starts_with('±'))
}

pub(super) fn remaining_choices(analysis: &Json, clear: &BTreeSet<String>) -> Map<String, Json> {
    let mut choices = Map::new();
    if let Some(stored) = analysis["resume"]["answers"].as_object() {
        for (id, value) in stored {
            if !crate::feature_table::is_requirement(id)
                && !id.starts_with('_')
                && !clear.contains(id)
            {
                choices.insert(id.clone(), value.clone());
            }
        }
    }
    choices
}

pub(super) fn answers_refused(
    list: &EditList,
    table: &FeatureTable,
    analysis: &Json,
    unchanged: &[String],
) -> Vec<Failure> {
    let bare = bare(analysis);
    let choices = remaining_choices(analysis, &list.clear);
    // As the writer stores it: a value meaning none is stored as the row's none.
    let stored = |id: &str, value: &Json| {
        if crate::feature_table::is_none_value(value) {
            none_answer(table, id)
        } else {
            value.clone()
        }
    };
    let mut entries: Vec<(String, &str, Json)> = Vec::new();
    for (id, value) in &list.fill {
        entries.push((edits::key("fill", id), id, stored(id, value)));
    }
    for (id, change) in &list.change {
        entries.push((edits::key("change", id), id, stored(id, &change.to)));
    }
    for id in &list.none {
        entries.push((edits::key("none", id), id, none_answer(table, id)));
    }
    let choices_asked = choice_questions(table, analysis);
    let dependent = dependent_questions(list, table, analysis);
    for id in &list.accept_suggestions {
        let suggestion = table
            .row(id)
            .and_then(|r| r.suggestion.clone())
            .or_else(|| choices_asked.get(id).cloned().flatten())
            .or_else(|| dependent.get(id).cloned().flatten());
        if let Some(s) = suggestion {
            entries.push((edits::key("accept_suggestions", id), id, stored(id, &s)));
        }
    }
    entries
        .into_iter()
        .filter(|(entry, _, _)| !unchanged.contains(entry))
        .filter_map(|(entry, id, value)| {
            if list.change.contains_key(id) && changes_plane_length(id, &value) {
                return plane_length_change(table, analysis, id, &value)
                    .err()
                    .map(|why| entry_failure(entry, why));
            }
            let mut answers = choices.clone();
            answers.insert(id.to_string(), value.clone());
            let why = crate::rules::questions(&bare, &answers).err()?;
            Some(entry_failure(
                entry,
                format!(
                    "{} is not an answer to {id}: {why}",
                    crate::choices::short_repr(&value, 6)
                ),
            ))
        })
        .collect()
}

/// The `not_written` line for an accepted question Specify has no suggestion for.
pub(super) fn no_suggestion_line(id: &str) -> String {
    format!("accept_suggestions[\"{id}\"]: Specify has no suggestion for this question; answer it")
}

/// The choices the part asks that are not requirements and have no feature-table row (how holes
/// are located, `part.locating`): an edit list may fill one (validated against its options) or
/// decide it none where none is an option; it is stored beside the PMI, as it leaves none. By
/// id, with the question's default (`accept_suggestions`).
pub(super) fn choice_questions(
    table: &FeatureTable,
    analysis: &Json,
) -> BTreeMap<String, Option<Json>> {
    let stored: Map<String, Json> = analysis["resume"]["answers"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(id, _)| is_choice(table, id))
        .map(|(id, v)| (id.clone(), v.clone()))
        .collect();
    let mut choices = BTreeMap::new();
    for question in crate::rules::questions(&bare(analysis), &stored).unwrap_or_default() {
        if is_choice(table, &question.id) {
            choices.insert(question.id, question.default);
        }
    }
    choices
}

/// Whether `id` is an added requirement (`extra.<name>`): a fill of its spec adds it.
pub(super) fn is_extra(id: &str) -> bool {
    id.strip_prefix("extra.")
        .is_some_and(|name| !name.is_empty())
}

/// Whether `id` is a choice that is not a requirement and has no feature-table row.
pub(super) fn is_choice(table: &FeatureTable, id: &str) -> bool {
    !crate::feature_table::is_requirement(id)
        && !id.starts_with('_')
        && !id.starts_with("bom.")
        && table.row(id).is_none()
}

/// The file's state as an edit list sees it: the feature table; the choice questions
/// ([`choice_questions`]), each a gap that a fill, a none or its suggestion may answer, or, once
/// stored, a decision a clear takes back; and added requirements (`extra.<name>`), which a fill
/// adds, as a 0.2 answer did.
pub(super) struct WithChoices<'a> {
    table: &'a FeatureTable,
    choices: BTreeMap<String, Option<Json>>,
    stored: Map<String, Json>,
    /// Questions the part asks only given the list's other answers (a datum's runout once the
    /// datum is answered), with no row of their own: gaps, with their suggestion.
    dependent: BTreeMap<String, Option<Json>>,
}

impl edits::FileState for WithChoices<'_> {
    fn kind(&self, id: &str) -> Option<edits::KindState> {
        if is_extra(id) {
            return Some(edits::KindState::Gap { suggestion: None });
        }
        self.table.kind(id).or_else(|| {
            if is_choice(self.table, id)
                && let Some(value) = self.stored.get(id)
            {
                return Some(edits::KindState::StoredChoice {
                    value: value.clone(),
                });
            }
            self.choices
                .get(id)
                .or_else(|| self.dependent.get(id))
                .map(|default| edits::KindState::Gap {
                    suggestion: default.clone().filter(|d| !d.is_null()),
                })
        })
    }
    fn requirement(&self, number: u64) -> Option<edits::Requirement> {
        self.table.requirement(number)
    }
    fn file_item(&self, id: &str) -> bool {
        self.table.file_item(id)
    }
    fn numbers(&self, id: &str) -> Option<Vec<u64>> {
        self.table.numbers(id)
    }
}

/// Each added requirement the list fills (`extra.<name>`), planned on its own, against what the
/// file states: one the file does not state is a gap (written); one it states with the same
/// value changes nothing (`unchanged`); one it states with another value is refused, as a
/// differing fill is, unless the list also removes that requirement by number.
pub(super) fn extra_states(
    loaded: &LoadedPart,
    list: &EditList,
    analysis: &Json,
) -> Result<(Vec<Failure>, Vec<String>), String> {
    let extras: Vec<(&String, &Json)> = list.fill.iter().filter(|(id, _)| is_extra(id)).collect();
    if extras.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let source = Source::of(&loaded.bytes).map_err(|e| e.to_string())?;
    let k = loaded.binding.part;
    let before = &source.read.parts[k];
    let prov = &source.read.provenance.parts[k];
    let removed: BTreeSet<u64> = list.items.remove.iter().map(|n| n.0).collect();
    let choices: Map<String, Json> = analysis["resume"]["answers"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(id, _)| !crate::feature_table::is_requirement(id) && !id.starts_with('_'))
        .map(|(id, v)| (id.clone(), v.clone()))
        .collect();
    let mut failures = Vec::new();
    let mut unchanged = Vec::new();
    for (id, value) in extras {
        let entry = edits::key("fill", id);
        let states = planned_states(loaded, analysis, &choices, before, prov, &source, id, value);
        if states.is_empty() {
            continue;
        }
        let differing: Vec<String> = states
            .iter()
            .filter_map(|(what, state)| match state {
                Some((false, numbers)) if !numbers.iter().any(|n| removed.contains(n)) => {
                    let named: Vec<String> = numbers.iter().map(|n| format!("#{n}")).collect();
                    Some(format!("{what} ({})", named.join(", ")))
                }
                _ => None,
            })
            .collect();
        if !differing.is_empty() {
            failures.push(entry_failure(
                entry,
                format!(
                    "the file already states {} with another value; to replace it, remove it \
                     by number in the same list (items.remove)",
                    differing.join("; ")
                ),
            ));
        } else if states
            .iter()
            .all(|(_, state)| matches!(state, Some((true, _))))
        {
            unchanged.push(entry);
        }
    }
    Ok((failures, unchanged))
}

/// The questions the part asks given the list's answers (and the file's stored choices) that
/// have no feature-table row and are not choices: those asked only once another is answered.
pub(super) fn dependent_questions(
    list: &EditList,
    table: &FeatureTable,
    analysis: &Json,
) -> BTreeMap<String, Option<Json>> {
    let mut answers = remaining_choices(analysis, &list.clear);
    answers.extend(list.fill.iter().map(|(id, v)| (id.clone(), v.clone())));
    answers.extend(list.change.iter().map(|(id, c)| (id.clone(), c.to.clone())));
    for id in &list.none {
        answers.insert(id.clone(), none_answer(table, id));
    }
    // A choice accepted at its suggestion (how holes are located) is answered too.
    for (id, default) in choice_questions(table, analysis) {
        if list.accept_suggestions.contains(&id)
            && !answers.contains_key(&id)
            && let Some(default) = default
        {
            answers.insert(id, default);
        }
    }
    let mut dependent = BTreeMap::new();
    for question in crate::rules::questions(&bare(analysis), &answers).unwrap_or_default() {
        let id = &question.id;
        if table.row(id).is_none() && !is_extra(id) && !is_choice(table, id) {
            dependent.insert(question.id, question.default);
        }
    }
    dependent
}

/// The answers the list and the file's stored choices give together.
pub(super) fn list_answers(
    list: &EditList,
    table: &FeatureTable,
    analysis: &Json,
) -> Map<String, Json> {
    let mut answers = remaining_choices(analysis, &list.clear);
    answers.extend(list.fill.iter().map(|(id, v)| (id.clone(), v.clone())));
    answers.extend(list.change.iter().map(|(id, c)| (id.clone(), c.to.clone())));
    for id in &list.none {
        answers.insert(id.clone(), none_answer(table, id));
    }
    answers
}

/// An added requirement that cites a datum the file does not state, and the list does not
/// give, takes that datum's default with it (a turned part's shoulder as B, the library's
/// rule): the default is filled in the list, so it is written with the requirement. One with no
/// default is refused, saying which datum to fill: never written without the datum it is
/// measured from, nor named unchanged.
fn cited_datums(list: &mut EditList, table: &FeatureTable, analysis: &Json) -> Vec<Failure> {
    let extras: Map<String, Json> = list
        .fill
        .iter()
        .filter(|(id, _)| is_extra(id))
        .map(|(id, v)| (id.clone(), v.clone()))
        .collect();
    let Ok(letters) = crate::extras::cited(&extras) else {
        // A malformed requirement is refused with its reason by the rules.
        return Vec::new();
    };
    let in_file = |letter: &str| {
        table
            .row(&format!("datum.{letter}"))
            .is_some_and(|row| row.state == State::Stated)
    };
    let missing: Vec<&String> = letters
        .iter()
        .filter(|l| {
            let id = format!("datum.{l}");
            !in_file(l) && !list.fill.get(&id).is_some_and(crate::rules::truthy)
        })
        .collect();
    if missing.is_empty() {
        return Vec::new();
    }
    let answers = list_answers(list, table, analysis);
    let questions = crate::rules::questions(&bare(analysis), &answers).unwrap_or_default();
    let mut failures = Vec::new();
    for letter in missing {
        let id = format!("datum.{letter}");
        // Given empty, in this list or decided in the file: the person removed it.
        let removed = answers.contains_key(&id)
            || table
                .row(&id)
                .is_some_and(|row| row.state == State::DecidedNone);
        let question = questions.iter().find(|q| q.id == id);
        let default = question
            .and_then(|q| q.default.clone())
            .filter(crate::rules::truthy);
        let letter_char = letter.chars().next().unwrap_or('B');
        // Its default is the face being toleranced (asked empty for that reason, or landing on
        // a citing requirement's faces): a datum cannot be the face toleranced from it.
        let on_toleranced = question
            .is_some_and(|q| q.basis.contains(crate::rules::datums::TOLERANCED_FACE))
            // A too: Save never writes a requirement measured from itself (the plan only warns,
            // keeping A, as every frame depends on it).
            || default
                .as_ref()
                .and_then(Json::as_array)
                .is_some_and(|faces| {
                    let faces: Vec<i64> = faces.iter().filter_map(Json::as_i64).collect();
                    crate::rules::datums::toleranced_by(&extras, letter_char, &faces).is_some()
                });
        let citing: Vec<String> = extras
            .iter()
            .filter(|(_, extra)| {
                extra["datums"]
                    .as_array()
                    .is_some_and(|ds| ds.iter().any(|d| d.as_str() == Some(letter)))
            })
            .map(|(key, _)| key.clone())
            .collect();
        let reason = match default {
            // Not where the person gave it empty: a B they removed stays removed.
            Some(faces) if !removed && !on_toleranced => {
                // The datum re-plans the lengths measured from it: one this list accepts or fills
                // as the table offered it (from another face) would no longer be planned.
                let mut with_it = answers.clone();
                with_it.insert(id.clone(), faces.clone());
                let planned: BTreeMap<String, Option<Json>> =
                    crate::rules::questions(&bare(analysis), &with_it)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|q| (q.id, q.default))
                        .collect();
                // Where a length is measured from ("5.7 ±0.1 from face 13": face 13).
                let origin = |value: &Json| {
                    value
                        .as_str()
                        .and_then(|t| t.split_once(" from "))
                        .map(|(_, from)| from.trim().to_string())
                };
                // The value the list gives a row: its fill, or the suggestion it accepts.
                let given = |row: &String| {
                    list.fill.get(row).cloned().or_else(|| {
                        list.accept_suggestions
                            .contains(row)
                            .then(|| table.row(row).and_then(|r| r.suggestion.clone()))
                            .flatten()
                    })
                };
                // Re-based: no longer planned once the datum is there, or planned from another
                // origin than the one the list gives (an accepted id written from the datum).
                let rebased: Vec<&String> = list
                    .accept_suggestions
                    .iter()
                    .chain(list.fill.keys())
                    .filter(|row| {
                        // A row the file already states is not written again (the list restating
                        // it changes nothing), so the datum does not re-base it.
                        crate::rules::general_rows::is_id(row)
                            && table.row(row).is_none_or(|r| r.state != State::Stated)
                            && match planned.get(row.as_str()) {
                                None => true,
                                Some(default) => {
                                    let now = default.as_ref().and_then(origin);
                                    let was = given(row).as_ref().and_then(origin);
                                    now.is_some() && was.is_some() && now != was
                                }
                            }
                    })
                    .collect();
                if rebased.is_empty() {
                    // Accepted in the same list: its suggestion, given the list, is this default.
                    list.accept_suggestions.remove(&id);
                    list.fill.insert(id, faces);
                    continue;
                }
                let on = faces
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|f| f.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                let rows = rebased
                    .iter()
                    .map(|r| r.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "it cites datum {letter}, which the file does not state; its default (face(s) \
                     {on}) would measure {rows} from {letter}, not as this list accepts them: fill \
                     {id} in the same list with the lengths it offers"
                )
            }
            _ if on_toleranced && !removed => {
                format!("datum {letter}'s default face is the face being toleranced; choose {id}")
            }
            _ => format!(
                "it cites datum {letter}, which the file does not state; fill {id} in the same \
                 list"
            ),
        };
        for key in citing {
            failures.push(entry_failure(edits::key("fill", &key), reason.clone()));
        }
    }
    failures
}

pub(super) fn validated(
    loaded: &LoadedPart,
    list: &EditList,
    table: &FeatureTable,
    analysis: &Json,
    // The rows changed field by field: their `to` is already the answer that restates them.
    fielded: &BTreeSet<String>,
) -> (EditList, Outcome) {
    let mut list = edits::normalise(list, table);
    let cited = cited_datums(&mut list, table, analysis);
    let same = same_as_stated(loaded, &mut list, table, analysis, fielded);
    let state = WithChoices {
        table,
        dependent: dependent_questions(&list, table, analysis),
        choices: choice_questions(table, analysis),
        stored: analysis["resume"]["answers"]
            .as_object()
            .cloned()
            .unwrap_or_default(),
    };
    let done = already_removed(loaded, &mut list, &state);
    let mut outcome = edits::validate(&list, &state);
    outcome.failures.extend(cited);
    outcome.entries += same.len() + done.len();
    outcome.unchanged.extend(same);
    outcome.unchanged.extend(done);
    // A 0.2 answers file carries its face evidence: one saved on another revision of the part
    // is refused, as 0.2's write refused it ("stale answers").
    if let Some(answers) = &list.answers_file
        && answers.contains_key(crate::answer_file::META)
        && let Err(why) = crate::answer_file::check(loaded, answers)
    {
        outcome.failures.push(entry_failure(
            format!("{}.evidence", crate::answer_file::META),
            why,
        ));
    }
    if outcome.failures.is_empty() {
        outcome.failures = answers_refused(&list, table, analysis, &outcome.unchanged);
    }
    if outcome.failures.is_empty() {
        match extra_states(loaded, &list, analysis) {
            Ok((failures, unchanged)) => {
                outcome.failures.extend(failures);
                outcome.unchanged.extend(unchanged);
            }
            Err(why) => outcome
                .failures
                .push(entry_failure("(the whole list)".into(), why)),
        }
    }
    outcome.failures.extend(limits(&list));
    // An answer is written, reported as not written or waiting, refused, or the file's own
    // already. One named unchanged on a row this list takes out whole would be none of these
    // once the removals are written: refuse it rather than drop it (#350).
    for section in ["fill", "change", "accept_suggestions"] {
        for entry in &outcome.unchanged {
            let Some(id) = entry
                .strip_prefix(section)
                .and_then(|rest| rest.strip_prefix('['))
                .and_then(|rest| rest.strip_suffix(']'))
                .and_then(|id| serde_json::from_str::<String>(id).ok())
            else {
                continue;
            };
            if edits::removes_all_of(&list, &state, &id) {
                outcome.failures.push(entry_failure(
                    entry.clone(),
                    format!(
                        "the list removes every requirement stating {id}, so this answer \
                         would not be written; send it again on its own"
                    ),
                ));
            }
        }
    }
    outcome.applicable = outcome.failures.is_empty();
    (list, outcome)
}

/// An answer that records "none" for `id`: its suggestion when that is a "none", an empty list
/// for a datum or the part's notes (a list: no notes), else `"none"`. So a `"none"` given for
/// `part.notes` (the shape a host may have kept for "None needed") is stored as `[]`.
pub(super) fn none_answer(table: &FeatureTable, id: &str) -> Json {
    let row = table.row(id);
    if let Some(s) = row
        .and_then(|r| r.suggestion.clone())
        .filter(crate::feature_table::is_none_value)
        .filter(|s| !s.is_null())
    {
        return s;
    }
    if id == "part.notes" || id.strip_prefix("datum.").is_some_and(|l| !l.contains('.')) {
        Json::Array(Vec::new())
    } else {
        Json::from("none")
    }
}

/// The list with each change given field by field (`"to": {"value": 3.4}`) as the answer that
/// plans the same requirement (a tolerance's value; a fitted size's class), and the new
/// nominals, by row, that [`keep_untouched`] then gives the planned size. Field by field, only
/// `value` changes, on a row stated by one requirement that is not text only.
pub(super) fn field_changes(
    list: &EditList,
    table: &FeatureTable,
    analysis: &Json,
) -> Result<(EditList, BTreeMap<String, f64>), Vec<Failure>> {
    let mut out = list.clone();
    let mut nominals = BTreeMap::new();
    let mut failures = Vec::new();
    for (id, change) in &mut out.change {
        let Json::Object(fields) = &change.to else {
            continue;
        };
        let entry = edits::key("change", id);
        let fail = |why: String| entry_failure(entry.clone(), why);
        let value = match (fields.len(), fields.get("value").and_then(Json::as_f64)) {
            (1, Some(v)) if v > 0.0 => v,
            _ => {
                failures.push(fail(format!(
                    "a change field by field gives {{\"value\": <number>}} (the nominal of a \
                     size, or a tolerance's value), not {}",
                    change.to
                )));
                continue;
            }
        };
        let Some(row) = table.row(id).filter(|r| r.state == State::Stated) else {
            continue; // validation says why
        };
        let [req] = row.requirements.as_slice() else {
            failures.push(fail(format!(
                "{id} is stated by {} requirements; change it as a whole",
                row.requirements.len()
            )));
            continue;
        };
        if req.text_only {
            failures.push(fail(format!(
                "{id} states {}, which has parts only its text holds: it cannot be changed field \
                 by field. Change it in your CAD tool, or remove it (items.remove) and fill the \
                 gap",
                req.text
            )));
            continue;
        }
        let fit = analysis["existing"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|item| {
                let number = item["number"].as_u64().map(|n| format!("#{n}"));
                item["kind"] == "dimension"
                    && if req.number.is_some() {
                        number == req.number
                    } else {
                        item["type"] == req.r#type.as_str() && item["text"] == req.text.as_str()
                    }
            })
            .and_then(|item| item["fit"].as_str());
        let answer = if edits::answered_by_tolerance(&row.kind) && req.kind == "geometric_tolerance"
        {
            Json::from(value.to_string())
        } else if req.kind == "dimension" && req.r#type.starts_with("Size_") && fit.is_some() {
            let class = fit.unwrap_or_default();
            nominals.insert(id.clone(), value);
            match row.kind.as_str() {
                "hole.function" => Json::from(format!("fit:{class}")),
                _ => Json::from(class),
            }
        } else {
            failures.push(fail(format!(
                "{id} ({}) cannot be changed field by field: that is for a tolerance's value or \
                 a fitted size's nominal; give its new value as a whole",
                req.text
            )));
            continue;
        };
        change.to = answer;
    }
    if failures.is_empty() {
        Ok((out, nominals))
    } else {
        Err(failures)
    }
}
