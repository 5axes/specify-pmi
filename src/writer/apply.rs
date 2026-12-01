//! Applying an edit list to a file in place (Specify 0.3.0, piece 2; ADR P11).
//!
//! A save applies an explicit list and touches only what it names: every other entity keeps
//! its bytes and its number, whoever wrote it, and a change in Specify's rules never alters a
//! file. The operations:
//!
//! - **fill** (and `accept_suggestions`): a gap's value becomes PMI, planned in add mode with
//!   the file's items fixed (its datums reused, its dimensions the planner's authorities) and
//!   never stating again what the file states;
//! - **change**: a stated feature-and-kind's requirements are taken out and its new value is
//!   planned as a fill, in one edit;
//! - **remove**: one requirement, by its characteristic number, is taken out; its
//!   feature-and-kind is a gap again unless the list also decides it none, or, removing every
//!   requirement stating it, fills it (written after the removals, #350);
//! - **none**: the feature-and-kind is recorded decided none.
//!
//! **Numbers.** A change of limits plans the same measurement, which takes its number back. A
//! change that makes it a different measurement gets a new number, and the old one is retired;
//! a removed requirement's number is retired. Retired numbers stay below the high-water mark and
//! are never reused (`characteristics::Allocation::Edit`).
//!
//! **All or nothing.** The list is validated against the file's feature table first
//! ([`crate::edits::validate`]); any failing entry refuses the whole list and nothing is written.
//! What is stored beside the PMI is only the decided-none list (and choices that are not
//! requirements, such as how holes are located) and the number history; stored answers that
//! repeat the file's PMI are dropped.
//!
//! **Assemblies** (Paul, 2026-11-21). A list applies to one part of a file of several parts,
//! or of a part placed more than once, chosen as `--part` and `open_part` choose it
//! ([`apply_bytes`]'s `part`; a [`LoadedPart`] of that part). The part is its definition: one
//! placed twice is edited once, and every placement shows it. Every other part, placement and
//! instance, their PMI and stored answers, and any assembly-level item keep their bytes
//! (decision D3); characteristic numbers are the part's own.

use std::collections::{BTreeMap, BTreeSet};

use haecceity::pmi::{DimensionKind, Mode, PartPmi, ToleranceTarget};
use serde_json::{Map, Value as Json};

use super::{Source, WriteReport, drop_stated, requirements, verify, write_by_modes};
use crate::edits::{self, EditList, Failure, Outcome};
use crate::feature_table::{FeatureTable, State};
use crate::part::{self, LoadedPart};

mod bom;
mod carry;
mod intent;
mod items;
mod pmi;
mod unchanged;
mod validate;

use bom::*;
pub(crate) use carry::{Stated, add_materials, restates};
use intent::*;
pub(crate) use items::locate;
use items::*;
use pmi::*;
pub(crate) use pmi::{Observe, Plan};
use unchanged::*;
use validate::*;

/// A list applied: the file's new bytes, and what was done.
#[derive(Clone, Debug)]
pub struct Applied {
    /// The file written (the original bytes when the list changes nothing).
    pub bytes: Vec<u8>,
    pub report: WriteReport,
    /// The list's validation against the file.
    pub outcome: Outcome,
    /// The characteristic numbers this save retired.
    pub retired: Vec<u64>,
    /// Nothing changed: the bytes are the file's own.
    pub unchanged: bool,
}

fn whole(why: impl Into<String>) -> Vec<Failure> {
    vec![Failure {
        entry: "(the whole list)".into(),
        reason: why.into(),
    }]
}

fn entry_failure(entry: String, reason: String) -> Failure {
    Failure { entry, reason }
}

/// The part's analysis and its feature table, read from the file.
fn table_of(loaded: &LoadedPart) -> Result<(Json, FeatureTable), String> {
    let analysis = crate::api::analyse(loaded).map_err(|e| e.to_string())?;
    let table = serde_json::from_value(analysis["table"].clone())
        .map_err(|e| format!("the feature table does not read: {e}"))?;
    Ok((analysis, table))
}

