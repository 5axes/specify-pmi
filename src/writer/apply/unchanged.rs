//! Entries that leave the file as it is: restating what it states, removing what it lacks.
use super::*;

/// The requirements `id` answered `value` plans on its own (with the file's stored choices), each
/// against what the file states ([`crate::characteristics::against`]); empty when it plans none.
#[allow(clippy::too_many_arguments)]
pub(super) fn planned_states(
    loaded: &LoadedPart,
    analysis: &Json,
    choices: &Map<String, Json>,
    before: &PartPmi,
    prov: &haecceity::pmi::PartProvenance,
    source: &Source,
    id: &str,
    value: &Json,
) -> Vec<crate::characteristics::Against> {
    let mut answers = choices.clone();
    answers.insert(id.to_string(), value.clone());
    // A value the rules refuse is said by `answers_refused`.
    // Asked as the feature table asks it: the file's PMI set aside but for its datums.
    let Ok(mut intent) = crate::rules::preview(&bare(analysis), &answers) else {
        return Vec::new();
    };
    intent
        .requirements
        .retain(|r| r.get("question").and_then(Json::as_str) == Some(id));
    let asked = !intent.requirements.is_empty();
    intent
        .datums
        .retain(|d| d.get("existing") == Some(&Json::Bool(true)));
    intent.part.clear();
    let Ok((planned, _)) = crate::writer::part_pmi(loaded, &intent, before, Mode::Add, &[]) else {
        return Vec::new();
    };
    let states = crate::characteristics::against(&planned, before, prov, &source.doc);
    // The datums kept above are the file's own, so they always read as stated the same. An
    // answer the rules give requirements, none of which the plan wrote (a fit over a tapped
    // hole, the file's thread standing in Add mode), is not shown to be the file's own; nor is
    // a tolerance given to a stated length the plan no longer plans (the spindle's 8-10, its
    // 2.6-8 since decision 3), which the rules give none: it is written on the file's own
    // dimension, never "unchanged" while it would do nothing. Nor is a ± that does not read as
    // a tolerance ("±0 mm"): the change refuses it, with the reason Call Out gives.
    let toleranced = crate::rules::general_rows::is_id(id)
        && value
            .as_str()
            .is_some_and(|text| text.trim_start().starts_with('±'));
    // An added requirement the rules plan nothing for (it cites a datum there is none of) is
    // not the file's own either: it is written or refused, never named unchanged.
    if (!asked && (toleranced || super::validate::is_extra(id)))
        || (asked && states.iter().all(|(what, _)| what.starts_with("datum ")))
    {
        return Vec::new();
    }
    states
}