/// `text` (an edit list, or a 0.2 answers file) checked against `loaded`'s file, all or
/// nothing. Nothing is written.
///
/// The list is applied in memory (the same run as [`apply`]), so a list this check passes is
/// one `apply` writes, and one it refuses is refused with the same reasons.
pub fn check(loaded: &LoadedPart, text: &str) -> Outcome {
    let list = match edits::read(text) {
        Ok(list) => list,
        Err(failures) => return Outcome::malformed(failures),
    };
    let (analysis, table) = match table_of(loaded) {
        Ok(found) => found,
        Err(why) => return Outcome::malformed(whole(why)),
    };
    let (pmi_list, bom, _) = bom_edits(&list, &analysis, &table);
    let mut outcome = validated(loaded, &pmi_list, &table, &analysis, &BTreeSet::new()).1;
    outcome.failures.extend(bom.failures);
    outcome.unchanged.extend(bom.unchanged);
    outcome.entries = list.len();
    outcome.applicable = outcome.failures.is_empty();
    if outcome.failures.is_empty() {
        match apply(loaded, &list) {
            Ok(applied) => outcome.waiting = applied.report.waiting,
            Err(failures) => {
                outcome.failures = failures;
                outcome.applicable = false;
            }
        }
    }
    outcome
}

/// `text` (an edit list, or a 0.2 answers file) applied to the part `part` (None: a file of
/// one part) of the STEP `bytes`: the API the page and the bindings call.
pub fn apply_bytes(
    name: &str,
    bytes: Vec<u8>,
    part: Option<usize>,
    text: &str,
) -> Result<Applied, Vec<Failure>> {
    let list = edits::read(text)?;
    let loaded = part::File::of_bytes(std::path::Path::new(name), bytes)
        .and_then(|f| f.load(part))
        .map_err(|e| whole(e.to_string()))?;
    apply(&loaded, &list)
}

/// [`apply`], the result written to `output` (staged beside it, which is replaced only once
/// all is well; a `.gz` destination is gzipped). Nothing is written when the list is refused.
#[cfg(not(target_arch = "wasm32"))]
pub fn apply_to(
    loaded: &LoadedPart,
    list: &EditList,
    output: &std::path::Path,
) -> Result<Applied, Vec<Failure>> {
    let mut applied = apply(loaded, list)?;
    super::put(output, applied.bytes.clone()).map_err(|e| whole(e.to_string()))?;
    applied.report.output = output.to_path_buf();
    Ok(applied)
}

/// An edit list per part of the file `file`, applied in order of part index, each to the file
/// the earlier parts left, and the result written to `output` once. All or nothing: any entry
/// that cannot be applied (named with its part) writes nothing. Returns each part's result.
#[cfg(not(target_arch = "wasm32"))]
pub fn apply_parts_to(
    file: &part::File,
    lists: &std::collections::BTreeMap<usize, EditList>,
    output: &std::path::Path,
) -> Result<Vec<(usize, Applied)>, Vec<Failure>> {
    if lists.is_empty() {
        return Err(whole("no part lists to apply"));
    }
    let mut bytes = std::sync::Arc::clone(file.bytes());
    let mut current = None;
    let (mut done, mut failures) = (Vec::new(), Vec::new());
    for (&k, list) in lists {
        let file = current.as_ref().unwrap_or(file);
        let result = file
            .load(Some(k))
            .map_err(|e| whole(e.to_string()))
            .and_then(|loaded| apply(&loaded, list));
        match result {
            Ok(applied) => {
                if !applied.unchanged {
                    bytes = std::sync::Arc::new(applied.bytes.clone());
                    current = Some(
                        part::File::of_shared(file.path(), std::sync::Arc::clone(&bytes))
                            .map_err(|e| whole(e.to_string()))?,
                    );
                }
                done.push((k, applied));
            }
            Err(refused) => failures.extend(refused.into_iter().map(|mut f| {
                f.entry = format!("part {k}: {}", f.entry);
                f
            })),
        }
    }
    if !failures.is_empty() {
        return Err(failures);
    }
    super::put(output, bytes.to_vec()).map_err(|e| whole(e.to_string()))?;
    for (_, applied) in &mut done {
        applied.report.output = output.to_path_buf();
    }
    Ok(done)
}

impl Applied {
    /// The report as `write` prints it: the writer's report, with the numbers retired.
    pub fn to_dict(&self) -> Json {
        let mut out = self.report.to_dict();
        out["retired"] = Json::from(self.retired.clone());
        out["unchanged"] = Json::Bool(self.unchanged);
        out
    }
}

/// Applies `list` to `loaded`'s part, all or nothing: the whole list, or nothing and every
/// failing entry with its reason.
pub fn apply(loaded: &LoadedPart, list: &EditList) -> Result<Applied, Vec<Failure>> {
    apply_with(loaded, list, &[])
}

/// What `list` writes on `loaded`'s part, planned as [`apply`] plans it and not written: the
/// part's PMI as Save writes it, numbered, and the intent it was planned from. `analysis` is the
/// part's own ([`crate::api::analyse`]); each requirement the planner makes is passed to
/// `observe` (its collection, index and planned row). `None` when the list changes nothing.
/// A list [`apply`] refuses is refused with the same reasons. The live scene draws what Save
/// writes from it (#348).
pub(crate) fn plan(
    loaded: &LoadedPart,
    list: &EditList,
    analysis: Json,
    observe: Observe<'_>,
) -> Result<Option<Plan>, Vec<Failure>> {
    super::check_newer_schema(loaded).map_err(|e| whole(e.to_string()))?;
    let table = serde_json::from_value(analysis["table"].clone())
        .map_err(|e| whole(format!("the feature table does not read: {e}")))?;
    Ok(
        match prepared(loaded, list, None, &[], analysis, table, observe)? {
            Prepared::Unchanged(_) => None,
            Prepared::Planned(plan) => Some(*plan),
        },
    )
}

/// [`apply`], also writing `extra`: attribute sets an application carries in the file (the
/// editor's project and the record of the original, `carried::attributes`). Each replaces the
/// file's attribute sets of its name, so a payload is never carried twice; every other item is
/// left as it is. With extras the file is always written.
pub fn apply_with(
    loaded: &LoadedPart,
    list: &EditList,
    extra: &[haecceity::pmi::AttributeSet],
) -> Result<Applied, Vec<Failure>> {
    applied_with(loaded, list, None, extra)
}

/// [`apply`], with `numbers` an older revision's characteristic-number history carried onto
/// this part (`characteristics::carry_revision`, for `carry`): a requirement the history
/// names keeps its number, and its retired numbers stay retired. A file with a number history
/// of its own keeps that instead.
pub(crate) fn apply_numbered(
    loaded: &LoadedPart,
    list: &EditList,
    numbers: Option<&Map<String, Json>>,
) -> Result<Applied, Vec<Failure>> {
    applied_with(loaded, list, numbers, &[])
}

fn applied_with(
    loaded: &LoadedPart,
    list: &EditList,
    numbers: Option<&Map<String, Json>>,
    extra: &[haecceity::pmi::AttributeSet],
) -> Result<Applied, Vec<Failure>> {
    super::check_newer_schema(loaded).map_err(|e| whole(e.to_string()))?;
    let (analysis, table) = table_of(loaded).map_err(whole)?;
    if !list.fill.keys().any(|id| is_bom_id(id))
        && !list.change.keys().any(|id| is_bom_id(id))
        && !list.clear.iter().any(|id| is_bom_id(id))
        && !list.none.iter().any(|id| is_bom_id(id))
        && !list.accept_suggestions.iter().any(|id| is_bom_id(id))
        && !list.items.remove_ids.iter().any(|id| is_bom_id(id))
    {
        return applied_pmi(loaded, list, numbers, extra, analysis, table);
    }
    let (list, outcome, intent) = bom_edits(list, &analysis, &table);
    if !outcome.applicable {
        return Err(outcome.failures);
    }
    let mut applied = applied_pmi(loaded, &list, numbers, extra, analysis, table)?;
    applied.outcome.entries += outcome.entries;
    applied.outcome.unchanged.extend(outcome.unchanged);
    if let Some(intent) = intent {
        // Every record already there keeps its bytes, including native data and old overrides.
        applied.bytes = crate::bom::append(applied.bytes, &[(loaded, &intent, None)])
            .map_err(|why| whole(format!("the BOM cannot be written: {why}")))?;
        if let Some(fields) = intent.part.get("bom").and_then(Json::as_object) {
            for (key, value) in fields {
                applied.report.written.push(format!("BOM {key} {value}"));
            }
        }
        applied.unchanged = false;
    }
    Ok(applied)
}

fn report(
    loaded: &LoadedPart,
    lines: super::Lines,
    kernel: super::KernelWriteReport,
) -> WriteReport {
    WriteReport {
        output: loaded.path.clone(),
        written: lines.written,
        not_written: lines.not_written,
        waiting: lines.waiting,
        warnings: lines.warnings,
        geometry_carrier_exemptions: kernel.geometry_carrier_exemptions,
        presentation_warnings: kernel.presentation_warnings,
        preserved_normalizations: kernel.preserved_normalizations,
        retained_shared: kernel.retained_shared,
        saved_view_findings: kernel.saved_view_findings,
    }
}