/// A fill or change on a stated feature-and-kind whose value is the file's own, or is written
/// otherwise than the table shows it (`tapped:M2` for the file's "internal thread"): planned
/// on its own, it changes nothing when every requirement it plans is one the file states with
/// the same value. Such entries are taken out of the list and named as unchanged, so a host
/// that re-applies the answers it stored sends nothing the file does not already say.
pub(super) fn same_as_stated(
    loaded: &LoadedPart,
    list: &mut EditList,
    table: &FeatureTable,
    analysis: &Json,
    fielded: &BTreeSet<String>,
) -> Vec<String> {
    let shown_of = |id: &str| match edits::FileState::kind(table, id) {
        Some(edits::KindState::Stated { value }) => Some(value),
        _ => None,
    };
    // The requirements the list takes out: a fill is the same only as what the file still
    // states after them. A row they take out whole is a gap the fill fills (#350).
    let removed: BTreeSet<u64> = list.items.remove.iter().map(|n| n.0).collect();
    let touched = |id: &str| {
        list.items.remove_ids.contains(id)
            || edits::FileState::numbers(table, id)
                .is_some_and(|numbers| numbers.iter().any(|n| removed.contains(n)))
    };
    let mut stated: Vec<(&'static str, String, Json)> = list
        .fill
        .iter()
        .filter(|(id, _)| !edits::removes_all_of(list, table, id))
        .filter(|(id, value)| shown_of(id).is_some_and(|shown| !edits::same_for(id, &shown, value)))
        .map(|(id, value)| ("fill", id.clone(), value.clone()))
        .collect();
    // A change to a value (not field by field) on a stated row.
    stated.extend(
        list.change
            .iter()
            .filter(|(id, change)| {
                !change.to.is_object() && !fielded.contains(*id) && shown_of(id).is_some()
            })
            .map(|(id, change)| ("change", id.clone(), change.to.clone())),
    );
    if stated.is_empty() {
        return Vec::new();
    }
    let Ok(source) = Source::of(&loaded.bytes) else {
        return Vec::new();
    };
    let k = loaded.binding.part;
    let (before, prov) = (&source.read.parts[k], &source.read.provenance.parts[k]);
    let choices: Map<String, Json> = analysis["resume"]["answers"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(id, _)| !crate::feature_table::is_requirement(id) && !id.starts_with('_'))
        .map(|(id, v)| (id.clone(), v.clone()))
        .collect();
    let unit = crate::existing::file_length_unit(loaded);
    let mut out = Vec::new();
    for (section, id, value) in stated {
        let own = section == "change"
            && shown_of(&id).is_some_and(|shown| edits::same_for(&id, &shown, &value));
        // A datum is the same only as `own` (its faces): the planner keeps only the file's
        // datums, so one on another face would plan as the file's. A setting plans nothing
        // here: a fill of it is the same only as its text, whatever its case ("Steel" for the
        // file's "steel").
        let datum = id
            .strip_prefix("datum.")
            .is_some_and(|letter| !letter.contains('.'));
        let setting = id.starts_with("part.");
        let same_text = || {
            section == "fill"
                && shown_of(&id)
                    .as_ref()
                    .and_then(Json::as_str)
                    .zip(value.as_str())
                    .is_some_and(|(a, b)| a.trim().eq_ignore_ascii_case(b.trim()))
        };
        // Some of the row's requirements removed: only what it plans against the rest counts.
        let partly = touched(&id);
        let same = !partly
            && (own
                || setting && same_text()
                || approves_general_dimension(analysis, table, &id, &value, &unit))
            || {
                // A change to a none is one.
                let changes =
                    datum || setting || section == "change" && edits::is_none_answer(&value);
                let states = if changes {
                    Vec::new()
                } else {
                    planned_states(
                        loaded, analysis, &choices, before, prov, &source, &id, &value,
                    )
                };
                !states.is_empty()
                    && states.iter().all(|(_, s)| {
                        matches!(s, Some((true, numbers))
                            if !numbers.iter().any(|n| removed.contains(n)))
                    })
            };
        if same {
            if section == "fill" {
                list.fill.remove(&id);
            } else {
                list.change.remove(&id);
            }
            out.push(edits::key(section, &id));
        }
    }
    out
}

/// A removal or clear of what the file already lacks: `items.remove` of a row that is open (a
/// gap, or decided none) or of a number the file's history retired, and `clear` of a row nothing
/// is stored for. Applied, it leaves the file as it is (removing a row leaves it open), so, as
/// [`same_as_stated`] does for a fill restating a row, it is taken out of the list and named as
/// unchanged: a host re-applying a removal it saved sends nothing. An id or number the file never
/// had, and an entry the list also addresses another way, are left for validation to judge.
pub(super) fn already_removed(
    loaded: &LoadedPart,
    list: &mut EditList,
    state: &dyn edits::FileState,
) -> Vec<String> {
    use edits::KindState::{DecidedNone, Gap};
    let mut out = Vec::new();
    let also = |list: &EditList, id: &str, verbs: &[&str]| {
        verbs.iter().any(|verb| match *verb {
            "fill" => list.fill.contains_key(id),
            "change" => list.change.contains_key(id),
            "none" => list.none.contains(id),
            "accept_suggestions" => list.accept_suggestions.contains(id),
            _ => list.clear.contains(id),
        })
    };
    let open: Vec<String> = list
        .items
        .remove_ids
        .iter()
        .filter(|id| !id.starts_with(edits::FILE_PMI) && !id.starts_with("bom."))
        .filter(|id| matches!(state.kind(id), Some(Gap { .. } | DecidedNone { .. })))
        .filter(|id| !also(list, id, &["fill", "change", "accept_suggestions", "clear"]))
        .cloned()
        .collect();
    for id in open {
        list.items.remove_ids.remove(&id);
        out.push(edits::removal_entry(&id));
    }
    let unstored: Vec<String> = list
        .clear
        .iter()
        .filter(|id| !id.starts_with("bom."))
        .filter(|id| matches!(state.kind(id), Some(Gap { .. })))
        .filter(|id| !also(list, id, &["change", "none", "accept_suggestions"]))
        .cloned()
        .collect();
    for id in unstored {
        list.clear.remove(&id);
        out.push(edits::key("clear", &id));
    }
    let missing: Vec<edits::Number> = list
        .items
        .remove
        .iter()
        .copied()
        .filter(|n| state.requirement(n.0).is_none() && !list.items.change.contains_key(n))
        .collect();
    if !missing.is_empty()
        && let Ok(source) = Source::of(&loaded.bytes)
    {
        let retired =
            crate::characteristics::retired_numbers(&source.read.parts[loaded.binding.part]);
        for n in missing.into_iter().filter(|n| retired.contains(&n.0)) {
            list.items.remove.remove(&n);
            out.push(edits::key("items.remove", &n.to_string()));
        }
    }
    out
}

/// Whether `value` is the approval of a general dimension (`length:planes:…`, `location:holes:…`)
/// the file states: the default the rules suggest for it as a measurement the file did not state
/// (its nominal with the general tolerance), where the file states that nominal. Approving it
/// writes nothing the file does not say; another tolerance is a change.
pub(super) fn approves_general_dimension(
    analysis: &Json,
    table: &FeatureTable,
    id: &str,
    value: &Json,
    unit: &haecceity::pmi::LengthUnit,
) -> bool {
    if !crate::rules::general_rows::is_id(id) {
        return false;
    }
    let Some(stated) = table
        .row(id)
        .filter(|r| r.state == State::Stated)
        .and_then(|r| r.value.as_ref())
    else {
        return false;
    };
    // As if the file stated no dimension (its general tolerance and datums kept).
    let mut open = bare(analysis);
    open["part"] = analysis["part"].clone();
    let Ok(defaults) = crate::rules::with_all_defaults(&open, &Map::new()) else {
        return false;
    };
    defaults.get(id) == Some(value)
        && crate::rules::general_rows::measure_text(value).is_some_and(|nominal| {
            stated
                .as_str()
                .is_some_and(|stated| same_length(nominal.split_whitespace().next(), stated, unit))
        })
}

/// Whether the default's nominal (millimetres) is the length the file states (in its own unit,
/// as Specify writes it: `11` for 279.4 mm in an inch file). Specify writes a length to 1e-9 of
/// the file's unit, so the two agree within that; millimetre files compare as before.
fn same_length(nominal_mm: Option<&str>, stated: &str, unit: &haecceity::pmi::LengthUnit) -> bool {
    let Some(nominal_mm) = nominal_mm else {
        return false;
    };
    if nominal_mm == stated {
        return true;
    }
    let (Ok(mm), Ok(shown)) = (nominal_mm.parse::<f64>(), stated.parse::<f64>()) else {
        return false;
    };
    let size = unit.millimetres();
    size.is_finite() && size > 0.0 && (shown * size - mm).abs() <= 1e-6 * size.max(1.0)
}
