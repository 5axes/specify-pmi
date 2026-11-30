//! Intent written into the STEP as AP242 semantic PMI through haecceity, and verified by reading
//! back (port of `writer.py`, and of what `requirements.py` and `merge.py` achieve).
//!
//! Each part's intent becomes one [`PartPmi`] (`part_pmi`): datums A–H on their datum
//! features (coplanar faces, or a hole's cylinders for an axis datum), sizes (an ISO 286 fit as
//! the fit, `±` as deviations and limits as limits), locations (basic, deviations or limits)
//! from the reference faces to the feature, geometric tolerances with their zone, modifier and datum system,
//! material, the general tolerance (a class, or a block as a default tolerance table and its
//! note, `tolerance_block`), threads (with their manufacturing data as a
//! user defined attribute set, upstream need U8), knurls, surface finish and the part's notes.
//! Every part is written in one `haecceity::pmi::write` edit of the file, which validates every
//! instance it makes against the AP242 schema before anything is returned.
//!
//! **Provenance.** Every authored semantic requirement carries [`PMI_PROVENANCE`] in
//! standard AP242 fields or representation descriptions. Input PMI stays unmarked; see
//! `docs/pmi-provenance.md` for the exact STEP-only reader contract.
//!
//! **Modes** (ADR P11: the file's PMI is the only copy). A bare part uses `Mode::Replace`.
//! A part with PMI, whoever wrote it, uses `Mode::Add`: every requirement in the file stays
//! as it is, and only Specify's bookkeeping (the stored answers and the characteristic-number
//! record) is replaced. A requirement the file already states (the same measurement on the
//! same faces) is not written again, whatever its value: changing it is an explicit edit.
//! Existing numbers stay; new requirements are numbered after the high-water mark. A save
//! that adds nothing keeps the file's bytes. Each assembly part follows the same rule
//! independently. Parts not selected for writing retain their PMI and answers byte for byte
//! (decision D3).
//!
//! **Notes and finish** (question Q3, decided 2026-10-09). A surface finish (`Ra 3.2`, on faces
//! or the part's default) is a surface texture in ISO 10303-1110's form, 'any process allowed'
//! (ISO 1302's basic symbol, which an unqualified `Ra 3.2` means); the part's other notes
//! (coating, heat treatment, edges) are the PMI practice's 'semantic text' on the part (§7.4),
//! each named by its kind in Python's text route ('surface treatment', 'heat treatment', 'edge
//! condition'), which specify-pmi reads. Free-text part notes use `general note` plus a
//! one-based integer `note index` in each set (see `docs/part-notes.md`).
//!
//! **Knurls** are written as AP242's `turned_knurl`, the parameters it needs beyond the intent's
//! diameter and pitch derived from the knurling standard where the intent does not state them,
//! and the warnings say so (questions Q4, Q15; `knurl`).
//!
//! **What is not written** is listed in the report's `not_written`, each saying why, never
//! dropped silently: a finish that is not `Ra <micrometres>`, and a knurl whose pattern or pitch
//! the standard does not give. So is a requirement that names no faces (`the size on
//! holes:16`), having nothing in the file to be written on; the rest of the intent is written
//! (question Q17).
//!
//! **What is not ported**, because it only works round OpenCascade: the text fixes
//! (`_drop_runout_zones`, `_type_limits`, `_simple_tolerances`, `_part_datums`), the metre
//! scale for tolerances, fits written as bare limits, one datum label per tolerance, the text
//! route for threads, knurls, notes and the general tolerance, the leaders, and `merge.py`'s
//! transplant (haecceity's add mode keeps the original bytes itself).
//!
//! **Atomic output.** The result is written beside the destination (`.name.pid.rand.part`),
//! read back from there and verified (`verify`, the stand-in for upstream need U7), and only
//! then renamed over the destination: a symbolic link is written through to its target, an
//! existing file keeps its permissions, and any failure leaves the destination and the source
//! as they were.
//!
//! **In memory.** [`write_bytes`] (one part, of a file of one part or of an assembly) and
//! [`write_parts_bytes`] (any parts of one file, an assembly's included) are the same write for a caller with no
//! filesystem (the editor's browser build): the bytes are returned rather than staged, after the
//! same verification of what was written. The file's other parts, where the writer consults
//! them, are loaded from the parts' bytes, never from a path. An unchanged resumed write
//! retains the original bytes when its complete planned PMI and stored answers match them;
//! the replacement candidate is still written and verified before that no-op is accepted.
//!
//! **Caller attributes.** [`write_bytes_with`] and [`write_parts_bytes_with`] accept extra
//! [`AttributeSet`]s, written as given and verified in the same edit as the PMI and stored
//! answers. [`write_with`] and [`write_parts_with`] do the same for a destination, including
//! `.gz`. Nonempty extras are written on one part, the one job's (a file of one part, or one
//! part of an assembly, on that part's product definition); a write of several parts of an
//! assembly with extras is refused. The stored-answers name ([`resume::NAME`])
//! is reserved for both set and item names, since resume reads items by name. Extras follow
//! the usual write mode: on a resumed part replace removes the previous attributes along with
//! the previous PMI and answers, so supply every extra wanted in the new write. Scoped Add
//! rewrites replace Specify-authored extras and retain foreign attributes. There is no
//! separate merge or update by attribute name.

use std::collections::BTreeSet;
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use haecceity::p21::{self, Attribute, Document, RawEntity};
use haecceity::pmi::write::{Mode, PresentationPolicy, differences_as_stated};
use haecceity::pmi::{
    self, Anchor, Bounds, Compartment, Datum, DatumLabel, DatumReference, DatumSystem, Decimal,
    DimTolerance, Dimension, DimensionKind, FaceIndex, Feature, FeatureId, FundamentalDeviation,
    GeneralTolerance, GeometricTolerance, Hand, Iso286Class, Length, LengthUnit, LocationKind,
    Material, NoteOwner, PartId, PartPmi, PmiRead, Ratio, SizeKind, Thread, ThreadSide,
    ToleranceGrade, ToleranceKind, ToleranceModifier, ToleranceTarget, Value, Zone, ZoneForm,
};
use haecceity::pmi::{
    AttributeSet, AttributeValue, MaterialRemoval, SurfaceTexture, SurfaceTextureParameter,
};
use haecceity::step::{PartDefinition, read_part_definitions};
use serde::Serialize;
use serde_json::{Map, Value as Json, json};

use crate::part::{self, LoadedPart};
use crate::provenance;

use crate::pyfmt;

use crate::pyjson;
use crate::resume;
use crate::rules::Intent;

pub mod apply;
#[cfg(test)]
mod tests;

/// Stable STEP authorship token. See `docs/pmi-provenance.md` for its AP242 fields.
pub const PMI_PROVENANCE: &str = provenance::MARKER;

/// A kernel compatibility exemption for a newly added private geometry endpoint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GeometryCarrierExemption {
    pub part: usize,
    pub condition: String,
    pub aspect: u64,
    pub feature: u64,
}

/// An original record whose optional normalization Add deliberately skipped.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PreservedNormalization {
    pub id: u64,
    pub normalization: String,
}

/// A kernel finding about the default Notes saved view (the kernel's finding JSON shape).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SavedViewFinding {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<usize>,
    pub ids: Vec<u64>,
    pub entity: String,
    pub detail: String,
}

#[derive(Default)]
struct KernelWriteReport {
    geometry_carrier_exemptions: Vec<GeometryCarrierExemption>,
    presentation_warnings: Vec<String>,
    preserved_normalizations: Vec<PreservedNormalization>,
    retained_shared: Vec<u64>,
    saved_view_findings: Vec<SavedViewFinding>,
}

/// An answer given in an edit that is not written yet because it waits on another answer
/// (a hole left to the general tolerance before the part states one; a position before its
/// datums exist). It stays open; a later save with the prerequisite writes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Waiting {
    /// The edit entry (`fill["hole.function:holes:9"]`).
    pub entry: String,
    /// The question id.
    pub id: String,
    /// The question ids to answer first.
    pub waits_for: Vec<String>,
    pub message: String,
}

/// What a write did (Python's `WriteReport`; `to_dict`'s keys and order).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct WriteReport {
    /// The destination as given (a symbolic link stays the link's path).
    pub output: PathBuf,
    /// One line per item written, in intent order (Python's lines).
    pub written: Vec<String>,
    /// Intent that has no place in the file yet, each saying what and why; it must reach the
    /// drawing another way.
    pub not_written: Vec<String>,
    /// Answers that only wait on another answer: not written, still open, the rest saved.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub waiting: Vec<Waiting>,
    pub warnings: Vec<String>,
    /// Actual private endpoint additions; omitted when none were needed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub geometry_carrier_exemptions: Vec<GeometryCarrierExemption>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub presentation_warnings: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub preserved_normalizations: Vec<PreservedNormalization>,
    /// Ids of auxiliary support Replace kept because PMI it could not read still uses it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub retained_shared: Vec<u64>,
    /// Why the default Notes saved view was not written, or was written with reservations.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub saved_view_findings: Vec<SavedViewFinding>,
}

impl WriteReport {
    /// Python's `to_dict`, with exemptions omitted when empty.
    pub fn to_dict(&self) -> Json {
        let mut report = json!({
            "output": self.output.to_string_lossy(),
            "written": self.written,
            "not_written": self.not_written,
            "warnings": self.warnings,
        });
        if !self.waiting.is_empty() {
            report["waiting"] = json!(self.waiting);
        }
        if !self.geometry_carrier_exemptions.is_empty() {
            report["geometry_carrier_exemptions"] = json!(self.geometry_carrier_exemptions);
        }
        if !self.presentation_warnings.is_empty() {
            report["presentation_warnings"] = json!(self.presentation_warnings);
        }
        if !self.preserved_normalizations.is_empty() {
            report["preserved_normalizations"] = json!(self.preserved_normalizations);
        }
        if !self.retained_shared.is_empty() {
            report["retained_shared"] = json!(self.retained_shared);
        }
        if !self.saved_view_findings.is_empty() {
            report["saved_view_findings"] = json!(self.saved_view_findings);
        }
        report
    }
}

/// The file written does not read back as what was written (Python's `VerificationError`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerificationError(pub String);

impl fmt::Display for VerificationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for VerificationError {}

/// Why nothing was written. The destination and the source are as they were in every case.
#[derive(Clone, Debug, PartialEq)]
pub enum WriteError {
    /// What was asked cannot be written as asked (Python's `ValueError`, with its message): the
    /// command line's exit 2, serve's `invalid`.
    Invalid(String),
    /// haecceity would not write it: an AP214/AP203 file whose instances do not all validate
    /// against AP242 (named), or an item it refuses (named). Exit 1, serve's `failed`.
    Refused(String),
    /// The file written does not read back as written. Exit 1.
    Verification(VerificationError),
    /// The file could not be read, loaded or written. Exit 1.
    Failed(String),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::Invalid(why) | WriteError::Failed(why) => f.write_str(why),
            WriteError::Refused(why) => write!(f, "haecceity will not write it: {why}"),
            WriteError::Verification(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for WriteError {}

impl From<VerificationError> for WriteError {
    fn from(e: VerificationError) -> Self {
        WriteError::Verification(e)
    }
}

fn invalid<T>(why: impl Into<String>) -> Result<T, WriteError> {
    Err(WriteError::Invalid(why.into()))
}

/// A part to write: the part, its intent, and the answers it came from (Python's `Job`).
pub type Job<'a> = (&'a LoadedPart, &'a Intent, Option<&'a Map<String, Json>>);

/// Writes `loaded` with `intent` added as AP242 to `output`, and verifies it (Python's
/// `write`). Given `answers`, stores them for resume in both Replace and Add modes.
/// Add scopes subsequent replacement to Specify's provenance-marked requirements.
#[cfg(not(target_arch = "wasm32"))]
pub fn write(
    loaded: &LoadedPart,
    intent: &Intent,
    output: &Path,
    answers: Option<&Map<String, Json>>,
) -> Result<WriteReport, WriteError> {
    write_with(loaded, intent, output, answers, &[])
}

/// [`write`] with caller attributes, following [`write_bytes_with`]'s rules. The attributes
/// are verified before the destination is replaced; a `.gz` destination is compressed as usual.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_with(
    loaded: &LoadedPart,
    intent: &Intent,
    output: &Path,
    answers: Option<&Map<String, Json>>,
    extra: &[AttributeSet],
) -> Result<WriteReport, WriteError> {
    write_parts_with(&[(loaded, intent, answers)], output, extra)
}

/// Writes each part of one file with its intent, all in one edit (Python's `write_parts`):
/// `jobs` are (part, its intent, the answers it came from). Over references, so a caller holds
/// its parts (from `part::load_all`) and composes the jobs from them.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_parts(jobs: &[Job<'_>], output: &Path) -> Result<WriteReport, WriteError> {
    write_parts_with(jobs, output, &[])
}

/// [`write_parts`] with caller attributes, following [`write_bytes_with`]'s rules. Nonempty
/// extras are written on the one part written: several parts written together with extras are
/// refused.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_parts_with(
    jobs: &[Job<'_>],
    output: &Path,
    extra: &[AttributeSet],
) -> Result<WriteReport, WriteError> {
    check_jobs(jobs)?;
    check_extra(jobs, extra)?;
    let (bytes, mut report) = write_verified(jobs, extra, Replace::Nothing)?;
    put(output, bytes)?;
    report.output = output.to_path_buf();
    Ok(report)
}

/// `bytes` written to `output`: staged and read back beside the destination, which is
/// replaced only once all is well (a symbolic link is written through, an existing file keeps
/// its permissions, a `.gz` destination is gzipped). Any failure leaves the destination as it
/// was.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn put(output: &Path, bytes: Vec<u8>) -> Result<(), WriteError> {
    let target = match std::fs::symlink_metadata(output) {
        Ok(m) if m.file_type().is_symlink() => std::fs::canonicalize(output)
            .map_err(|e| WriteError::Failed(format!("{}: {e}", output.display())))?,
        _ => output.to_path_buf(),
    };
    let Some(name) = target.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return Err(WriteError::Failed(format!(
            "{}: not a file name",
            output.display()
        )));
    };
    let staged = target.with_file_name(format!(".{name}.{}.{}.part", std::process::id(), tag()));
    let result = (|| {
        // Gzipped only when the destination is named `.gz` (a write in place to a `.gz` input
        // stays gzipped); the STEP text is verified before it is compressed.
        let bytes = if output
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("gz"))
        {
            gzip(&bytes).map_err(|e| WriteError::Failed(format!("{}: {e}", output.display())))?
        } else {
            bytes
        };
        std::fs::write(&staged, &bytes)
            .map_err(|e| WriteError::Failed(format!("{}: {e}", staged.display())))?;
        let back = std::fs::read(&staged)
            .map_err(|e| WriteError::Failed(format!("{}: {e}", staged.display())))?;
        if back != bytes {
            return Err(
                VerificationError("the file on disk is not what was written".into()).into(),
            );
        }
        if let Ok(m) = std::fs::metadata(&target) {
            std::fs::set_permissions(&staged, m.permissions())
                .map_err(|e| WriteError::Failed(format!("{}: {e}", output.display())))?;
        }
        std::fs::rename(&staged, &target)
            .map_err(|e| WriteError::Failed(format!("{}: {e}", output.display())))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    result
}

/// `bytes` gzipped, deterministically (no name, no time stamp).
#[cfg(not(target_arch = "wasm32"))]
fn gzip(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut encoder, bytes)?;
    encoder.finish()
}

/// [`write`] in memory: `loaded` (from [`part::load_bytes`] or [`part::load`]) with `intent`
/// added as AP242, verified by reading back as [`write`] verifies its file, and returned as the
/// file's bytes with the report. The bytes are those [`write`] would put in its destination;
/// the report's `output` is `loaded.path`, there being no destination. `loaded` may be a part
/// of an assembly (from [`part::File::load`]): it is written as [`write_parts_bytes`] writes it
/// alone, the file's other parts, their placements, PMI and stored answers kept as they were.
pub fn write_bytes(
    loaded: &LoadedPart,
    intent: &Intent,
    answers: Option<&Map<String, Json>>,
) -> Result<(Vec<u8>, WriteReport), WriteError> {
    write_bytes_with(loaded, intent, answers, &[])
}

/// [`write_bytes`] with extra attribute sets, written as given and verified in the same edit
/// as the PMI and stored answers. Use `AttributeSet::on = None` for attributes on the part.
/// The set name and its item names must not equal [`resume::NAME`] (`pmi-assist answers`).
///
/// Extras follow the usual replace/add mode: replacing a resumed part removes its old extras,
/// as it removes its old answers; pass every extra wanted in this write. Adding to foreign
/// PMI leaves its foreign attributes alone; scoped rewrites replace Specify-authored extras.
/// No attribute is merged or updated by name.
/// An empty slice is byte-identical to [`write_bytes`]. For a part of an assembly the extras
/// are written on that part's product definition, as its PMI is.
pub fn write_bytes_with(
    loaded: &LoadedPart,
    intent: &Intent,
    answers: Option<&Map<String, Json>>,
    extra: &[AttributeSet],
) -> Result<(Vec<u8>, WriteReport), WriteError> {
    write_parts_bytes_with(&[(loaded, intent, answers)], extra)
}

/// [`write_parts`] in memory: each part of one file with its intent, all in one edit, verified by
/// reading back as [`write_parts`] verifies its file, and returned as the file's bytes with the
/// report (its `output` the first part's `path`, there being no destination). Unlike
/// [`write_bytes`], a part of an assembly is written: the file's other parts are loaded from the
/// parts' bytes where the writer needs them. The jobs are refused as [`write_parts`] refuses
/// them.
pub fn write_parts_bytes(jobs: &[Job<'_>]) -> Result<(Vec<u8>, WriteReport), WriteError> {
    write_parts_bytes_with(jobs, &[])
}

/// [`write_parts_bytes`] with caller attributes, following [`write_bytes_with`]'s rules.
/// Nonempty extras are written on the one part written (of a file of one part or of an
/// assembly); several parts written together with extras are refused. With an empty slice,
/// assemblies work as in [`write_parts_bytes`].
pub fn write_parts_bytes_with(
    jobs: &[Job<'_>],
    extra: &[AttributeSet],
) -> Result<(Vec<u8>, WriteReport), WriteError> {
    check_jobs(jobs)?;
    check_extra(jobs, extra)?;
    write_verified(jobs, extra, Replace::Nothing)
}

/// What a write may replace of what the file states. A raw intent replaces nothing: a stated
/// general tolerance that differs from the intent's is refused (ADR P11). Only an explicit
/// change (the edit list's `change` of `part.general_tolerance`) replaces it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Replace {
    /// Nothing the file states is replaced.
    Nothing,
    /// The part's general tolerance (its classes, default tolerance tables and Specify's
    /// general tolerance note) gives way to the intent's, when the two differ (#228, "Change
    /// replaces the table"). Every other entity stays byte for byte.
    GeneralTolerance,
}

/// [`write_bytes`] for an explicit change of the part's general tolerance (#228): the file's
/// general tolerance gives way to the one `intent` gives ([`Replace::GeneralTolerance`]). For
/// the edit list's `change`; a raw intent written with [`write_bytes`] never replaces it.
pub fn write_bytes_changing_general_tolerance(
    loaded: &LoadedPart,
    intent: &Intent,
    answers: Option<&Map<String, Json>>,
) -> Result<(Vec<u8>, WriteReport), WriteError> {
    let jobs = [(loaded, intent, answers)];
    check_jobs(&jobs)?;
    write_verified(&jobs, &[], Replace::GeneralTolerance)
}

/// Reserve both names: resume reads descriptive items by name, independently of their set.
/// Extras are the one written part's: with several parts written they would have no one owner.
fn check_extra(jobs: &[Job<'_>], extra: &[AttributeSet]) -> Result<(), WriteError> {
    if extra
        .iter()
        .any(|set| [crate::bom::PROPERTY, crate::bom::HISTORY].contains(&set.name.as_str()))
    {
        return invalid("BOM attribute names are reserved; use BOM answers");
    }
    if extra.iter().any(|set| set.name == crate::process::PROPERTY) {
        return invalid(format!(
            "extra attribute set name '{}' is reserved; answer part.process",
            crate::process::PROPERTY
        ));
    }
    if extra
        .iter()
        .any(|set| set.name == crate::pmi_origin::PROPERTY)
    {
        return invalid("extra attribute set name 'specify pmi origin' is reserved");
    }
    if extra
        .iter()
        .any(|set| set.name == crate::characteristics::PROPERTY)
    {
        return invalid(format!(
            "extra attribute set name '{}' is reserved for characteristic numbers",
            crate::characteristics::PROPERTY
        ));
    }
    if extra.iter().any(|set| {
        set.name == resume::NAME || set.items.iter().any(|(name, _)| name == resume::NAME)
    }) {
        return invalid(format!(
            "extra attribute set and item names must not be '{}', reserved for stored answers",
            resume::NAME
        ));
    }
    if !extra.is_empty() && jobs.len() != 1 {
        return invalid(
            "extra attributes are written on one part: write one part of an assembly at a time",
        );
    }
    Ok(())
}

/// What [`write_parts`] and [`write_parts_bytes`] refuse before writing anything: no jobs, parts
/// of different files, a part twice, an intent not made for its part.
/// Answers saved by a newer version cannot be read here, so any write of the part would drop
/// them: refused.
pub(crate) fn check_newer_schema(loaded: &LoadedPart) -> Result<(), WriteError> {
    if let Ok(doc) = haecceity::p21::Document::parse(loaded.bytes.to_vec())
        && let Some(schema) = crate::resume::newer_schema_in(&doc, loaded.binding.part)
    {
        return invalid(crate::resume::newer_schema_message(schema));
    }
    Ok(())
}

fn check_jobs(jobs: &[Job<'_>]) -> Result<(), WriteError> {
    let Some(&(first, _, _)) = jobs.first() else {
        return invalid("nothing to write");
    };
    if jobs.iter().any(|(l, _, _)| l.path != first.path) {
        return invalid("the parts written together must be of one file");
    }
    let parts: BTreeSet<usize> = jobs.iter().map(|(l, _, _)| l.binding.part).collect();
    if parts.len() != jobs.len() {
        return invalid("a part is written once");
    }
    for (loaded, intent, answers) in jobs {
        check_newer_schema(loaded)?;
        check_binding(loaded, intent)?;
        if let Some(answers) = answers {
            crate::answer_file::check(loaded, answers).map_err(WriteError::Invalid)?;
            // A carry block applies only while its question is asked (#126). Which are asked
            // is derived from these answers on this part, never taken from the intent: only
            // when there is a block, as that needs the part's analysis.
            crate::answer_file::validate(answers).map_err(WriteError::Invalid)?;
            // D11 (#126): an answer on a feature this part does not have (a suppressed boss's)
            // names nothing the part has: it refuses the write, whatever intent is given.
            if answers.keys().any(|id| id.contains(':')) {
                let features = crate::features::recognise(loaded)
                    .ok()
                    .and_then(|fs| serde_json::to_value(fs).ok());
                if let Some(features) = features {
                    crate::input::feature_ids(Some(&features), answers)
                        .map_err(|e| WriteError::Invalid(e.to_string()))?;
                }
            }
            if !crate::answer_file::unresolved(answers).is_empty() {
                let analysis =
                    crate::api::analyse(loaded).map_err(|e| WriteError::Failed(e.to_string()))?;
                let asked = crate::rules::questions(&analysis, answers)
                    .map_err(|e| WriteError::Invalid(e.to_string()))?;
                crate::answer_file::require_resolved_where(answers, |id| {
                    asked.iter().any(|q| q.id == id)
                })
                .map_err(|e| WriteError::Invalid(e.to_string()))?;
            }
        }
    }
    Ok(())
}

/// Eight hex digits that differ between writes, for the staged file's name (Python's
/// `uuid4().hex[:8]`); nothing written depends on them.
#[cfg(not(target_arch = "wasm32"))]
fn tag() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    format!(
        "{:08x}",
        nanos ^ COUNT.fetch_add(1, Ordering::Relaxed).rotate_left(16)
    )
}

/// Python's `_check_binding`: the intent must be for these bytes, this part, its face count
/// and this loader, with Python's messages. Python compares with `==`, so `2` and `2.0` agree.
pub(crate) fn check_binding(loaded: &LoadedPart, intent: &Intent) -> Result<(), WriteError> {
    let binding = &intent.binding;
    let get = |key: &str| binding.get(key);
    if get("source_sha256") != Some(&json!(loaded.binding.source_sha256)) {
        return invalid("intent was made for a different file");
    }
    // An analysis made before parts were told apart is of a file of one part.
    let part = get("part").cloned().unwrap_or(json!(0));
    if !py_eq(&part, &json!(loaded.binding.part)) {
        return invalid(format!(
            "intent was made for part {}, not part {}",
            py_str(&part),
            loaded.binding.part
        ));
    }
    if !get("face_count").is_some_and(|v| py_eq(v, &json!(loaded.binding.face_count))) {
        return invalid("intent face count does not match the file");
    }
    // A loader change may number the faces differently for the same bytes.
    let version = get("loader_version").cloned().unwrap_or(Json::Null);
    if !py_eq(&version, &json!(loaded.binding.loader_version)) {
        return invalid(format!(
            "intent was made by loader version {}, not {}: analyse the file again",
            py_repr(&version),
            loaded.binding.loader_version
        ));
    }
    Ok(())
}

/// Python's `==` of two JSON values as far as the binding needs it: numbers by value (a bool is
/// 0 or 1), anything else structurally.
fn py_eq(a: &Json, b: &Json) -> bool {
    let num = |v: &Json| match v {
        Json::Number(n) => n.as_f64(),
        Json::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    };
    match (num(a), num(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

/// Python's `repr()` of a JSON value, for messages (`None`, `True`, `1`, `'2'`).
fn py_repr(v: &Json) -> String {
    match v {
        Json::Null => "None".into(),
        Json::Bool(true) => "True".into(),
        Json::Bool(false) => "False".into(),
        Json::Number(n) if n.is_f64() => pyfmt::repr(n.as_f64().unwrap_or(f64::NAN)),
        Json::Number(n) => n.to_string(),
        Json::String(s) => pyfmt::repr_str(s),
        Json::Array(items) => {
            let items: Vec<String> = items.iter().map(py_repr).collect();
            format!("[{}]", items.join(", "))
        }
        Json::Object(map) => {
            let items: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("{}: {}", pyfmt::repr_str(k), py_repr(v)))
                .collect();
            format!("{{{}}}", items.join(", "))
        }
    }
}

/// Python's `str()` of a JSON value: a string as it is, anything else its `repr`.
fn py_str(v: &Json) -> String {
    match v {
        Json::String(s) => s.clone(),
        other => py_repr(other),
    }
}

/// The file as read once: its document, its parts and their PMI.
struct Source {
    doc: Document,
    defs: Vec<PartDefinition>,
    read: PmiRead,
}

impl Source {
    fn of(bytes: &[u8]) -> Result<Source, WriteError> {
        let failed = |e: String| WriteError::Failed(format!("cannot read the file: {e}"));
        let defs = read_part_definitions(bytes).map_err(|e| failed(e.to_string()))?;
        let doc = Document::parse(bytes.to_vec()).map_err(|e| failed(e.to_string()))?;
        let read = crate::pmi_read::read(&doc, &defs).map_err(|e| failed(e.to_string()))?;
        if read.parts.len() != defs.len() {
            return Err(failed(format!(
                "{} parts read with PMI, {} in the file",
                read.parts.len(),
                defs.len()
            )));
        }
        Ok(Source { doc, defs, read })
    }

    /// Whether the part has PMI other than stored answers.
    fn has_pmi(&self, part: usize) -> bool {
        // Every job's part was checked against these bytes' parts; Source::of verifies the reader's part count.
        let mut p = self.read.parts[part].clone();
        p.attributes.retain(|a| !resume::is_answers(a));
        p != PartPmi::default()
    }
}

/// Every item of `pmi` but Specify's bookkeeping (the stored answers and the
/// characteristic-number record), by haecceity collection and index: what a save keeps.
fn requirements(pmi: &PartPmi) -> BTreeSet<(String, usize)> {
    let mut out: BTreeSet<(String, usize)> = [
        ("features", pmi.features.len()),
        ("datums", pmi.datums.len()),
        ("datum_targets", pmi.datum_targets.len()),
        ("dimensions", pmi.dimensions.len()),
        ("tolerances", pmi.tolerances.len()),
        ("general", pmi.general.len()),
        ("threads", pmi.threads.len()),
        ("knurls", pmi.knurls.len()),
        ("notes", pmi.notes.len()),
        ("surface_textures", pmi.surface_textures.len()),
        ("material", usize::from(pmi.material.is_some())),
    ]
    .into_iter()
    .flat_map(|(collection, len)| (0..len).map(move |i| (collection.to_string(), i)))
    .collect();
    out.extend(pmi.attributes.iter().enumerate().filter_map(|(i, set)| {
        (!resume::is_answers(set) && set.name != crate::characteristics::PROPERTY)
            .then_some(("attributes".to_string(), i))
    }));
    out
}

/// Every item of `pmi`, by haecceity collection and index, Specify's bookkeeping included: what
/// a save that only replaces the general tolerance keeps.
fn every_item(pmi: &PartPmi) -> BTreeSet<(String, usize)> {
    let mut out = requirements(pmi);
    out.extend((0..pmi.attributes.len()).map(|i| ("attributes".to_string(), i)));
    out
}

/// The requirement answers of `answers` that the plan made no PMI from, by feature and kind:
/// no requirement it made names the answer's question, and neither its PMI (`planned`) nor
/// what the file `loaded` was read from states the answer's feature-and-kind (the feature table's
/// matching, per direction for a location: a size made on a feature does not answer its
/// position). Part settings, datums' own answers, choices that are not requirements, "none"
/// answers and answers to questions not asked are not counted.
fn unwritten_approvals(
    loaded: &LoadedPart,
    answers: &Map<String, Json>,
    made: &[Map<String, Json>],
    planned: &PartPmi,
    unasked: &BTreeSet<&str>,
    general: &[Map<String, Json>],
) -> BTreeSet<String> {
    let candidates: Vec<&String> = answers
        .iter()
        .filter(|(id, value)| {
            crate::feature_table::is_requirement(id)
                && !id.starts_with("part.")
                && !id.starts_with("datum.")
                && !crate::feature_table::leaves_nothing(value)
                && !unasked.contains(id.as_str())
        })
        .map(|(id, _)| id)
        .filter(|id| {
            !made
                .iter()
                .any(|r| r.get("question").and_then(Json::as_str) == Some(id.as_str()))
        })
        .collect();
    if candidates.is_empty() {
        return BTreeSet::new();
    }
    // What the file states and what the plan made, as the feature table reads PMI.
    let recognition = loaded.recognition();
    let (mut stated, mut located) = crate::existing::read(loaded)
        .ok()
        .and_then(|reading| reading.existing_located(loaded, recognition).ok())
        .unwrap_or_default();
    let (items, facts) = crate::existing::items_of(planned, loaded, recognition);
    stated.extend(items);
    located.extend(facts);
    let features = crate::features::recognise(loaded).unwrap_or_default();
    let described: Vec<Json> = serde_json::to_value(&features)
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    candidates
        .into_iter()
        .filter(|id| {
            if crate::rules::general_rows::is_id(id) {
                // An answer from a previous save can now be stated or dormant. Only a
                // row that reached this intent could have been skipped by its writer.
                return general
                    .iter()
                    .find(|r| r.get("question").and_then(Json::as_str) == Some(id.as_str()))
                    .is_some_and(|row| {
                        !crate::feature_table::requirement_stated(
                            row, &stated, &located, &described,
                        )
                    });
            }
            let (_, feature) = crate::feature_table::kind_and_feature(id);
            let Some(f) = features.iter().find(|f| f.id == feature) else {
                return true;
            };
            let mut req = Map::new();
            req.insert("question".into(), Json::from(id.as_str()));
            req.insert("faces".into(), Json::from(f.faces.clone()));
            !crate::feature_table::requirement_stated(&req, &stated, &located, &described)
        })
        .cloned()
        .collect()
}

/// The intent's requirements a plan made PMI from.
type Made = Vec<Map<String, Json>>;

/// [`part_pmi`] in add mode (ADR P11): what the file already states stays as it is and is
/// never stated twice. A requirement of `intent` whose feature-and-kind the file states (the
/// feature table's matching: the faces it sits on and its kind, whatever its value, type or
/// reference) is left out and reported as not written; so is any item the plan makes that
/// measures exactly what `before` states.
fn part_pmi_added(
    loaded: &LoadedPart,
    intent: &Intent,
    before: &PartPmi,
) -> Result<(PartPmi, Lines, Made), WriteError> {
    let mut sources: Vec<((String, usize), Map<String, Json>)> = Vec::new();
    let (planned, full_lines) =
        part_pmi_observed(loaded, intent, before, Mode::Add, &[], &mut |c, i, r| {
            sources.push(((c.to_string(), i), r.clone()))
        })?;
    let stated: BTreeSet<String> = crate::characteristics::measures(before)
        .into_iter()
        .filter(|((collection, _), _)| *collection != "datums")
        .map(|(_, key)| key)
        .collect();
    let mut restated: std::collections::BTreeMap<(String, usize), String> =
        crate::characteristics::measures(&planned)
            .into_iter()
            .filter(|((collection, _), key)| *collection != "datums" && stated.contains(key))
            .map(|((collection, i), key)| ((collection.to_string(), i), key))
            .collect();
    // The feature table's matching of each requirement to the file's PMI.
    let (existing, located): (Vec<Json>, Vec<Json>) = crate::existing::read(loaded)
        .ok()
        .and_then(|reading| reading.existing_located(loaded, loaded.recognition()).ok())
        .unwrap_or_default();
    let features: Vec<Json> = crate::features::recognise(loaded)
        .ok()
        .and_then(|features| serde_json::to_value(features).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    // The direction each planned location measures along, from its semantic geometry.
    let directions: std::collections::BTreeMap<usize, [f64; 3]> =
        quiddity::dimensioning::located(&loaded.part, loaded.recognition(), &planned)
            .into_iter()
            .flat_map(|fact| {
                fact.by.into_iter().filter_map(move |by| match by {
                    quiddity::dimensioning::LocatedBy::Dimension(i) => Some((i, fact.direction?)),
                    _ => None,
                })
            })
            .collect();
    for (at, req) in &sources {
        // A location the planner shares across several features (one dimension from face 9
        // to holes 37, 51, 53, 54 and 56) is stated only when the file already locates every
        // feature it locates, not just the one whose requirement made it.
        let shared;
        let req = match (at.0.as_str(), planned.dimensions.get(at.1).map(|d| &d.kind)) {
            ("dimensions", Some(DimensionKind::Location { from, to, .. }))
                if req.get("kind").and_then(Json::as_str) == Some("location") =>
            {
                let mut whole = req.clone();
                let faces = |f: &FeatureId| {
                    Json::from(crate::existing::faces_in_arena(&planned.features, &[*f]))
                };
                whole.insert("faces".into(), faces(to));
                whole.insert("reference".into(), faces(from));
                if let Some(direction) = directions.get(&at.1) {
                    whole.insert("direction".into(), Json::from(direction.to_vec()));
                }
                shared = whole;
                &shared
            }
            _ => req,
        };
        if at.0 != "datums"
            && crate::feature_table::requirement_stated(req, &existing, &located, &features)
        {
            restated
                .entry(at.clone())
                .or_insert_with(|| format!("{} {}", at.0, at.1));
        }
    }
    let by_kind: BTreeSet<(String, usize)> = restated.keys().cloned().collect();
    // A requirement of the intent is left out when all it makes is stated already.
    let mut whole: Vec<(&Map<String, Json>, bool)> = Vec::new();
    for (at, req) in &sources {
        if at.0 == "datums" {
            continue;
        }
        let here = restated.contains_key(at);
        match whole.iter_mut().find(|(r, _)| *r == req) {
            Some((_, all)) => *all &= here,
            None => whole.push((req, here)),
        }
    }
    let gone: Vec<&Map<String, Json>> = whole
        .into_iter()
        .filter_map(|(r, all)| all.then_some(r))
        .collect();
    let part_finish = planned
        .surface_textures
        .iter()
        .enumerate()
        .any(|(i, t)| t.on.is_none() && restated.contains_key(&("surface_textures".into(), i)));
    let mut said = Vec::new();
    let replanned;
    let intent = if gone.is_empty() && !part_finish {
        intent
    } else {
        let mut less = intent.clone();
        let mut out = |list: &mut Vec<Map<String, Json>>| {
            list.retain(|r| {
                let drop = gone.contains(&r);
                if drop && !truthy(r.get("general")) && !intent.general.contains(r) {
                    let kind = r
                        .get("kind")
                        .and_then(Json::as_str)
                        .unwrap_or("requirement");
                    let faces = r.get("faces").map(Json::to_string).unwrap_or_default();
                    said.push(format!(
                        "{kind} on faces {faces}: the file already states it; not written again"
                    ));
                }
                !drop
            })
        };
        out(&mut less.requirements);
        out(&mut less.general);
        if part_finish && let Some(finish) = less.part.shift_remove("surface_finish") {
            said.push(format!(
                "surface finish {}: the file already states the part's finish; not written again",
                py_str(&finish)
            ));
        }
        replanned = less;
        &replanned
    };
    // The plan stays the one made for the whole intent (the dimension planner's choices must
    // not change because a requirement is already in the file); the plan without what is
    // stated says which of its lines are still written.
    let mut pmi = planned;
    let mut lines = full_lines;
    if !gone.is_empty() || part_finish {
        let (_, less) = part_pmi(loaded, intent, before, Mode::Add, &[])?;
        lines.written.retain(|line| {
            line.ends_with(" under the general tolerance") || less.written.contains(line)
        });
    }
    if let Some(at) = lines
        .written
        .iter()
        .position(|line| line.ends_with(" under the general tolerance"))
    {
        // The pre-filter count changes when an approved dimension is already
        // stated. Count the surviving writes instead of comparing report strings.
        let general = sources
            .iter()
            .filter(|(key, req)| {
                key.0 == "dimensions" && !restated.contains_key(key) && truthy(req.get("general"))
            })
            .count();
        if general == 0 {
            lines.written.remove(at);
        } else {
            lines.written[at] = general_count_line(general);
        }
    }
    lines.not_written.extend(said);
    let mut reported = BTreeSet::new();
    for (at, row) in &sources {
        if restated.contains_key(at) && (truthy(row.get("general")) || intent.general.contains(row))
        {
            reported.insert(at.clone());
            if let Some(id) = row.get("question").and_then(Json::as_str) {
                lines.answer_skips.insert(
                    id.into(),
                    "the reconciled measurement is already stated by the file".into(),
                );
            }
            lines.not_written.push(format!(
                "{}: the file already states it; not written again",
                general_dimension_label(row)
            ));
        }
    }
    for (at, what) in drop_stated(&mut pmi, before, &by_kind) {
        if !reported.contains(&at) {
            lines.not_written.push(format!(
                "{what}: the file already states it; not written again"
            ));
        }
    }
    // A note the file already holds, as written, on the part or on a feature of the same
    // faces (a part note, a thread's manufacturing data), is not written twice.
    let owner = |p: &PartPmi, on: &Option<NoteOwner>| match on {
        None => Some(Vec::new()),
        Some(NoteOwner::Feature(f)) => Some(crate::existing::faces_of(p, &[*f])),
        _ => None,
    };
    let planned_owners: Vec<_> = pmi.attributes.iter().map(|a| owner(&pmi, &a.on)).collect();
    let held = |set: &AttributeSet, on: &Option<Vec<usize>>| {
        on.is_some()
            && before.attributes.iter().any(|old| {
                old.name == set.name && old.items == set.items && owner(before, &old.on) == *on
            })
    };
    let mut gone = Vec::new();
    let mut at = 0;
    pmi.attributes.retain(|set| {
        let on = &planned_owners[at];
        at += 1;
        if !held(set, on) {
            return true;
        }
        if set.on.is_some() {
            return false;
        }
        for (kind, value) in &set.items {
            let key = crate::existing::PART_NOTES
                .iter()
                .find(|(_, k)| k == kind)
                .map_or(kind.as_str(), |(key, _)| key);
            if let AttributeValue::Text(words) = value {
                gone.push(format!("{} {words}", key.replace('_', " ")));
            }
        }
        false
    });
    for line in gone {
        lines.written.retain(|l| *l != line);
        lines.not_written.push(format!(
            "{line}: the file already states it; not written again"
        ));
    }
    // A separately approved measurement can be consolidated onto different
    // support. Check its original question against the file if we dropped it.
    let made = sources
        .into_iter()
        .filter(|(at, req)| {
            !by_kind.contains(at)
                || !req
                    .get("question")
                    .and_then(Json::as_str)
                    .is_some_and(crate::rules::general_rows::is_id)
        })
        .map(|(_, req)| req)
        .collect();
    Ok((pmi, lines, made))
}

/// Drop from `planned` every requirement that measures what `before` already states (the
/// same kind and type on the same faces and reference, whatever its value), and those `also`
/// names (whose feature-and-kind the file states), with what depends on it, and say which. The file's requirement stands (ADR P11): changing it is an explicit
/// edit, never a side effect of writing answers again.
fn drop_stated(
    planned: &mut PartPmi,
    before: &PartPmi,
    also: &BTreeSet<(String, usize)>,
) -> Vec<((String, usize), String)> {
    use pmi::{DimensionId, ToleranceId};
    let stated: BTreeSet<String> = crate::characteristics::measures(before)
        .into_iter()
        .filter(|((collection, _), _)| *collection != "datums")
        .map(|(_, key)| key)
        .collect();
    let mut drop: BTreeSet<(&'static str, usize)> = BTreeSet::new();
    let mut said = Vec::new();
    for ((collection, i), key) in crate::characteristics::measures(planned) {
        if collection != "datums"
            && (stated.contains(&key) || also.contains(&(collection.to_string(), i)))
        {
            drop.insert((collection, i));
            said.push(((collection.to_string(), i), key));
        }
    }
    if drop.is_empty() {
        return said;
    }
    // A tolerance on a dropped dimension goes with it.
    for (i, t) in planned.tolerances.iter().enumerate() {
        if let ToleranceTarget::Dimension(d) = &t.target
            && drop.contains(&("dimensions", d.0))
        {
            drop.insert(("tolerances", i));
        }
    }
    let remap = |collection: &'static str, len: usize| -> Vec<Option<usize>> {
        let mut next = 0;
        (0..len)
            .map(|i| {
                if drop.contains(&(collection, i)) {
                    None
                } else {
                    next += 1;
                    Some(next - 1)
                }
            })
            .collect()
    };
    let dims = remap("dimensions", planned.dimensions.len());
    let tols = remap("tolerances", planned.tolerances.len());
    fn kept<T>(items: Vec<T>, drop: &BTreeSet<(&str, usize)>, collection: &str) -> Vec<T> {
        items
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !drop.contains(&(collection, *i)))
            .map(|(_, item)| item)
            .collect()
    }
    planned.dimensions = kept(std::mem::take(&mut planned.dimensions), &drop, "dimensions");
    planned.tolerances = kept(std::mem::take(&mut planned.tolerances), &drop, "tolerances");
    for t in &mut planned.tolerances {
        if let ToleranceTarget::Dimension(d) = &mut t.target
            && let Some(n) = dims[d.0]
        {
            *d = DimensionId(n);
        }
    }
    planned.surface_textures = kept(
        std::mem::take(&mut planned.surface_textures),
        &drop,
        "surface_textures",
    );
    planned.threads = kept(std::mem::take(&mut planned.threads), &drop, "threads");
    planned.knurls = kept(std::mem::take(&mut planned.knurls), &drop, "knurls");
    planned
        .tolerance_relations
        .retain_mut(|r| match (tols[r.relating.0], tols[r.related.0]) {
            (Some(a), Some(b)) => {
                r.relating = ToleranceId(a);
                r.related = ToleranceId(b);
                true
            }
            _ => false,
        });
    let owner = |on: &mut Option<NoteOwner>| -> bool {
        match on {
            Some(NoteOwner::Dimension(d)) => match dims[d.0] {
                Some(n) => {
                    *d = DimensionId(n);
                    true
                }
                None => false,
            },
            Some(NoteOwner::Tolerance(t)) => match tols[t.0] {
                Some(n) => {
                    *t = ToleranceId(n);
                    true
                }
                None => false,
            },
            _ => true,
        }
    };
    planned.notes.retain_mut(|n| owner(&mut n.on));
    planned.attributes.retain_mut(|a| owner(&mut a.on));
    said
}

/// One part to write, as planned.
struct Planned<'a> {
    loaded: &'a LoadedPart,
    pmi: PartPmi,
    /// The payload stored with it, if answers are stored.
    payload: Option<Json>,
    lines: Lines,
}

/// The report's lines for one part, before any part-name prefix.
#[derive(Default)]
struct Lines {
    written: Vec<String>,
    not_written: Vec<String>,
    waiting: Vec<Waiting>,
    warnings: Vec<String>,
    conveyed_depth_spans: Vec<(DepthPlane, DepthPlane, f64)>,
    datum_sizes: BTreeSet<String>,
    answer_skips: std::collections::BTreeMap<String, String>,
}

impl Lines {
    /// Report an unwritten approval. Only deliberate datum-size omissions are decisions.
    fn record_unwritten_approval(&mut self, id: &str, answer: &Json) -> bool {
        let value = crate::choices::short_repr(answer, 6);
        let deliberate = self.datum_sizes.contains(id)
            && crate::feature_table::is_datum_size_approval(id, answer);
        if deliberate {
            self.not_written.push(format!(
                "answer {id} ({value}): approved, but nothing of its kind was written on its \
                 feature (general size on a datum's own faces); stored as decided"
            ));
        } else {
            let reason = self.answer_skips.get(id).map_or(
                "the plan supplied no writable PMI on this feature",
                String::as_str,
            );
            // A row held because it is measured from a datum's simulated plane: the answer is
            // neither written nor stored (ADR P11 keeps no answer that writes PMI), so say so.
            if reason.contains("simulated plane") {
                self.not_written.push(format!(
                    "answer {id} ({value}): NOT kept, neither written nor stored: {reason}; \
                     the row reopens open, with its suggestion"
                ));
            } else {
                self.not_written
                    .push(format!("answer {id} ({value}): {reason}; remains open"));
            }
        }
        deliberate
    }
}

fn general_size_question(row: &Map<String, Json>) -> Option<String> {
    if row.get("kind")?.as_str()? != "size" || !truthy(row.get("general")) {
        return None;
    }
    let feature = row.get("feature")?.as_str()?;
    let kind = match feature.split_once(':')?.0 {
        "turned_steps" => "diameter.fit",
        "holes" => "hole.function",
        family if family.starts_with("hole_patterns.") => "hole.function",
        _ => return None,
    };
    Some(format!("{kind}:{feature}"))
}

fn general_dimension_label(row: &Map<String, Json>) -> String {
    let faces = face_list(row.get("faces"));
    let value = |key| {
        row.get(key)
            .and_then(Json::as_f64)
            .map_or_else(|| "without a value".into(), pyfmt::g)
    };
    match row.get("kind").and_then(Json::as_str) {
        Some("size") => {
            let feature = row.get("feature").and_then(Json::as_str).unwrap_or("");
            let on = if feature.is_empty() {
                String::new()
            } else {
                format!(" on {feature}")
            };
            format!("general size {}{on} faces {faces}", value("nominal"))
        }
        Some("location") => format!(
            "general location {} to faces {faces} from faces {}",
            value("distance"),
            face_list(row.get("reference"))
        ),
        kind => format!("general {} on faces {faces}", kind.unwrap_or("row")),
    }
}

fn general_count_line(count: usize) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} dimension{plural} under the general tolerance")
}

/// The upgrade can keep a measurement but add planner metadata and round its nominal.
fn same_general_measurement(old: &Map<String, Json>, new: &Map<String, Json>) -> bool {
    let key = match old.get("kind").and_then(Json::as_str) {
        Some("size") => "nominal",
        Some("location") => "distance",
        _ => return old == new,
    };
    let same_faces = |left, right| {
        let sorted = |faces| {
            let mut ids = face_ids(faces);
            if let Some(ids) = &mut ids {
                ids.sort_unstable();
            }
            ids
        };
        sorted(old.get(left)) == sorted(new.get(right))
    };
    old.get("kind") == new.get("kind")
        && (same_faces("faces", "faces") && same_faces("reference", "reference")
            || key == "distance"
                && same_faces("faces", "reference")
                && same_faces("reference", "faces"))
        && old
            .get(key)
            .and_then(Json::as_f64)
            .zip(new.get(key).and_then(Json::as_f64))
            .is_some_and(|(a, b)| (a - b).abs() <= 0.0000005)
}

/// Writes `jobs` and verifies the result by reading it back: the file's bytes and the report
/// (its `output` the first part's path, for the caller to replace).
fn write_verified(
    jobs: &[Job<'_>],
    extra: &[AttributeSet],
    replace: Replace,
) -> Result<(Vec<u8>, WriteReport), WriteError> {
    // Every write_verified caller first rejects empty jobs; a session supplies exactly one job.
    let first = jobs[0].0;
    let bytes: &[u8] = &first.bytes;
    let original = Source::of(bytes)?;
    // ADR P11: the file's PMI is the only copy. A save never cleans and re-plans: every
    // requirement in the file stays, whoever wrote it, and what the answers add is appended
    // (Add). Only Specify's bookkeeping on a part it wrote (the stored answers and the
    // characteristic-number record) is replaced, by a scoped Add that keeps every other item.
    let mut scoped = Vec::new();
    let mut keep = std::collections::BTreeMap::new();
    // Only Specify's marked bookkeeping and legacy caller extras go. An unmarked copy of stored answers (an older
    // engine's, or another tool's) stays untouched; the payload written now carries
    // `pmi_scope`, so it is the one read. What gives way whoever wrote it (`bookkeeping`, by
    // part) is only a general tolerance the intent replaces.
    let mut bookkeeping = std::collections::BTreeMap::new();
    let mut cleaning = Vec::new();
    for (loaded, intent, _) in jobs {
        let part = loaded.binding.part;
        let resumed = resume::has_answers(loaded).map_err(|e| WriteError::Failed(e.to_string()))?;
        if resumed && original.has_pmi(part) {
            scoped.push(part);
            cleaning.push(part);
            let before = &original.read.parts[part];
            let mut kept = requirements(before);
            let provenance = &original.read.provenance.parts[part];
            // A caller marker identifies the complete replaceable payload. Older files
            // shared the regular marker with engine attributes. Preserve those unless
            // this caller explicitly supplies a replacement for the same property.
            for (i, set) in before.attributes.iter().enumerate() {
                let ids = &provenance.attributes[i];
                let replaces = extra.iter().any(|e| e.name == set.name && e.on == set.on);
                if provenance::caller_attribute(&original.doc, ids)
                    || (replaces && provenance::marked(&original.doc, ids, "attribute"))
                {
                    kept.remove(&("attributes".to_string(), i));
                }
            }
            keep.insert(part, kept);
        }
        // Only an explicit change replaces the file's general tolerance (#228: "Change
        // replaces the table"), whoever wrote it; every other item stays byte for byte. A raw
        // intent that differs is refused by `part_pmi`.
        let replaced = if replace == Replace::GeneralTolerance {
            general_giving_way(
                loaded,
                intent,
                &original.read.parts[part],
                &original.read.provenance.parts[part],
                &original.doc,
            )?
        } else {
            BTreeSet::new()
        };
        if !replaced.is_empty() {
            if !cleaning.contains(&part) {
                cleaning.push(part);
                keep.insert(part, every_item(&original.read.parts[part]));
            }
            bookkeeping.insert(part, replaced);
        }
    }
    let cleaned = if cleaning.is_empty() {
        None
    } else {
        let bytes = provenance::without_owned_except(
            &original.doc,
            &original.read,
            &cleaning,
            &keep,
            &bookkeeping,
        )
        .map_err(WriteError::Refused)?;
        Some(Source::of(&bytes)?)
    };
    let source = cleaned.as_ref().unwrap_or(&original);
    let failed = |e: crate::features::FeatureError| WriteError::Failed(e.to_string());

    if first.part_count > 1 {
        // Assembly jobs retain their per-part interview state.
        if jobs.iter().any(|(_, _, answers)| answers.is_none()) {
            return invalid("a part of an assembly is written with the answers it came from");
        }
        let stored = resume::stored(bytes);
        // A part not written now whose answers are stored is loaded from these same bytes
        // (never from the path, which an in-memory caller does not have), once for all of them.
        let mut file = None;
        let mut stale = Vec::new();
        for &k in stored.keys() {
            let current = if k >= first.part_count {
                None
            } else if let Some((l, _, _)) = jobs.iter().find(|(l, _, _)| l.binding.part == k) {
                resume::has_answers(l).map_err(failed)?.then_some(())
            } else {
                let load_failed = |e: part::LoadError| WriteError::Failed(e.to_string());
                if file.is_none() {
                    let read = part::File::of_shared(&first.path, Arc::clone(&first.bytes))
                        .map_err(load_failed)?;
                    file = Some(read);
                }
                // file was assigned Some on the immediately preceding branch when it was None.
                let l = file
                    .as_ref()
                    .expect("read above")
                    .load(Some(k))
                    .map_err(load_failed)?;
                resume::has_answers(&l).map_err(failed)?.then_some(())
            };
            if current.is_none() {
                stale.push(k.to_string());
            }
        }
        if !stale.is_empty() {
            return invalid(format!(
                "the answers stored for part(s) {} are not for this assembly's parts: it has \
                 changed since specify-pmi wrote it",
                stale.join(", ")
            ));
        }
        // Decision D3: a part with answers stored that is not written now is left as it is
        // (haecceity's replace touches only the parts written), so it need not be written
        // again with these; Python's refusal ("write them again with these") is not kept.
    }
    // A part with PMI is added to (ADR P11); a bare part, or one holding only its stored
    // answers, is written by replace. Unselected assembly parts remain untouched (D3).
    let modes: Vec<Mode> = jobs
        .iter()
        .map(|(loaded, _, _)| {
            if source.has_pmi(loaded.binding.part) {
                Mode::Add
            } else {
                Mode::Replace
            }
        })
        .collect();

    let mut planned = Vec::new();
    for (&(loaded, intent, answers), &mode) in jobs.iter().zip(&modes) {
        let mut approved_intent;
        let intent = if let Some(answers) = answers.filter(|a| a.values().any(|v| v == "general")) {
            approved_intent = intent.clone();
            for row in &mut approved_intent.general {
                if let Some(id) = general_size_question(row)
                    && answers.get(&id).is_some_and(|v| v == "general")
                {
                    row.insert("question".into(), Json::from(id));
                }
            }
            &approved_intent
        } else {
            intent
        };
        // The binding was checked against these same bytes' parts; Source::of verifies reader counts.
        let before = &source.read.parts[loaded.binding.part];
        let (mut pmi, mut lines, made) = if mode == Mode::Add {
            part_pmi_added(loaded, intent, before)?
        } else {
            let mut made = Vec::new();
            let (pmi, lines) = part_pmi_observed(
                loaded,
                intent,
                before,
                Mode::Replace,
                &[],
                &mut |_, _, r| made.push(r.clone()),
            )?;
            (pmi, lines, made)
        };
        if let Some(bom) = intent.part.get("bom").and_then(Json::as_object) {
            for (key, value) in bom {
                lines.written.push(format!("BOM {key} {value}"));
            }
        }
        let payload = match answers {
            Some(answers) => {
                let mut saved = answers.clone();
                saved.remove(crate::answer_file::META);
                saved.remove(crate::characteristics::CARRY);
                saved.remove(crate::bom::CARRY);
                saved.retain(|key, _| !key.starts_with("bom."));
                // ADR P11: only what leaves no PMI behind is stored; the file states the rest.
                // What the file stored already stays unless answered anew: leaving an answer
                // out removes nothing.
                // Read as resuming reads them (matched to today's features).
                let mut kept: Map<String, Json> = resume::answers_for(loaded)
                    .map_err(failed)?
                    .as_ref()
                    .map(|old| {
                        crate::feature_table::storable(old)
                            .into_iter()
                            .filter(|(id, _)| !id.starts_with('_') && !id.starts_with("bom."))
                            .collect()
                    })
                    .unwrap_or_default();
                // D11 (#126): an answer whose question is not asked (an `unasked` row: given
                // now, or stored and dropped on reopening) is reported in not_written and not
                // stored, so it is never carried silently.
                let unasked: std::collections::BTreeSet<&str> = intent
                    .requirements
                    .iter()
                    .filter(|r| r.get("kind").and_then(Json::as_str) == Some(crate::rules::UNASKED))
                    .filter_map(|r| r.get("answer").and_then(Json::as_str))
                    .collect();
                kept.retain(|id, _| !unasked.contains(id.as_str()));
                // P11 rule 2 stores deliberate omissions. A failed PMI approval
                // stays open, even if the planner produced no requirement for it.
                let mut nothing = BTreeSet::new();
                for id in
                    unwritten_approvals(loaded, &saved, &made, &pmi, &unasked, &intent.general)
                {
                    let answer = &saved[&id];
                    if kept.get(&id) == Some(answer)
                        && crate::feature_table::is_datum_size_approval(&id, answer)
                        && !lines.datum_sizes.contains(&id)
                    {
                        continue;
                    }
                    if lines.record_unwritten_approval(&id, answer) {
                        nothing.insert(id);
                    }
                }
                if !nothing.is_empty() {
                    let meta = saved
                        .entry(crate::answer_file::META)
                        .or_insert_with(|| Json::Object(Map::new()));
                    if let Some(meta) = meta.as_object_mut() {
                        meta.insert(
                            crate::feature_table::NO_PMI.into(),
                            Json::from(nothing.iter().cloned().collect::<Vec<_>>()),
                        );
                    }
                }
                // An answer given now replaces the stored one, whatever its value.
                let now = crate::feature_table::storable(&saved);
                for (id, value) in &saved {
                    match now.get(id).filter(|_| !unasked.contains(id.as_str())) {
                        Some(_) => {
                            kept.insert(id.clone(), value.clone());
                        }
                        None if kept.get(id) == Some(value)
                            && crate::feature_table::is_datum_size_approval(id, value) => {}
                        None => {
                            kept.shift_remove(id);
                        }
                    }
                }
                kept.shift_remove(crate::answer_file::META);
                // Every stored answer that writes a requirement is one that wrote nothing.
                let no_pmi: Vec<Json> = kept
                    .iter()
                    .filter(|(id, v)| {
                        crate::feature_table::is_requirement(id)
                            && !crate::feature_table::leaves_nothing(v)
                    })
                    .map(|(id, _)| Json::from(id.as_str()))
                    .collect();
                let saved = kept;
                let mut payload = resume::payload(loaded, &saved).map_err(failed)?;
                if !no_pmi.is_empty() {
                    payload[crate::feature_table::NO_PMI] = Json::Array(no_pmi);
                }
                // Carry blocks on questions not asked now (#126) are kept beside the answers,
                // never inside them: older builds refuse `_specify` among answers.
                let blocks = crate::answer_file::unresolved(answers);
                if !blocks.is_empty() {
                    payload[resume::UNRESOLVED] = Json::Object(blocks);
                }
                // The payload Specify writes now is the one to read when the file also holds an
                // older one it cannot replace (another tool's unmarked copy): `pmi_scope` marks
                // it, on every save, so that saves stay byte-stable.
                payload["pmi_scope"] = Json::String(PMI_PROVENANCE.into());
                pmi.attributes.push(resume::attribute_set(&payload));
                Some(payload)
            }
            _ => None,
        };
        pmi.attributes.extend_from_slice(extra);
        crate::characteristics::allocate(
            loaded,
            &mut pmi,
            &original.read.parts[loaded.binding.part],
            &original.read.provenance.parts[loaded.binding.part],
            &original.doc,
            answers,
            if mode == Mode::Replace {
                crate::characteristics::Allocation::Replace
            } else {
                crate::characteristics::Allocation::Add
            },
        )
        .map_err(WriteError::Invalid)?;
        // The number record was taken off with the stored answers; with nothing new to
        // number, the file's record is written back as it was.
        let property = |set: &AttributeSet| set.name == crate::characteristics::PROPERTY;
        if scoped.contains(&loaded.binding.part) && !pmi.attributes.iter().any(property) {
            pmi.attributes.extend(
                original.read.parts[loaded.binding.part]
                    .attributes
                    .iter()
                    .filter(|set| property(set))
                    .cloned(),
            );
        }
        if mode == Mode::Replace || scoped.contains(&loaded.binding.part) {
            let mut retired = crate::characteristics::retired(
                &original.read.parts[loaded.binding.part],
                &original.read.provenance.parts[loaded.binding.part],
                &original.doc,
                &pmi,
            )
            .map_err(WriteError::Invalid)?;
            if scoped.contains(&loaded.binding.part) {
                let foreign = crate::characteristics::read_parsed(
                    &source.doc,
                    before,
                    &source.read.provenance.parts[loaded.binding.part],
                );
                retired.retain(|n| !foreign.iter().any(|c| c.number == *n));
            }
            if !lines.conveyed_depth_spans.is_empty() {
                for c in crate::characteristics::read_parsed(
                    &original.doc,
                    &original.read.parts[loaded.binding.part],
                    &original.read.provenance.parts[loaded.binding.part],
                ) {
                    if retired.contains(&c.number)
                        && c.r#type == "Location_LinearDistance"
                        && let (Some(from), Some(to)) = (
                            DepthPlane::of(&loaded.part, &c.reference),
                            DepthPlane::of(&loaded.part, &c.faces),
                        )
                        && lines.conveyed_depth_spans.iter().any(|(a, b, _)| {
                            a.same(&from) && b.same(&to) || a.same(&to) && b.same(&from)
                        })
                    {
                        lines.warnings.push(format!("retired characteristic {}: legacy General plane span is conveyed by straight depth", c.number));
                    }
                }
            }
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
        }
        planned.push(Planned {
            loaded,
            pmi,
            payload,
            lines,
        });
    }

    let items: Vec<(PartId, PartPmi)> = planned
        .iter()
        .map(|p| (PartId(p.loaded.binding.part), p.pmi.clone()))
        .collect();
    let (back, kernel_report) = write_by_modes(source, &items, &modes, extra)?;
    verify(source, &items, &modes, &back)?;
    let stored = resume::stored(&back);
    for p in &planned {
        let k = p.loaded.binding.part;
        if let Some(payload) = &p.payload
            && stored.get(&k).map(|m| Json::Object(m.clone())).as_ref() != Some(payload)
        {
            return Err(VerificationError(format!(
                "the answers stored for part {k} do not read back"
            ))
            .into());
        }
    }

    // A no-op on a resumed file should keep its bytes, including entity numbers and datum
    // presentation. haecceity replaces equivalent PMI with freshly numbered instances. The
    // candidate above was still written and fully verified; keep the original only when
    // every planned part (including caller attributes and the exact answers payload) already
    // states precisely that candidate. Changed/removed notes or answers take the edit path.
    let unchanged = modes.iter().all(|m| *m == Mode::Replace)
        && planned.iter().all(|p| p.payload.is_some())
        && items.iter().all(|(part, pmi)| {
            // items is mapped from the same validated session bindings used to plan the writes above.
            differences_as_stated(&source.read.parts[part.0], pmi).is_empty()
                && provenance::all(
                    &source.read.parts[part.0],
                    &source.read.provenance.parts[part.0],
                    &source.doc,
                )
        });
    // ADR P11: a save whose result states exactly what the file did (the same PMI, answers
    // and number history: nothing was added) keeps the file's bytes, whatever mix of Add and
    // Replace parts it wrote (a part written by Replace keeps them only when all its items
    // carry their provenance, as above).
    let adds_nothing = !unchanged
        && Source::of(&back).is_ok_and(|after| {
            items.iter().zip(&modes).all(|((part, _), mode)| {
                differences_as_stated(&original.read.parts[part.0], &after.read.parts[part.0])
                    .is_empty()
                    && (*mode == Mode::Add
                        || provenance::all(
                            &original.read.parts[part.0],
                            &original.read.provenance.parts[part.0],
                            &original.doc,
                        ))
            })
        });
    let unchanged = unchanged || adds_nothing;
    let back = if unchanged { bytes.to_vec() } else { back };
    let back = if jobs
        .iter()
        .any(|(_, intent, _)| intent.part.contains_key("bom"))
    {
        let back = crate::bom::append(back, jobs).map_err(WriteError::Invalid)?;
        // The append checks original candidate records, schema, fields and history.
        // A no-op has already verified its replacement candidate above.
        if !unchanged {
            verify(source, &items, &modes, &back)?;
        }
        back
    } else {
        back
    };

    // Unchanged PMI keeps the original records instead of the verified replacement candidate.
    // Drop all kernel edit diagnostics: no candidate carriers or presentation were emitted.
    let kernel_report = if unchanged {
        KernelWriteReport::default()
    } else {
        kernel_report
    };
    // In an assembly written together, each line says which part it is of.
    let mut report = WriteReport {
        output: first.path.clone(),
        written: Vec::new(),
        not_written: Vec::new(),
        waiting: Vec::new(),
        warnings: Vec::new(),
        geometry_carrier_exemptions: kernel_report.geometry_carrier_exemptions,
        presentation_warnings: kernel_report.presentation_warnings,
        preserved_normalizations: kernel_report.preserved_normalizations,
        retained_shared: kernel_report.retained_shared,
        saved_view_findings: kernel_report.saved_view_findings,
    };
    for p in planned {
        let prefix = if jobs.len() > 1 {
            if p.loaded.name.is_empty() {
                format!("part {}: ", p.loaded.binding.part)
            } else {
                format!("{}: ", p.loaded.name)
            }
        } else {
            String::new()
        };
        let with = |lines: Vec<String>| lines.into_iter().map(|l| format!("{prefix}{l}"));
        report.written.extend(with(p.lines.written));
        report.not_written.extend(with(p.lines.not_written));
        report.warnings.extend(with(p.lines.warnings));
    }
    Ok((back, report))
}

/// The file `source` with `items` written, each part by its mode in `modes` (in the same order):
/// one haecceity edit when every part has the same mode, else the parts written by replace
/// first and then, on that file, the parts written by add (haecceity's write takes one mode per
/// edit). A part not written is untouched by either.
fn write_by_modes(
    source: &Source,
    items: &[(PartId, PartPmi)],
    modes: &[Mode],
    extra: &[AttributeSet],
) -> Result<(Vec<u8>, KernelWriteReport), WriteError> {
    let policy = PresentationPolicy::RemovePresentation;
    let refused = |e: pmi::write::WriteError| match e {
        pmi::write::WriteError::Edition { .. }
        | pmi::write::WriteError::Refused(_)
        | pmi::write::WriteError::AddPreservation { .. } => WriteError::Refused(e.to_string()),
        pmi::write::WriteError::Invalid { .. } => WriteError::Invalid(e.to_string()),
        other => WriteError::Failed(format!("haecceity could not write the PMI: {other}")),
    };
    let defs = source.defs.as_slice();
    // The file written so far, when an edit has been applied.
    let mut written: Option<Vec<u8>> = None;
    let mut report = KernelWriteReport::default();
    for mode in [Mode::Replace, Mode::Add] {
        let these: Vec<(PartId, PartPmi)> = items
            .iter()
            .zip(modes)
            .filter(|&(_, &m)| m == mode)
            .map(|(item, _)| item.clone())
            .collect();
        if these.is_empty() {
            continue;
        }
        // The replace edit leaves every part's geometry, and so `defs`, as it was.
        let parsed = match written.take() {
            Some(bytes) => Some(Document::parse(bytes).map_err(|e| {
                WriteError::Failed(format!("cannot read the file written by replace: {e}"))
            })?),
            None => None,
        };
        let current = parsed.as_ref().unwrap_or(&source.doc);
        let stripped = if mode == Mode::Replace {
            let parts: Vec<_> = these
                .iter()
                .map(|(id, _)| source.read.provenance.parts[id.0].clone())
                .collect();
            let edit = provenance::before_replace(current, &parts);
            let unnumbered = current
                .apply(&crate::characteristics::before_replace(current, &parts))
                .map_err(|e| WriteError::Failed(e.to_string()))?;
            let current =
                Document::parse(unnumbered.bytes).map_err(|e| WriteError::Failed(e.to_string()))?;
            Some(
                Document::parse(
                    current
                        .apply(&edit)
                        .map_err(|e| WriteError::Failed(e.to_string()))?
                        .bytes,
                )
                .map_err(|e| WriteError::Failed(e.to_string()))?,
            )
        } else {
            None
        };
        let current = stripped.as_ref().unwrap_or(current);
        // Edition 1 excludes sizes/tolerances from characterized_definition. Upgrade
        // only the header, using the lossless editor; original entity records stay intact.
        let schemas = current
            .file_schema()
            .map_err(|e| WriteError::Failed(e.to_string()))?;
        let upgrade = these.iter().any(|(_, p)| {
            p.attributes
                .iter()
                .any(|a| a.name == crate::pmi_origin::PROPERTY)
        }) && schemas
            .first()
            .and_then(|s| haecceity::express::edition(s))
            .is_some_and(|e| e.type_decl("characterized_item").is_none());
        let upgraded = if upgrade {
            let mut edit = haecceity::p21::Edit::new();
            edit.set_file_schema(vec![haecceity::express::TARGET_SCHEMA.into()]);
            Some(
                Document::parse(
                    current
                        .apply(&edit)
                        .map_err(|e| WriteError::Failed(e.to_string()))?
                        .bytes,
                )
                .map_err(|e| WriteError::Failed(e.to_string()))?,
            )
        } else {
            None
        };
        let current = upgraded.as_ref().unwrap_or(current);
        let (mut edit, kernel_report) =
            pmi::write(current, defs, &these, mode, policy).map_err(refused)?;
        report.geometry_carrier_exemptions.extend(
            kernel_report
                .geometry_carrier_exemptions
                .iter()
                .map(|e| GeometryCarrierExemption {
                    part: e.part.0,
                    condition: e.condition.into(),
                    aspect: e.aspect,
                    feature: e.feature,
                }),
        );
        report
            .presentation_warnings
            .extend(kernel_report.presentation_warnings);
        report.preserved_normalizations.extend(
            kernel_report
                .preserved_normalizations
                .into_iter()
                .map(|(id, normalization)| PreservedNormalization {
                    id,
                    normalization: normalization.into(),
                }),
        );
        report.retained_shared.extend(kernel_report.retained_shared);
        report
            .saved_view_findings
            .extend(
                kernel_report
                    .saved_view_findings
                    .iter()
                    .map(|f| SavedViewFinding {
                        kind: f.kind.as_str().into(),
                        part: f.part.map(|p| p.0),
                        ids: f.ids.clone(),
                        entity: f.entity.clone(),
                        detail: f.detail.clone(),
                    }),
            );
        // AddPreservation is a refusal, never a reason to retry with Replace:
        // Replace would re-author the caller's foreign PMI.
        // Python's own form of stored answers is not PMI haecceity reads (it reports it as
        // not modelled and keeps it), so a replace, or an add that stores answers anew, takes
        // it out here: the answers stored now are the only ones. An unmarked copy in
        // haecceity's form (a user defined attribute) is not Python's and stays untouched;
        // the payload written now is the one read (`pmi_scope`).
        for (part, pmi) in &these {
            if mode == Mode::Replace || pmi.attributes.iter().any(resume::is_answers) {
                // these retains the same validated part ids; edits do not change geometry or definitions.
                for id in python_answers(current, &defs[part.0]) {
                    edit.remove(id);
                }
            }
        }
        let applied = current
            .apply(&edit)
            .map_err(|e| WriteError::Failed(format!("haecceity could not apply the edit: {e}")))?;
        let after =
            Document::parse(applied.bytes).map_err(|e| WriteError::Failed(e.to_string()))?;
        let mut caller_links = BTreeSet::new();
        if !extra.is_empty() {
            let read = crate::pmi_read::read(&after, defs)
                .map_err(|e| WriteError::Failed(e.to_string()))?;
            for (part, _) in &these {
                let attributes = &read.parts[part.0].attributes;
                let provenance = &read.provenance.parts[part.0].attributes;
                for (set, ids) in attributes.iter().zip(provenance) {
                    if extra
                        .iter()
                        .any(|e| e.name == set.name && e.items == set.items)
                    {
                        caller_links.extend(ids.iter().copied().filter(|&id| {
                            current.get(id).is_none()
                                && matches!(after.get(id), Some(p21::RawEntity::Simple { name, .. })
                                    if name == "PROPERTY_DEFINITION_REPRESENTATION")
                        }));
                    }
                }
            }
        }
        let mut marker_edit = provenance::mark_new(current, &after, &caller_links);
        name_depth_points(current, &after, defs, &mut marker_edit)?;
        let marked = after
            .apply(&marker_edit)
            .map_err(|e| WriteError::Failed(format!("cannot mark written PMI: {e}")))?;
        let marked =
            Document::parse(marked.bytes).map_err(|e| WriteError::Failed(e.to_string()))?;
        let numbers =
            crate::characteristics::annotate(current, &marked, defs).map_err(WriteError::Failed)?;
        written = Some(
            marked
                .apply(&numbers)
                .map_err(|e| WriteError::Failed(e.to_string()))?
                .bytes,
        );
    }
    // jobs is checked nonempty and every edit group assigns written before reaching this return.
    Ok((written.expect("at least one part is written"), report))
}

/// The pinned kernel has no feature-name field. Find our newly written depth
/// endpoints through their dimension plans and provenance, without embedding a
/// private discovery tag in the STEP geometry.
fn name_depth_points(
    before: &Document,
    after: &Document,
    defs: &[PartDefinition],
    edit: &mut p21::Edit,
) -> Result<(), WriteError> {
    if !after.iter().any(|(id, e)| {
        before.get(id).is_none()
            && matches!(e,RawEntity::Simple{name,..} if name=="DERIVED_SHAPE_ASPECT")
    }) {
        return Ok(());
    }
    let read = crate::pmi_read::read(after, defs).map_err(|e| WriteError::Failed(e.to_string()))?;
    fn points(p: &PartPmi, f: FeatureId, out: &mut BTreeSet<usize>) {
        match &p.features[f.0] {
            Feature::Group { members, .. } => {
                for &m in members {
                    points(p, m, out);
                }
            }
            Feature::Derived {
                geometry: Some(g), ..
            } if p.derived_geometry[g.0].supplemental.iter().any(|g| {
                p.geometry[g.0]
                    .item
                    .leaves
                    .iter()
                    .any(|(name, _)| name == "CARTESIAN_POINT")
            }) =>
            {
                out.insert(f.0);
            }
            _ => {}
        }
    }
    for (part, p) in read.parts.iter().enumerate() {
        let mut endpoints = BTreeSet::new();
        for a in p
            .attributes
            .iter()
            .filter(|a| a.name == "specify dimension plan")
        {
            let Some(NoteOwner::Dimension(d)) = a.on else {
                continue;
            };
            let Some(plan) = a.items.iter().find_map(|(k, v)| match v {
                AttributeValue::Text(s) if k == "requirement" => {
                    serde_json::from_str::<crate::dimensioning::Planned>(s).ok()
                }
                _ => None,
            }) else {
                continue;
            };
            if !crate::dimensioning::is_straight_depth(&plan.required.kind) {
                continue;
            }
            if let DimensionKind::Location { from, to, .. } = p.dimensions[d.0].kind {
                points(p, from, &mut endpoints);
                points(p, to, &mut endpoints);
            }
        }
        for f in endpoints {
            for &id in &read.provenance.parts[part].features[f] {
                if before.get(id).is_some() {
                    continue;
                }
                let Some(RawEntity::Simple {
                    name, attributes, ..
                }) = after.get(id)
                else {
                    continue;
                };
                if name == "DERIVED_SHAPE_ASPECT"
                    && attributes.first() == Some(&Attribute::String(String::new()))
                {
                    let mut record = after.get(id).unwrap().clone();
                    if let RawEntity::Simple { attributes, .. } = &mut record {
                        attributes[0] = Attribute::String("axis point".into());
                    }
                    edit.replace(id, record);
                }
            }
        }
    }
    Ok(())
}

/// The instances of Python's form of stored answers on `part` (`PROPERTY_DEFINITION('pmi-assist
/// answers', ..., #pd)`, its `PROPERTY_DEFINITION_REPRESENTATION`, the representation and its
/// item), where nothing else refers to them.
fn python_answers(doc: &Document, part: &PartDefinition) -> Vec<u64> {
    let simple = |id: u64| match doc.get(id) {
        Some(RawEntity::Simple {
            name, attributes, ..
        }) => Some((name.as_str(), attributes.as_slice())),
        _ => None,
    };
    let mut out = Vec::new();
    for &pdef in doc.referrers(part.product_definition) {
        let Some(("PROPERTY_DEFINITION", [Attribute::String(n), d, Attribute::EntityRef(pd)])) =
            simple(pdef)
        else {
            continue;
        };
        // haecceity's form (`resume::attribute_set`) is described as a user defined attribute;
        // only Python's own form is taken out.
        let haecceity_form = matches!(d, Attribute::String(d) if d == "user defined attribute");
        if n != resume::NAME || haecceity_form || *pd != part.product_definition {
            continue;
        }
        let pdrs = doc.referrers(pdef);
        let [pdr] = pdrs else { continue };
        let Some(("PROPERTY_DEFINITION_REPRESENTATION", [_, Attribute::EntityRef(rep)])) =
            simple(*pdr)
        else {
            continue;
        };
        if doc.referrers(*rep) != [*pdr] {
            continue;
        }
        let Some(("REPRESENTATION", [_, Attribute::List(items), _])) = simple(*rep) else {
            continue;
        };
        let items: Vec<u64> = items
            .iter()
            .filter_map(|a| match a {
                Attribute::EntityRef(i) => Some(*i),
                _ => None,
            })
            .collect();
        if items.iter().any(|&i| doc.referrers(i) != [*rep]) {
            continue;
        }
        out.extend([pdef, *pdr, *rep]);
        out.extend(items);
    }
    out
}

/// Checks the file `back` (read from disk) against what was written (the stand-in for upstream
/// need U7, `quiddity pmi write`'s check restated): the parts and their faces are unchanged; a
/// part written by replace reads back as exactly what was written, and nothing the reader
/// consumed for it survives; a part written by add reads back as its PMI before plus exactly
/// the items written (a feature or datum equal to one it had being that one); every other part
/// reads back as before; and no finding is new.
fn verify(
    source: &Source,
    written: &[(PartId, PartPmi)],
    modes: &[Mode],
    back: &[u8],
) -> Result<(), VerificationError> {
    let fail =
        |why: String| VerificationError(format!("the file written does not read back: {why}"));
    let after_defs = read_part_definitions(back).map_err(|e| fail(e.to_string()))?;
    let after_doc = Document::parse(back.to_vec()).map_err(|e| fail(e.to_string()))?;
    let after = crate::pmi_read::read(&after_doc, &after_defs).map_err(|e| fail(e.to_string()))?;
    let (defs, before) = (&source.defs, &source.read);
    let mut problems: Vec<String> = Vec::new();
    if after_defs.len() != defs.len() || after.parts.len() != defs.len() {
        return Err(fail(format!(
            "{} parts read back, not {}",
            after_defs.len(),
            defs.len()
        )));
    }
    for (i, (d0, d1)) in defs.iter().zip(&after_defs).enumerate() {
        if d0.name != d1.name
            || d0.faces.len() != d1.faces.len()
            || d0.edges.len() != d1.edges.len()
        {
            problems.push(format!("part {i}'s name, faces or edges changed"));
        }
    }
    for (i, read) in after.parts.iter().enumerate() {
        crate::characteristics::verify(&after_doc, read, &after.provenance.parts[i])
            .map_err(fail)?;
        // Source::of checked before.parts.len() == defs.len(); after.parts is checked against defs above.
        let old = &before.parts[i];
        let found = written.iter().zip(modes).find(|((p, _), _)| p.0 == i);
        match found.map(|((_, new), &mode)| (new, mode)) {
            None => problems.extend(
                differences_as_stated(old, read)
                    .into_iter()
                    .map(|d| format!("part {i} (not written): {d}")),
            ),
            Some((new, Mode::Add)) => {
                let keys = |p: &PartPmi| differences_as_stated(&PartPmi::default(), p);
                let shared: BTreeSet<String> = keys(old)
                    .into_iter()
                    .filter(|k| {
                        k.starts_with("feature only in the second: ")
                            || k.starts_with("datum only in the second: ")
                    })
                    .collect();
                // A planned datum whose letter the file sets up by targets resolves to the
                // file's datum (haecceity's add, on the faces its targets lie on): nothing new.
                let on_targets: Vec<String> = old
                    .datums
                    .iter()
                    .filter(|d| !d.targets().is_empty())
                    .map(|d| format!("datum only in the second: {} ", d.label().as_str()))
                    .collect();
                let mut expected: Vec<String> = keys(new)
                    .into_iter()
                    .filter(|k| !shared.contains(k))
                    .filter(|k| !on_targets.iter().any(|t| k.starts_with(t.as_str())))
                    .collect();
                // Its planned datum feature is written only when something else names it.
                let unwritten: BTreeSet<String> = new
                    .datums
                    .iter()
                    .filter(|d| {
                        old.datums
                            .iter()
                            .any(|o| o.label() == d.label() && !o.targets().is_empty())
                    })
                    .filter_map(|d| new.features.get(d.feature()?.0))
                    .flat_map(|f| {
                        let mut alone = PartPmi::default();
                        alone.features.push(f.clone());
                        keys(&alone)
                    })
                    .collect();
                for d in differences_as_stated(old, read) {
                    if !d.contains(" only in the second: ") {
                        problems.push(format!("part {i}: lost: {d}"));
                    } else if let Some(at) = expected.iter().position(|k| *k == d) {
                        expected.remove(at);
                    } else {
                        problems.push(format!("part {i}: not written: {d}"));
                    }
                }
                problems.extend(
                    expected
                        .into_iter()
                        .filter(|k| !unwritten.contains(k))
                        .map(|k| format!("part {i}: written but not read back: {k}")),
                );
            }
            Some((new, _)) => {
                problems.extend(
                    differences_as_stated(new, read)
                        .into_iter()
                        .map(|d| format!("part {i}: {d}")),
                );
                let prov = before.provenance.parts.get(i).ok_or_else(|| {
                    fail(format!("part {i}: the PMI reader returned no provenance"))
                })?;
                let geometry: BTreeSet<u64> = prov.geometry.iter().flatten().copied().collect();
                // An instance survives when the file written still has it, unchanged.
                fn text(doc: &Document, id: u64) -> Option<&[u8]> {
                    // Document::span returns parser-owned byte ranges within this same immutable document.
                    doc.span(id).map(|s| &doc.bytes()[s])
                }
                for id in prov.all() {
                    let original = text(&source.doc, id);
                    if !geometry.contains(&id)
                        && original.is_some()
                        && text(&after_doc, id) == original
                    {
                        problems.push(format!(
                            "part {i}: #{id}, which the reader consumed, survives"
                        ));
                    }
                }
            }
        }
    }
    for f in &after.findings {
        if !before.findings.contains(f) && !crate::bom::handles_finding(&after_doc, f) {
            problems.push(format!(
                "a finding the input did not have: {} {:?} {}: {}",
                f.kind.as_str(),
                f.ids,
                f.entity,
                f.detail
            ));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(fail(problems.join("; ")))
    }
}

// ---------------------------------------------------------------------------------------------
// Intent → PartPmi
// ---------------------------------------------------------------------------------------------

/// A length of the intent, `x` millimetres, as a value written in `unit` (the file's length
/// unit, [`crate::existing::file_length_unit`]): see [`written_decimal`].
pub(crate) fn mm(x: f64, unit: &LengthUnit) -> Result<Value, WriteError> {
    Ok(Value::length(written_decimal(x, unit)?, unit.clone()))
}

/// [`mm`] as a bare length.
fn length(x: f64, unit: &LengthUnit) -> Result<Length, WriteError> {
    Ok(Length::new(written_decimal(x, unit)?, unit.clone()))
}

/// `x` millimetres stated in `unit`. In millimetres it is the shortest Part 21 text that reads
/// back as `x` ([`decimal`]), as it always was. In another unit that text is divided by the
/// unit's exact size in millimetres in exact decimal arithmetic ([`exact_quotient`]), never by
/// a float: 101.6 mm is `4.` inches and 1.27 mm `0.05`, digit for digit.
fn written_decimal(x: f64, unit: &LengthUnit) -> Result<Decimal, WriteError> {
    let in_mm = decimal(x)?;
    if *unit == LengthUnit::Millimetre {
        return Ok(in_mm);
    }
    let text = exact_quotient(in_mm.as_str(), unit).map_err(WriteError::Invalid)?;
    Decimal::parse(&text).map_err(|e| WriteError::Invalid(e.0))
}

/// Places after the point kept, in the written unit, when a length in millimetres has no exact
/// decimal in that unit: 1e-9 inch (25.4 pm) or 1e-9 foot (0.3 nm), far below any tolerance
/// or the kernel's own precision. Only inch, foot and an unnamed unit whose size is not a
/// power of ten can need it: the metric units (µm, cm, m) are powers of ten of the millimetre,
/// so every quotient in them terminates and none is rounded. An exact quotient is never
/// rounded: an inch value the intent holds as its ×25.4 (101.6, 1.27) comes back as written.
const WRITTEN_PLACES: u32 = 9;

/// A decimal as `mantissa × 10^exponent`, with its sign.
struct ExactDecimal {
    negative: bool,
    mantissa: u128,
    exponent: i64,
}

/// A Part 21 REAL's text (`-1.27`, `4.`, `1.07E-14`) as an exact decimal; `None` when it is not
/// one or its digits overflow.
fn exact_decimal(text: &str) -> Option<ExactDecimal> {
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (number, exp) = match rest.find(['E', 'e']) {
        Some(i) => (&rest[..i], rest[i + 1..].parse::<i64>().ok()?),
        None => (rest, 0),
    };
    let (int, frac) = number.split_once('.').unwrap_or((number, ""));
    if int.is_empty() && frac.is_empty() {
        return None;
    }
    let mut mantissa: u128 = 0;
    for c in int.chars().chain(frac.chars()) {
        let digit = c.to_digit(10)?;
        mantissa = mantissa.checked_mul(10)?.checked_add(u128::from(digit))?;
    }
    Some(ExactDecimal {
        negative,
        mantissa,
        exponent: exp.checked_sub(i64::try_from(frac.len()).ok()?)?,
    })
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// The length `mm_text` millimetres (a Part 21 REAL's text) in `unit`, as Part 21 REAL text: the
/// exact quotient when it terminates, else rounded half-even to [`WRITTEN_PLACES`] places of
/// `unit`; trailing zeros stripped (`4.`, `0.05`, `0.393700787`). (A rounded quotient never
/// sits exactly on a tie, which would terminate, so half-even and half-up agree.)
fn exact_quotient(mm_text: &str, unit: &LengthUnit) -> Result<String, String> {
    let too_large = || {
        format!(
            "{mm_text} mm cannot be stated exactly in {}",
            unit_label(unit)
        )
    };
    let value = exact_decimal(mm_text).ok_or_else(|| format!("{mm_text:?} is not a decimal"))?;
    let size = unit.metres();
    let mut factor = exact_decimal(size.as_str())
        .filter(|f| f.mantissa != 0 && !f.negative)
        .ok_or_else(|| format!("{} has no size to convert by", unit_label(unit)))?;
    factor.exponent += 3; // metres to millimetres
    // value / factor = (m / d) × 10^(e − f), with m / d in lowest terms.
    let g = gcd(value.mantissa, factor.mantissa);
    let (m, d) = (value.mantissa / g, factor.mantissa / g);
    let e = value.exponent - factor.exponent;
    let (mut rest, mut twos, mut fives) = (d, 0u32, 0u32);
    while rest.is_multiple_of(2) {
        rest /= 2;
        twos += 1;
    }
    while rest.is_multiple_of(5) {
        rest /= 5;
        fives += 1;
    }
    let ten = |power: u32| 10u128.checked_pow(power);
    let (mantissa, exponent) = if rest == 1 {
        // d = 2^twos × 5^fives: m / d = m × 2^(s−twos) × 5^(s−fives) / 10^s exactly.
        let s = twos.max(fives);
        let n = 2u128
            .checked_pow(s - twos)
            .and_then(|t| 5u128.checked_pow(s - fives).and_then(|f| t.checked_mul(f)))
            .and_then(|k| m.checked_mul(k))
            .ok_or_else(too_large)?;
        (n, e - i64::from(s))
    } else {
        // (value / factor) × 10^PLACES = m × 10^shift / d, rounded half-even.
        let shift = e + i64::from(WRITTEN_PLACES);
        let power = u32::try_from(shift.unsigned_abs()).map_err(|_| too_large())?;
        let (num, den) = if shift >= 0 {
            (ten(power).and_then(|t| m.checked_mul(t)), Some(d))
        } else {
            (Some(m), ten(power).and_then(|t| d.checked_mul(t)))
        };
        let (Some(num), Some(den)) = (num, den) else {
            // A divisor beyond u128 leaves a quotient that rounds to zero.
            if shift < 0 && num.is_some() {
                return Ok("0.".into());
            }
            return Err(too_large());
        };
        let (q, r) = (num / den, num % den);
        let n = match r.cmp(&(den - r)) {
            std::cmp::Ordering::Less => q,
            std::cmp::Ordering::Greater => q + 1,
            std::cmp::Ordering::Equal => q + (q & 1),
        };
        (n, -i64::from(WRITTEN_PLACES))
    };
    Ok(real_text(value.negative, mantissa, exponent))
}

/// `±mantissa × 10^exponent` as a plain Part 21 REAL, trailing zeros stripped (`4.`, `0.05`,
/// `-120.`); zero is `0.`, never `-0.`.
fn real_text(negative: bool, mut mantissa: u128, mut exponent: i64) -> String {
    if mantissa == 0 {
        return "0.".into();
    }
    while mantissa.is_multiple_of(10) {
        mantissa /= 10;
        exponent += 1;
    }
    let digits = mantissa.to_string();
    let sign = if negative { "-" } else { "" };
    if exponent >= 0 {
        let zeros = "0".repeat(usize::try_from(exponent).unwrap_or(0));
        return format!("{sign}{digits}{zeros}.");
    }
    let places = usize::try_from(exponent.unsigned_abs()).unwrap_or(usize::MAX);
    if digits.len() <= places {
        format!("{sign}0.{}{digits}", "0".repeat(places - digits.len()))
    } else {
        let (int, frac) = digits.split_at(digits.len() - places);
        format!("{sign}{int}.{frac}")
    }
}

/// A derived axis's origin spelled as haecceity's reader spells it: the reader recomputes the
/// point from the deriving cylinder and writes it as a plain decimal, never an exponent, so
/// a coordinate of float noise (1.07e-14) must not be stated as `1.07E-14` or verification
/// reads back a differently spelled, numerically equal, feature.
fn read_back_length(x: f64) -> Result<Length, WriteError> {
    let text = if x == 0. {
        "0.".to_string()
    } else {
        x.to_string()
    };
    let value = Decimal::parse(&text).map_err(|e| WriteError::Invalid(e.0))?;
    Ok(Length::new(value, LengthUnit::Millimetre))
}

fn decimal(x: f64) -> Result<Decimal, WriteError> {
    let text = p21::encode_real(x).map_err(|e| WriteError::Invalid(e.to_string()))?;
    Decimal::parse(&text).map_err(|e| WriteError::Invalid(e.0))
}

/// A requirement's number under `key`, refused when it is missing or not a number.
fn number(req: &Map<String, Json>, key: &str) -> Result<f64, WriteError> {
    match req.get(key) {
        Some(Json::Number(n)) => n
            .as_f64()
            .ok_or_else(|| WriteError::Invalid(format!("{key} is not a number"))),
        _ => invalid(format!(
            "a {} requirement has no number '{key}'",
            py_str(req.get("kind").unwrap_or(&Json::Null))
        )),
    }
}

fn text<'a>(req: &'a Map<String, Json>, key: &str) -> Result<&'a str, WriteError> {
    req.get(key).and_then(Json::as_str).ok_or_else(|| {
        WriteError::Invalid(format!(
            "a {} requirement has no '{key}'",
            py_str(req.get("kind").unwrap_or(&Json::Null))
        ))
    })
}

/// Python's truth of an optional value.
fn truthy(v: Option<&Json>) -> bool {
    match v {
        None | Some(Json::Null) => false,
        Some(Json::Bool(b)) => *b,
        Some(Json::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Json::String(s)) => !s.is_empty(),
        Some(Json::Array(a)) => !a.is_empty(),
        Some(Json::Object(o)) => !o.is_empty(),
    }
}

/// A list of face ids as Python prints a list (`[2, 5]`).
fn face_list(v: Option<&Json>) -> String {
    v.map_or_else(|| "[]".into(), pyjson::dumps)
}

/// The user defined attribute that carries a note in words (PMI practice §7.4).
pub const SEMANTIC_TEXT: &str = "semantic text";
/// The semantic text item of a hole note (a heat-set insert or printed thread).
pub const HOLE_NOTE: &str = "hole note";
/// The semantic text item of a ± general tolerance, written as a note on the part.
pub const GENERAL_TOLERANCE_NOTE: &str = "general tolerance";

/// The part's general tolerance note: 'semantic text' on the part with one
/// [`GENERAL_TOLERANCE_NOTE`] item.
fn general_tolerance_note_set(text: &str) -> AttributeSet {
    crate::pmi_origin::attribute_set(
        SEMANTIC_TEXT,
        None,
        vec![(
            GENERAL_TOLERANCE_NOTE.into(),
            AttributeValue::Text(text.to_string()),
        )],
    )
}

fn unit_label(unit: &LengthUnit) -> &'static str {
    match unit {
        LengthUnit::Inch => "inches",
        LengthUnit::Millimetre => "millimetres",
        LengthUnit::Micrometre => "micrometres",
        LengthUnit::Centimetre => "centimetres",
        LengthUnit::Metre => "metres",
        LengthUnit::Foot => "feet",
        // A unit this build does not know is only labelled, never converted.
        LengthUnit::Other { .. } | _ => "the file's unit",
    }
}

/// The general tolerance `before` states, as its row shows it (class, or table then note).
fn stated_general(before: &PartPmi, file_unit: &LengthUnit) -> Option<String> {
    before
        .general
        .iter()
        .find_map(|g| match g {
            GeneralTolerance::Class { text, .. } => Some(text.clone()),
            // A table, or a form this build does not know, states no class.
            GeneralTolerance::Table { .. } | _ => None,
        })
        .or_else(|| {
            let note = crate::existing::general_tolerance_note(before);
            crate::existing::general_tolerance_shown(before, note.as_deref(), file_unit)
        })
}

/// The general tolerance answer `text` as its row will show it once written.
fn general_shown(text: &str, file_unit: &LengthUnit) -> Result<String, WriteError> {
    Ok(
        match crate::tolerance_block::parse(text).map_err(WriteError::Invalid)? {
            Some(block) => {
                let w = block.written(file_unit).map_err(WriteError::Invalid)?;
                let table = match &w.table {
                    Some(GeneralTolerance::Table { cells, .. }) => {
                        crate::tolerance_block::table_text(cells, file_unit)
                    }
                    _ => None,
                };
                crate::tolerance_block::shown(table.as_deref(), w.note.as_deref())
                    .unwrap_or_default()
            }
            None => text.to_string(),
        },
    )
}

/// The file's general tolerance items that give way to the one `intent` gives, when the two
/// differ ("Change replaces the table", #228): every class and default tolerance table of the
/// part, and Specify's general tolerance note. Empty when the intent gives none, or the same.
fn general_giving_way(
    loaded: &LoadedPart,
    intent: &Intent,
    before: &PartPmi,
    prov: &pmi::PartProvenance,
    doc: &Document,
) -> Result<BTreeSet<(String, usize)>, WriteError> {
    let mut out = BTreeSet::new();
    let Some(general) = intent
        .part
        .get("general_tolerance")
        .filter(|v| truthy(Some(v)))
    else {
        return Ok(out);
    };
    let file_unit = crate::existing::file_length_unit(loaded);
    let new = general_shown(&py_str(general), &file_unit)?;
    let notes: Vec<usize> = before
        .attributes
        .iter()
        .enumerate()
        .filter(|(i, a)| {
            crate::existing::general_tolerance_text(a).is_some()
                && provenance::marked(doc, &prov.attributes[*i], "attribute")
        })
        .map(|(i, _)| i)
        .collect();
    let old = before
        .general
        .iter()
        .find_map(|g| match g {
            GeneralTolerance::Class { text, .. } => Some(text.clone()),
            // A table, or a form this build does not know, states no class.
            GeneralTolerance::Table { .. } | _ => None,
        })
        .or_else(|| {
            let note = notes
                .first()
                .and_then(|&i| crate::existing::general_tolerance_text(&before.attributes[i]));
            crate::existing::general_tolerance_shown(before, note, &file_unit)
        });
    if old.is_some_and(|old| old != new) {
        out.extend((0..before.general.len()).map(|i| ("general".to_string(), i)));
        out.extend(notes.into_iter().map(|i| ("attributes".to_string(), i)));
    }
    Ok(out)
}

/// One-based order of a free-text part note within its `semantic text` attribute set.
pub const NOTE_INDEX: &str = "note index";

/// A finish as specify-pmi states it (`Ra 3.2`, micrometres: `extras` and the rules' choices)
/// as a surface texture parameter; `None` for anything else.
fn texture(value: &str) -> Option<SurfaceTextureParameter> {
    let number = value.strip_prefix("Ra ")?;
    let ra = pyfmt::parse_float(number).filter(|ra| ra.is_finite() && *ra > 0.0)?;
    Some(SurfaceTextureParameter::new(
        "Ra".into(),
        Length::new(decimal(ra).ok()?, LengthUnit::Micrometre),
    ))
}

/// The features of the part being built: one per distinct face set (haecceity writes features
/// of equal items as one instance anyway).
struct Features<'p>(&'p mut Vec<Feature>);

/// The face ids a face list names, `None` when it names none (missing, empty or not a list of
/// face ids).
fn face_ids(faces: Option<&Json>) -> Option<Vec<usize>> {
    faces
        .and_then(Json::as_array)
        .and_then(|a| {
            a.iter()
                .map(|x| x.as_u64().map(|i| i as usize))
                .collect::<Option<Vec<_>>>()
        })
        .filter(|ids| !ids.is_empty())
}

/// What of a requirement names no faces (`the size on holes:16`), if anything does: such a
/// requirement has nothing in the file to be written on (question Q17).
/// Whether `before` already states the hole note `req` asks for, on the same faces.
fn hole_note_stated(before: &PartPmi, req: &Map<String, Json>) -> bool {
    let (Some(words), Some(faces)) = (
        req.get("text").and_then(Json::as_str),
        face_ids(req.get("faces")),
    ) else {
        return false;
    };
    let mut wanted = faces;
    wanted.sort_unstable();
    wanted.dedup();
    before.attributes.iter().any(|a| {
        let Some(NoteOwner::Feature(g)) = a.on else {
            return false;
        };
        a.name == SEMANTIC_TEXT
            && a.items.iter().any(|(name, v)| {
                name == HOLE_NOTE && matches!(v, AttributeValue::Text(t) if t == words)
            })
            && {
                let mut have = crate::existing::faces_of(before, &[g]);
                have.sort_unstable();
                have.dedup();
                have == wanted
            }
    })
}

fn faceless(kind: &str, req: &Map<String, Json>) -> Option<String> {
    let name = py_str(req.get("feature").unwrap_or(&Json::Null));
    let none = |key: &str| face_ids(req.get(key)).is_none();
    match kind {
        "size" if none("faces") => Some(format!("the size on {name}")),
        "location" if none("faces") => Some(format!("the location of {name}")),
        "location" if none("reference") => Some(format!("the reference of the location of {name}")),
        "thread" if none("faces") => Some(format!("the thread on {name}")),
        "knurl" if none("faces") => Some(format!("the knurl on {name}")),
        "note" if none("faces") => Some(format!("the note on {name}")),
        other if tolerance_kind(other).is_some() && none("faces") => {
            Some(format!("the {other} tolerance on {name}"))
        }
        _ => None,
    }
}

const NEAR: f64 = crate::dimensioning::DEPTH_NEAR;
/// A legacy General plane span's end, or a written depth's end: coplanar planar faces of one
/// body, compared by haecceity's exact plane (`measure::plane`, `measure::coplanar`).
#[derive(Clone)]
struct DepthPlane {
    plane: haecceity::measure::Plane,
    body: Option<usize>,
    faces: Vec<usize>,
}

impl DepthPlane {
    fn of(part: &haecceity::Part, faces: &[usize]) -> Option<Self> {
        use haecceity::measure::{coplanar, plane};
        let first = *faces.first()?;
        let depth = Self {
            plane: plane(part, first)?,
            body: part.faces.get(first)?.solid,
            faces: faces.to_vec(),
        };
        faces
            .iter()
            .all(|&i| {
                part.faces.get(i).is_some_and(|f| f.solid == depth.body)
                    && plane(part, i).is_some_and(|p| coplanar(&depth.plane, &p))
            })
            .then_some(depth)
    }

    /// The same physical carrier: one body, a face in common, one plane.
    fn same(&self, other: &Self) -> bool {
        self.body == other.body
            && self.faces.iter().any(|f| other.faces.contains(f))
            && haecceity::measure::coplanar(&self.plane, &other.plane)
    }

    fn feature(part: &haecceity::Part, features: &[Feature], id: FeatureId) -> Option<Self> {
        fn faces(features: &[Feature], id: FeatureId) -> Option<Vec<usize>> {
            match &features[id.0] {
                Feature::Items(items) => items
                    .iter()
                    .map(|a| match a {
                        Anchor::Face(f) => Some(f.0),
                        _ => None,
                    })
                    .collect(),
                Feature::Group { members, .. } => Some(
                    members
                        .iter()
                        .map(|&f| faces(features, f))
                        .collect::<Option<Vec<_>>>()?
                        .into_iter()
                        .flatten()
                        .collect(),
                ),
                // A derived feature, or a kind this build does not know, has no faces here.
                Feature::Derived { .. } | _ => None,
            }
        }
        Self::of(part, &faces(features, id)?)
    }
}

fn legacy_depth_span(
    part: &haecceity::Part,
    row: &Map<String, Json>,
) -> Option<(DepthPlane, DepthPlane, f64)> {
    if row.contains_key("planner")
        || row.get("kind").and_then(Json::as_str) != Some("location")
        || !truthy(row.get("general"))
        || truthy(row.get("stored"))
        || row
            .get("not_written_reason")
            .and_then(Json::as_str)
            .is_some()
    {
        return None;
    }
    Some((
        DepthPlane::of(part, &face_ids(row.get("reference"))?)?,
        DepthPlane::of(part, &face_ids(row.get("faces"))?)?,
        row.get("distance")?.as_f64()?,
    ))
}

fn planned_depth_kind(
    planned: &crate::dimensioning::Planned,
    input: &quiddity::dimensioning::Input,
    part: &haecceity::Part,
    features: &mut Features<'_>,
    pmi: &mut PartPmi,
    unit: &LengthUnit,
) -> Result<DimensionKind, WriteError> {
    let checkpoint = (
        features.0.len(),
        pmi.geometry.len(),
        pmi.derived_geometry.len(),
    );
    let result = resolve_depth_kind(planned, input, part, features, pmi, unit);
    if result.is_err() {
        features.0.truncate(checkpoint.0);
        pmi.geometry.truncate(checkpoint.1);
        pmi.derived_geometry.truncate(checkpoint.2);
    }
    result
}

/// A depth is the straight separation of two stations, not a length along a curve
/// (CAx-IF PMI RP 4.1 §§5.1.1, 5.1.5, 5.1.9). quiddity publishes each depth's two ends and what
/// lies there (`DepthEnd`): the planes bounding the stage, else its circular rims (a drill-point
/// shoulder), else a point on the axis. The writer lowers each end to a shape aspect, or a point
/// on the axis to a derived shape aspect with explicit supplemental geometry (RP §5.1.4).
fn resolve_depth_kind(
    planned: &crate::dimensioning::Planned,
    input: &quiddity::dimensioning::Input,
    part: &haecceity::Part,
    features: &mut Features<'_>,
    pmi: &mut PartPmi,
    unit: &LengthUnit,
) -> Result<DimensionKind, WriteError> {
    use haecceity::geom::Surface;
    use quiddity::dimensioning::Anchor as End;
    let quiddity::dimensioning::Kind::Size { role, .. } = &planned.required.kind else {
        unreachable!("depth is a planner size");
    };
    if planned.required.covers.is_empty() {
        return invalid(format!(
            "depth {} has no hole supports",
            planned.required.id
        ));
    }
    let mut ends = [Vec::new(), Vec::new()];
    for id in &planned.required.covers {
        let hole = input
            .holes
            .iter()
            .find(|h| &h.support.feature == id)
            .or_else(|| {
                // Older analyses name only the cylinders; recognition now adds
                // flat floors to hole identities. The same physical faces still
                // establish the hole, without changing stored planner identities.
                let support = planned.supports.iter().find(|s| &s.feature == id)?;
                input
                    .holes
                    .iter()
                    .find(|h| support.faces.iter().any(|f| h.support.faces.contains(f)))
            })
            .ok_or_else(|| WriteError::Invalid(format!("depth hole {id} is absent")))?;
        let published = if role == "bore.depth" {
            // A threaded hole's bore depth is its drilling depth (quiddity's `Hole::drill`).
            input.bore_depth(hole).map_or(&hole.ends[..], |d| d.2)
        } else {
            &hole
                .details
                .iter()
                .find(|s| &s.role == role)
                .ok_or_else(|| WriteError::Invalid(format!("depth {id}/{role} is absent")))?
                .ends[..]
        };
        let [from, to] = published else {
            return invalid(format!("depth {id}/{role} has no published ends"));
        };
        // A plan that disagrees with the geometry (an older plan's figure) is not written
        // rather than corrected.
        let span = (to.station - from.station).abs();
        if (span - planned.required.nominal).abs() > NEAR {
            return invalid(format!(
                "planned depth {} differs from the axis/entry depth {span}",
                planned.required.nominal
            ));
        }
        for (end, at) in [from, to].into_iter().enumerate() {
            let feature = match &at.anchor {
                End::Faces(faces) => {
                    Feature::Items(faces.iter().map(|&f| Anchor::Face(FaceIndex(f))).collect())
                }
                End::Edges(edges) => Feature::Items(
                    edges
                        .iter()
                        .map(|&e| Anchor::Edge(pmi::EdgeIndex(e)))
                        .collect(),
                ),
                End::AxisPoint { point, faces } => {
                    // RP §5.1.4: a point on the hole axis is a derived shape aspect
                    // with explicit supplemental geometry, derived from the stage's cylinders.
                    let mut deriving = faces.clone();
                    deriving.sort_unstable();
                    let Some(Surface::Cylinder { frame, radius }) =
                        deriving.first().map(|&f| &part.faces[f].surface)
                    else {
                        return invalid(format!(
                            "depth {id}/{role} has an axis point on no cylinder"
                        ));
                    };
                    let coords = input
                        .frame
                        .to_world(*point)
                        .into_iter()
                        .map(|v| decimal(crate::rules::round(v, 9) / unit.millimetres() + 0.0))
                        .collect::<Result<Vec<_>, _>>()?;
                    let mut item = pmi::GeometryItem::default();
                    item.leaves = vec![(
                        "CARTESIAN_POINT".into(),
                        vec![
                            pmi::GeometryValue::Text(String::new()),
                            pmi::GeometryValue::List(
                                coords.into_iter().map(pmi::GeometryValue::Real).collect(),
                            ),
                        ],
                    )];
                    let mut geometry = pmi::Geometry::new(item);
                    geometry.length_unit = Some(unit.clone());
                    let base = features.intern(Feature::Items(
                        deriving
                            .iter()
                            .map(|&i| Anchor::Face(FaceIndex(i)))
                            .collect(),
                    ));
                    let g = pmi::GeometryId(pmi.geometry.len());
                    pmi.geometry.push(geometry);
                    let dg = pmi::DerivedGeometryId(pmi.derived_geometry.len());
                    let axis = haecceity::geom::unit(frame.z).expect("cylinder axis is nonzero");
                    // This descriptor validates the deriving cylinder axis. The
                    // supplemental CARTESIAN_POINT alone is emitted, not an axis;
                    // the pinned API has no point descriptor variant.
                    let mut deriving_axis = pmi::DerivedGeometry::new(
                        pmi::DerivedGeometryKind::Axis,
                        [
                            read_back_length(frame.origin[0])?,
                            read_back_length(frame.origin[1])?,
                            read_back_length(frame.origin[2])?,
                        ],
                        pmi::Direction([decimal(axis[0])?, decimal(axis[1])?, decimal(axis[2])?]),
                    );
                    deriving_axis.deriving_faces =
                        deriving.iter().copied().map(FaceIndex).collect();
                    deriving_axis.radius = deriving
                        .iter()
                        .all(|&i| matches!(&part.faces[i].surface, Surface::Cylinder {radius: r,..} if (r-radius).abs() <= 1e-7))
                        // haecceity's reader re-derives the axis in millimetres, whatever the
                        // file's unit: this descriptor is compared, not written.
                        .then(|| length(*radius, &LengthUnit::Millimetre))
                        .transpose()?;
                    deriving_axis.supplemental = vec![g];
                    pmi.derived_geometry.push(deriving_axis);
                    Feature::Derived {
                        kind: pmi::DerivedKind::Derived,
                        from: vec![base],
                        geometry: Some(dg),
                    }
                }
                other => return invalid(format!("depth {id}/{role} end {other:?} is unknown")),
            };
            ends[end].push(features.intern(feature));
        }
    }
    let [from, to] = ends.map(|mut members| {
        members.sort();
        members.dedup();
        if members.len() == 1 {
            members[0]
        } else {
            features.intern(Feature::Group {
                members,
                kind: pmi::GroupKind::MultipleElements,
            })
        }
    });
    Ok(DimensionKind::Location {
        from,
        to,
        kind: LocationKind::LinearDistance,
        path: None,
        directed: false,
        angle: None,
    })
}

/// A plan written before quiddity's `Hole::carriers` names a blind hole's planar floor among
/// its support faces. Such a hole's sizes and locations are carried on quiddity's carriers for
/// the same hole id (joint list 1.3); a current plan already names them, and needs no input.
fn hole_carriers<'a>(
    planned: &mut crate::dimensioning::Planned,
    part: &haecceity::Part,
    input: impl FnOnce() -> Result<&'a quiddity::dimensioning::Input, ()>,
) {
    use quiddity::dimensioning::Support;
    let floored = |s: &Support| {
        s.feature.starts_with("hole:")
            && s.faces.iter().any(|&f| {
                part.faces
                    .get(f)
                    .is_some_and(|f| matches!(f.surface, haecceity::geom::Surface::Plane { .. }))
            })
    };
    let witnesses = planned.witnesses.iter().flatten();
    let located = match &planned.required.kind {
        quiddity::dimensioning::Kind::Location { from, to, .. } => vec![from, to],
        _ => vec![],
    };
    if !planned
        .supports
        .iter()
        .chain(located)
        .chain(witnesses)
        .any(floored)
    {
        return;
    }
    let Ok(input) = input() else {
        return;
    };
    let carry = |s: &mut Support| {
        if let Some(h) = input
            .holes
            .iter()
            .find(|h| h.support.feature == s.feature && !h.carriers.is_empty())
        {
            s.faces = h.carriers.clone();
        }
    };
    planned.supports.iter_mut().for_each(carry);
    if let quiddity::dimensioning::Kind::Location { from, to, .. } = &mut planned.required.kind {
        carry(from);
        carry(to);
    }
    if let Some(pair) = &mut planned.witnesses {
        pair.iter_mut().for_each(carry);
    }
}

/// A step's diameter (a counterbore's, a spotface's, a far step's or a lip's) is carried on
/// that step's own cylinder, which quiddity publishes as its size's `stage`, not on the whole
/// hole. The bore's diameter stays on the hole's carriers.
fn step_stages<'a>(
    planned: &mut crate::dimensioning::Planned,
    input: impl FnOnce() -> Option<&'a quiddity::dimensioning::Input>,
) {
    let quiddity::dimensioning::Kind::Size {
        role,
        kind: quiddity::dimensioning::SizeKind::Diameter,
        ..
    } = &planned.required.kind
    else {
        return;
    };
    if role == "bore.diameter" {
        return;
    }
    let Some(input) = input() else {
        return;
    };
    for s in &mut planned.supports {
        if !planned.required.covers.contains(&s.feature) {
            continue;
        }
        if let Some(stage) = input
            .holes
            .iter()
            .find(|h| h.support.feature == s.feature)
            .and_then(|h| h.details.iter().find(|d| &d.role == role))
            .map(|d| &d.stage)
            .filter(|stage| !stage.is_empty())
        {
            s.faces = stage.clone();
        }
    }
}

fn planned_kind(
    planned: &crate::dimensioning::Planned,
    features: &mut Features<'_>,
    geometry: &mut Vec<pmi::Geometry>,
    unit: &LengthUnit,
) -> Result<DimensionKind, WriteError> {
    fn resolve(
        id: &str,
        planned: &crate::dimensioning::Planned,
        f: &mut Features<'_>,
        geometry: &mut Vec<pmi::Geometry>,
        cache: &mut std::collections::BTreeMap<String, FeatureId>,
        unit: &LengthUnit,
    ) -> Result<FeatureId, WriteError> {
        if let Some(id) = cache.get(id) {
            return Ok(*id);
        }
        let feature = if let Some(members) = planned.groups.get(id) {
            let members = members
                .iter()
                .map(|id| resolve(id, planned, f, geometry, cache, unit))
                .collect::<Result<Vec<_>, _>>()?;
            Feature::Group {
                members,
                kind: if id.starts_with("pattern[") {
                    pmi::GroupKind::PatternOfFeatures
                } else {
                    pmi::GroupKind::MultipleElements
                },
            }
        } else {
            let support = planned
                .supports
                .iter()
                .find(|s| s.feature == id)
                .ok_or_else(|| WriteError::Invalid(format!("planner support {id} is absent")))?;
            // A curved end (`end:`) is measured at the point where the part's bound touches
            // its cylinder: a point-specific aspect, the end's faces with the tangent point on
            // them. On the faces alone a reader would measure to the cylinder's axis (#314); the
            // faces stay the support's, so a reopened file states the row it was written for.
            let tangent = support.tangent.as_deref();
            if support.feature.starts_with("end:") && tangent.is_none() {
                return invalid(format!(
                    "curved end {id} touches the part's bound on no cylinder"
                ));
            }
            if !support.faces.is_empty() && tangent.is_none() {
                Feature::Items(
                    support
                        .faces
                        .iter()
                        .map(|&i| Anchor::Face(FaceIndex(i)))
                        .collect(),
                )
            } else {
                let point = planned
                    .frame
                    .to_world(tangent.map_or(support.at, |t| t.point))
                    .map(|v| v / unit.millimetres());
                let coords = point
                    .into_iter()
                    .map(|v| decimal(crate::rules::round(v, 9) + 0.0))
                    .collect::<Result<Vec<_>, _>>()?;
                let mut item = pmi::GeometryItem::default();
                item.leaves = vec![(
                    "CARTESIAN_POINT".into(),
                    vec![
                        pmi::GeometryValue::Text(PMI_PROVENANCE.into()),
                        pmi::GeometryValue::List(
                            coords.into_iter().map(pmi::GeometryValue::Real).collect(),
                        ),
                    ],
                )];
                let mut item_geometry = pmi::Geometry::new(item);
                item_geometry.length_unit = Some(unit.clone());
                // One point, one item: two dimensions from the same tangent share its aspect.
                let i = geometry
                    .iter()
                    .position(|g| *g == item_geometry)
                    .unwrap_or_else(|| {
                        geometry.push(item_geometry);
                        geometry.len() - 1
                    });
                let point = Anchor::Geometry(pmi::GeometryId(i));
                Feature::Items(match tangent {
                    Some(_) => support
                        .faces
                        .iter()
                        .map(|&i| Anchor::Face(FaceIndex(i)))
                        .chain([point])
                        .collect(),
                    None => vec![point],
                })
            }
        };
        let at = f.0.iter().position(|x| *x == feature).unwrap_or_else(|| {
            let at = f.0.len();
            f.0.push(feature);
            at
        });
        let at = FeatureId(at);
        cache.insert(id.into(), at);
        Ok(at)
    }
    let mut ids = std::collections::BTreeMap::new();
    match &planned.required.kind {
        quiddity::dimensioning::Kind::Size { feature, .. } => {
            resolve(feature, planned, features, geometry, &mut ids, unit)?;
        }
        quiddity::dimensioning::Kind::Location { from, to, .. } => {
            resolve(&from.feature, planned, features, geometry, &mut ids, unit)?;
            resolve(&to.feature, planned, features, geometry, &mut ids, unit)?;
            if let Some([a, b]) = &planned.witnesses {
                let af = resolve(&a.feature, planned, features, geometry, &mut ids, unit)?;
                let bf = resolve(&b.feature, planned, features, geometry, &mut ids, unit)?;
                ids.insert(from.feature.clone(), af);
                ids.insert(to.feature.clone(), bf);
            }
            let alias = format!("coincident:{}", planned.required.id);
            if let Some(members) = planned.groups.get(&alias) {
                let target = if members.len() == 1 {
                    &members[0]
                } else {
                    &alias
                };
                let group = resolve(target, planned, features, geometry, &mut ids, unit)?;
                ids.insert(to.feature.clone(), group);
            }
        }
        // A planned dimension this build does not know cannot be written correctly.
        other => {
            return Err(WriteError::Invalid(format!(
                "cannot write the planned dimension kind {other:?}"
            )));
        }
    }
    // Both (or the sole size) resolver keys were checked above.
    let mut kind = planned.required.dimension_kind(|id| ids[id]);
    // Non-depth curve lengths retain their existing size form. Straight depths
    // are lowered separately, with two physical endpoint aspects.
    if matches!(
        &planned.required.kind,
        quiddity::dimensioning::Kind::Size {
            kind: quiddity::dimensioning::SizeKind::Length,
            ..
        }
    ) && let DimensionKind::Size { kind, .. } = &mut kind
    {
        *kind = SizeKind::CurveLength;
    }
    Ok(kind)
}

impl Features<'_> {
    fn intern(&mut self, feature: Feature) -> FeatureId {
        let i = self
            .0
            .iter()
            .position(|f| *f == feature)
            .unwrap_or_else(|| {
                self.0.push(feature);
                self.0.len() - 1
            });
        FeatureId(i)
    }

    fn of(&mut self, faces: Option<&Json>, what: &str) -> Result<FeatureId, WriteError> {
        let Some(ids) = face_ids(faces) else {
            return invalid(format!("{what} names no faces"));
        };
        let f = Feature::Items(
            ids.into_iter()
                .map(|i| Anchor::Face(FaceIndex(i)))
                .collect(),
        );
        if let Some(i) = self.0.iter().position(|x| *x == f) {
            return Ok(FeatureId(i));
        }
        self.0.push(f);
        Ok(FeatureId(self.0.len() - 1))
    }
}

/// The geometric tolerance kinds of the intent (Python's `_GEOM_TYPES`).
const TOLERANCE_KINDS: [(&str, ToleranceKind); 7] = [
    ("position", ToleranceKind::Position),
    ("flatness", ToleranceKind::Flatness),
    ("perpendicularity", ToleranceKind::Perpendicularity),
    ("parallelism", ToleranceKind::Parallelism),
    ("profile", ToleranceKind::SurfaceProfile),
    ("runout", ToleranceKind::CircularRunout),
    ("total_runout", ToleranceKind::TotalRunout),
];

/// The requirement kinds the writer writes other than tolerances: one arm each in
/// [`part_pmi_observed`]'s match.
const OWN_KINDS: [&str; 6] = ["size", "location", "thread", "knurl", "note", "finish"];

/// Every requirement kind the writer writes (an intent requirement's `kind`): its own kinds,
/// then the geometric tolerances. Anything else is refused as an unknown kind. The read-back
/// round trip (`tests/readback.rs`) is driven from this list, so a kind added here without a
/// read-back case fails there.
pub fn requirement_kinds() -> Vec<&'static str> {
    OWN_KINDS
        .into_iter()
        .chain(TOLERANCE_KINDS.iter().map(|(name, _)| *name))
        .collect()
}

fn tolerance_kind(kind: &str) -> Option<ToleranceKind> {
    TOLERANCE_KINDS
        .iter()
        .find(|(name, _)| *name == kind)
        .map(|(_, k)| *k)
}

/// An ISO 286 class from its name (`H7`, `g6`, `js11`), refused when it is not one.
fn fit_class(name: &str) -> Result<Iso286Class, WriteError> {
    let refused = || WriteError::Invalid(format!("{name:?} is not an ISO 286 tolerance class"));
    let split = name
        .find(|c: char| c.is_ascii_digit())
        .ok_or_else(refused)?;
    Ok(Iso286Class::new(
        // find() returned the UTF-8 byte boundary of an ASCII digit, so both string slices are valid.
        FundamentalDeviation::parse(&name[..split]).map_err(|_| refused())?,
        ToleranceGrade::parse(&name[split..]).map_err(|_| refused())?,
    ))
}

/// Signed deviations `upper`/`lower` from nominal, refused unless `upper > lower`.
fn deviations(
    upper: f64,
    lower: f64,
    what: &str,
    unit: &LengthUnit,
) -> Result<DimTolerance, WriteError> {
    let bounds = Bounds::new(mm(upper, unit)?, mm(lower, unit)?)
        .map_err(|e| WriteError::Invalid(format!("{what}: {}", e.0)))?;
    Ok(DimTolerance::Deviations(bounds))
}

/// Keep the answer's absolute limits; deviations remain the legacy intent form.
fn dimension_tolerance(
    req: &Map<String, Json>,
    what: &str,
    unit: &LengthUnit,
) -> Result<DimTolerance, WriteError> {
    if let Some(bounds) = req.get("limits") {
        let [lower, upper]: [f64; 2] = serde_json::from_value(bounds.clone()).map_err(|e| {
            WriteError::Invalid(format!("{what}: limits must be [lower, upper]: {e}"))
        })?;
        let bounds = Bounds::new(mm(upper, unit)?, mm(lower, unit)?)
            .map_err(|e| WriteError::Invalid(format!("{what}: {}", e.0)))?;
        return Ok(DimTolerance::Limits(bounds));
    }
    deviations(number(req, "upper")?, number(req, "lower")?, what, unit)
}

fn limit_label(req: &Map<String, Json>) -> Option<String> {
    let bounds = req.get("limits")?.as_array()?;
    let [lower, upper] = bounds.as_slice() else {
        return None;
    };
    Some(format!(
        "{}/{}",
        pyfmt::g(lower.as_f64()?),
        pyfmt::g(upper.as_f64()?)
    ))
}

fn size_label(req: &Map<String, Json>, nominal: f64) -> Result<String, WriteError> {
    if let Some(limits) = limit_label(req) {
        return Ok(format!("Ø{limits}"));
    }
    // Basic dimensions keep the existing report's empty fit slot; their box is
    // represented by the semantic/presentation model.
    if truthy(req.get("basic")) {
        return Ok(format!("Ø{} ", pyfmt::g(nominal)));
    }
    let how = if let Some(fit) = req
        .get("fit")
        .and_then(Json::as_str)
        .filter(|s| !s.is_empty())
    {
        fit.to_owned()
    } else {
        let (upper, lower) = (number(req, "upper")?, number(req, "lower")?);
        if upper == -lower {
            format!("±{}", pyfmt::g(upper))
        } else {
            format!("{}/{}", pyfmt::signed_g(upper), pyfmt::signed_g(lower))
        }
    };
    Ok(format!("Ø{} {how}", pyfmt::g(nominal)))
}

/// The intent of one part as haecceity's model, and the report's lines for it. `before` is the
/// part's PMI as read: in add mode a datum it already has is its own (no "datum" line).
fn part_pmi(
    loaded: &LoadedPart,
    intent: &Intent,
    before: &PartPmi,
    mode: Mode,
    retained_dimensions: &[Map<String, Json>],
) -> Result<(PartPmi, Lines), WriteError> {
    part_pmi_observed(
        loaded,
        intent,
        before,
        mode,
        retained_dimensions,
        &mut |_, _, _| {},
    )
}

pub(crate) fn scene_model(
    loaded: &LoadedPart,
    intent: &Intent,
    before: &PartPmi,
    mode: Mode,
    observe: &mut impl FnMut(&str, usize, &Map<String, Json>),
) -> Result<PartPmi, WriteError> {
    part_pmi_observed(loaded, intent, before, mode, &[], observe).map(|(p, _)| p)
}

// Add mode retains imported thread manufacturing attributes. They already carry
// their exact drill requirements even when the interview emits no new thread row.
fn thread_carries_planned(before: &PartPmi, planned: &crate::dimensioning::Planned) -> bool {
    let quiddity::dimensioning::Kind::Size { role, .. } = &planned.required.kind else {
        return false;
    };
    let parameter = match role.as_str() {
        "bore.diameter" => "tapping drill diameter",
        "bore.depth" => "tapping drill depth",
        _ => return false,
    };
    !planned.required.covers.is_empty() && planned.required.covers.iter().all(|id| {
        let Some(support) = planned.supports.iter().find(|s| &s.feature == id) else {
            return false;
        };
        before.threads.iter().any(|thread| {
            thread.side == ThreadSide::Internal
                && crate::existing::faces_of(before, &[thread.feature])
                    .iter().any(|f| support.faces.contains(f))
                && before.attributes.iter().any(|a| {
                    a.name == "thread manufacturing"
                        && matches!(a.on, Some(NoteOwner::Feature(f)) if before.same_target(&ToleranceTarget::Feature(f), &ToleranceTarget::Feature(thread.feature)))
                        && a.items.iter().any(|(name, value)| name == parameter
                            && matches!(value, AttributeValue::Measure(v)
                                if matches!(v.quantity, pmi::Quantity::Length(_))
                                && (crate::existing::value(v) - planned.required.nominal).abs() < 1e-4))
                })
        })
    })
}

fn part_pmi_observed(
    loaded: &LoadedPart,
    intent: &Intent,
    before: &PartPmi,
    mode: Mode,
    retained_dimensions: &[Map<String, Json>],
    observe: &mut impl FnMut(&str, usize, &Map<String, Json>),
) -> Result<(PartPmi, Lines), WriteError> {
    // Old JSON analyses/intents lack the typed planner input. Upgrade only rule-generated
    // intent here; a caller's hand-authored dimensions remain authoritative as stated.
    // Rule-produced General rows always carry a feature key (empty for plane levels).
    let original_general = &intent.general;
    // The intent's lengths are millimetres; the file's new PMI states them in the file's own
    // length unit, as its existing PMI does (one unit per file).
    let written_unit = crate::existing::file_length_unit(loaded);
    // The process is the questions' own: the answer, else (where the file's PMI stays, in Add
    // mode) the one the file states. The upgrade's draft limit and the finish follow it.
    let stated_process = crate::process::read_pmi(before)
        .filter(|f| f.source != "default" && mode == Mode::Add)
        .and_then(|f| f.value.as_str().and_then(crate::process::normalised));
    let current_process = intent
        .part
        .get(crate::process::INTENT_KEY)
        .and_then(Json::as_str)
        .or(stated_process);
    let mut upgraded;
    let mut lines = Lines::default();
    let intent = if !intent
        .requirements
        .iter()
        .chain(&intent.general)
        .any(|r| r.contains_key("planner"))
        && (intent.general.iter().any(|r| r.contains_key("feature"))
            || intent
                .requirements
                .iter()
                .chain(&intent.datums)
                .any(|r| r.contains_key("question")))
    {
        upgraded = intent.clone();
        if mode == Mode::Add {
            upgraded
                .requirements
                .extend(crate::dimensioning::stated(before));
        }
        match crate::dimensioning::input(&loaded.part) {
            Ok(mut input) => {
                // The holes the file's thread callouts own are threaded (`apply` marks the
                // intent's own).
                crate::dimensioning::mark_threaded(
                    &mut input,
                    crate::dimensioning::file_threads(before),
                );
                // Draft follows the process: the answer, else the file's, else machined.
                input.policy.draft_angle_max_deg = crate::process::draft_angle_max_deg(
                    current_process.unwrap_or(crate::process::MACHINED),
                );
                crate::dimensioning::upgrade(input, &mut upgraded, same_general_measurement)
                    .map_err(WriteError::Failed)?;
                for row in &mut upgraded.general {
                    if !row.contains_key("question")
                        && let Some(question) = original_general.iter().find_map(|original| {
                            let question = original.get("question")?.as_str()?;
                            (crate::rules::general_rows::is_id(question)
                                && same_general_measurement(original, row))
                            .then_some(question)
                        })
                    {
                        row.insert("question".into(), Json::from(question));
                    }
                }
                for row in &intent.general {
                    if !upgraded
                        .general
                        .iter()
                        .any(|r| row == r || same_general_measurement(row, r))
                    {
                        if intent.accept_defaults
                            || row
                                .get("question")
                                .and_then(Json::as_str)
                                .is_some_and(crate::rules::general_rows::is_id)
                        {
                            // A named edit approves this exact measurement. Legacy intents
                            // that accepted all defaults also retain their approved rows.
                            upgraded.general.push(row.clone());
                        } else {
                            lines.not_written.push(format!(
                                "{}: the shared planner did not retain this dimension when upgrading the intent",
                                general_dimension_label(row)
                            ));
                        }
                    }
                }
                &upgraded
            }
            // A face whose area cannot be computed leaves the part without a frame to plan
            // in (quiddity needs the solid's volume): that reason alone. The intent is
            // written as stated, as a hand-authored one is, and the report says so.
            Err(why) if crate::dimensioning::is_unmeasured_frame(&why) => {
                lines
                    .warnings
                    .push(crate::dimensioning::unplanned_note(loaded));
                intent
            }
            Err(why) => return Err(WriteError::Failed(why)),
        }
    } else {
        intent
    };
    // A finish on a printed, moulded or cast part is as made: no material is removed for it.
    let removal = if current_process.is_some_and(crate::process::removes_no_material) {
        MaterialRemoval::NotAllowed
    } else {
        MaterialRemoval::AnyProcessAllowed
    };
    let has_points = intent
        .requirements
        .iter()
        .chain(&intent.general)
        .filter_map(|r| r.get("planner"))
        .filter_map(|p| p.get("supports").and_then(Json::as_array))
        .flatten()
        .any(|s| {
            // A faceless support, or a curved end's tangent point (#314), is a written point.
            s.get("tangent").is_some_and(|t| !t.is_null())
                || s.get("faces")
                    .and_then(Json::as_array)
                    .is_some_and(Vec::is_empty)
        });
    let has_depths = intent
        .requirements
        .iter()
        .chain(&intent.general)
        .filter_map(|r| r.get("planner"))
        .filter_map(|p| serde_json::from_value::<crate::dimensioning::Planned>(p.clone()).ok())
        .any(|p| crate::dimensioning::is_straight_depth(&p.required.kind));
    let point_unit = if has_points || has_depths {
        let (model, _) = step_io::read(loaded.bytes.as_slice())
            .map_err(|e| WriteError::Failed(format!("planner point units: {e}")))?;
        let u =
            model.scene().units().length.ok_or_else(|| {
                WriteError::Invalid("planner point has no source length unit".into())
            })?;
        // step-io's unit factor is a float: INCH may arrive as 0.025400000000000002.
        // Recover standard exact units before comparing with the kernel's decimal units.
        [
            LengthUnit::Millimetre,
            LengthUnit::Micrometre,
            LengthUnit::Centimetre,
            LengthUnit::Metre,
            LengthUnit::Inch,
            LengthUnit::Foot,
        ]
        .into_iter()
        .find(|unit| (unit.millimetres() / 1000. - u.to_si).abs() <= u.to_si.abs() * 1e-12)
        .unwrap_or(LengthUnit::from_metres(&u.name, decimal(u.to_si)?))
    } else {
        LengthUnit::Millimetre
    };
    let mut p = PartPmi::default();
    let origins = crate::pmi_origin::Planner::new(loaded).map_err(WriteError::Failed)?;
    let mut depth_input = None;
    // The planner's input with the holes the intent's or the file's threads own marked
    // threaded, as the plan was made: a threaded blind hole's bore depth is its drilling depth.
    let threaded_input = || {
        crate::dimensioning::input(&loaded.part).map(|mut input| {
            crate::dimensioning::mark_threaded(
                &mut input,
                crate::dimensioning::internal_threads(&intent.requirements)
                    .chain(crate::dimensioning::file_threads(before)),
            );
            input
        })
    };
    let mut features = Vec::new();
    let mut f = Features(&mut features);

    // Datums, each established by its feature; a tolerance names them by letter.
    let had: BTreeSet<&str> = if mode == Mode::Add {
        before.datums.iter().map(|d| d.label().as_str()).collect()
    } else {
        BTreeSet::new()
    };
    let mut letters: Vec<String> = Vec::new();
    for d in &intent.datums {
        let letter = d
            .get("letter")
            .and_then(Json::as_str)
            .ok_or_else(|| WriteError::Invalid("a datum of the intent has no letter".into()))?;
        let feature = f.of(d.get("faces"), &format!("datum {letter}"))?;
        let label = DatumLabel::new(letter)
            .map_err(|e| WriteError::Invalid(format!("datum {letter}: {}", e.0)))?;
        let datum =
            Datum::new(label, Some(feature), Vec::new()).map_err(|e| WriteError::Invalid(e.0))?;
        observe("datums", p.datums.len(), d);
        p.datums.push(datum);
        letters.push(letter.to_string());
        if !had.contains(letter) {
            lines.written.push(format!("datum {letter}"));
        }
    }
    // The datums a tolerance written cites (one on no faces is not written).
    let referenced: BTreeSet<String> = intent
        .requirements
        .iter()
        .filter(|r| faceless(r.get("kind").and_then(Json::as_str).unwrap_or(""), r).is_none())
        .filter_map(|r| r.get("datums").and_then(Json::as_array))
        .flatten()
        .filter_map(|l| l.as_str().map(str::to_string))
        .collect();
    let system = |req: &Map<String, Json>| -> Result<Option<DatumSystem>, WriteError> {
        let Some(list) = req.get("datums").and_then(Json::as_array) else {
            return Ok(None);
        };
        if list.is_empty() {
            return Ok(None);
        }
        let mut compartments = Vec::new();
        for l in list {
            let at = l
                .as_str()
                .and_then(|l| letters.iter().position(|x| x == l))
                .ok_or_else(|| {
                    WriteError::Invalid(format!(
                        "a tolerance cites datum {}, which the intent does not define",
                        py_str(l)
                    ))
                })?;
            let mut compartment = Compartment::default();
            compartment.references = vec![DatumReference::new(pmi::DatumId(at))];
            compartments.push(compartment);
        }
        DatumSystem::new(compartments)
            .map(Some)
            .map_err(|e| WriteError::Invalid(e.0))
    };

    // The dimensions the general tolerance covers (`general.rs`) follow the requirements, each
    // written with its nominal alone: the general tolerance written for the part governs it, as
    // on a drawing (#63). They are counted in one report line. Shared slice-one rows account
    // for stored PMI; deferred General rows keep their original Add-mode omission.
    // A legacy General plane span may already state an enlargement depth,
    // including on nonprincipal planes outside the planner's plane ladder.
    // Once depth is a location, retain that quantity once, on its depth plan.
    // Explicit/stored requirements and all other legacy dimensions stay intact.
    let legacy_spans: Vec<_> = if mode == Mode::Replace {
        intent
            .general
            .iter()
            .filter_map(|r| legacy_depth_span(&loaded.part, r))
            .collect()
    } else {
        vec![]
    };
    let mut depth_spans = Vec::new();
    for row in intent.requirements.iter().chain(&intent.general) {
        if legacy_spans.is_empty()
            || truthy(row.get("stored"))
            || row
                .get("not_written_reason")
                .and_then(Json::as_str)
                .is_some()
        {
            continue;
        }
        let Some(value) = row.get("planner") else {
            continue;
        };
        let mut plan: crate::dimensioning::Planned = serde_json::from_value(value.clone())
            .map_err(|e| WriteError::Invalid(format!("planned dimension: {e}")))?;
        if !crate::dimensioning::is_straight_depth(&plan.required.kind)
            || !legacy_spans
                .iter()
                .any(|(_, _, n)| (n - plan.required.nominal).abs() < NEAR)
        {
            continue;
        }
        let Ok(input) = depth_input.get_or_insert_with(threaded_input) else {
            continue;
        };
        hole_carriers(&mut plan, &loaded.part, || Ok(&*input));
        let mut scratch = Vec::new();
        let Ok(kind) = planned_depth_kind(
            &plan,
            input,
            &loaded.part,
            &mut Features(&mut scratch),
            &mut PartPmi::default(),
            &point_unit,
        ) else {
            // An unresolved depth cannot convey a valid legacy plane span. The
            // normal lowering pass below records its single not_written reason.
            continue;
        };
        if let DimensionKind::Location { from, to, .. } = kind
            && let (Some(from), Some(to)) = (
                DepthPlane::feature(&loaded.part, &scratch, from),
                DepthPlane::feature(&loaded.part, &scratch, to),
            )
        {
            depth_spans.push((from, to, plan.required.nominal));
        }
    }
    let mut general = 0usize;
    // The shared planner has accounted for stored dimensions. Its slice-one rows are
    // required in Add mode too; only later-slice legacy General rows retain the old omission.
    for (req, general_row) in intent
        .requirements
        .iter()
        .map(|r| (r, false))
        .chain(intent.general.iter().map(|r| (r, true)))
    {
        let mut skip = |reason: &str| {
            if let Some(id) = req.get("question").and_then(Json::as_str) {
                lines.answer_skips.insert(id.into(), reason.into());
            }
            if general_row {
                let mut original = original_general
                    .iter()
                    .filter(|r| *r == req || same_general_measurement(r, req))
                    .peekable();
                if original.peek().is_none() {
                    lines
                        .not_written
                        .push(format!("{}: {reason}", general_dimension_label(req)));
                }
                for row in original {
                    lines
                        .not_written
                        .push(format!("{}: {reason}", general_dimension_label(row)));
                }
            }
        };
        let reported_reason = req.get("not_written_reason").and_then(Json::as_str);
        if general_row && let Some(reason) = reported_reason {
            skip(reason);
            continue;
        }
        if general_row
            && mode == Mode::Add
            && !intent.accept_defaults
            && !req.contains_key("planner")
            && !req
                .get("question")
                .and_then(Json::as_str)
                .is_some_and(|id| {
                    crate::rules::general_rows::is_id(id)
                        || general_size_question(req).as_deref() == Some(id)
                })
        {
            skip("adding PMI skips dimensions deferred by the shared planner");
            continue;
        }
        if truthy(req.get("stored")) {
            skip("the intent marks the measurement as already stated");
            continue;
        }
        let kind = req.get("kind").and_then(Json::as_str).unwrap_or("");
        // A retained file dimension takes precedence over a generated dimension
        // for the same measurement, including when their nominal values differ.
        if matches!(kind, "location" | "size")
            && retained_dimensions.iter().any(|old| {
                ["kind", "faces", "reference", "size_kind"]
                    .iter()
                    .all(|key| req.get(*key) == old.get(*key))
            })
        {
            skip("the file already states this measurement");
            continue;
        }
        let under_general = truthy(req.get("general"));
        if let Some((from, to, nominal)) = legacy_depth_span(&loaded.part, req)
            && depth_spans.iter().any(|(a, b, n)| {
                (n - nominal).abs() < NEAR
                    && (a.same(&from) && b.same(&to) || a.same(&to) && b.same(&from))
            })
        {
            skip("the same distance is conveyed by a straight depth dimension");
            lines.conveyed_depth_spans.push((from, to, nominal));
            continue;
        }

        // Not on a datum's own faces: a size there makes the datum a datum feature of size
        // (dimensional_size_with_datum_feature), a complex instance the authorship contract
        // does not mark (docs/pmi-provenance.md), so a resumed write would not keep its bytes.
        // The general tolerance still covers it.
        if under_general
            && (!req.contains_key("planner")
                || req
                    .get("feature")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|f| f.starts_with("turned_steps:")))
            && kind == "size"
            && intent.datums.iter().any(|d| {
                face_ids(d.get("faces")).is_some()
                    && face_ids(d.get("faces")) == face_ids(req.get("faces"))
            })
        {
            skip("the faces establish a datum and the writer cannot mark a datum feature of size");
            if let Some(id) = general_size_question(req) {
                lines.datum_sizes.insert(id);
            }
            continue;
        }
        if let Some(reason) = reported_reason {
            skip(reason);
            lines.not_written.push(reason.into());
            continue;
        }
        let feature_name = || py_str(req.get("feature").unwrap_or(&Json::Null));
        // A requirement on no faces (a hole whose bores the rules keep no cylinder for) is
        // listed and the rest written (question Q17).
        if let Some(what) = faceless(kind, req).filter(|_| !req.contains_key("planner")) {
            if general_row {
                skip(&format!("{what} names no faces (question Q17)"));
            } else if !under_general {
                let reason = format!(
                    "{what} names no faces, so nothing in the file can carry it (question Q17)"
                );
                skip(&reason);
                lines.not_written.push(reason);
            }
            continue;
        }
        if let Some(planned) = req.get("planner") {
            let mut planned: crate::dimensioning::Planned = serde_json::from_value(planned.clone())
                .map_err(|e| WriteError::Invalid(format!("planned dimension: {e}")))?;
            // Add mode omits later-slice General rows. A reference must not rely
            // on those unwritten baselines (stored dimension proofs remain valid).
            if mode == Mode::Add
                && planned
                    .required
                    .reference
                    .as_ref()
                    .is_some_and(|by| by.iter().any(|id| id.starts_with("legacy:")))
            {
                planned.required.reference = None;
            }
            if matches!(&planned.required.kind,
                quiddity::dimensioning::Kind::Location { from, to, .. }
                if from.faces.is_empty() || to.faces.is_empty()
                    || planned.witnesses.as_ref().is_some_and(|pair| pair.iter().any(|s| s.faces.is_empty())))
            {
                let reason = format!(
                    "location {} has a support with no faces; not written",
                    planned.required.id
                );
                if general_row {
                    skip(&reason);
                } else {
                    lines.not_written.push(reason);
                }
                continue;
            }
            // A curved end is written at its tangent point (#314); quiddity gives one only where
            // the bound touches a cylinder. Without it a reader would measure to an axis.
            if let quiddity::dimensioning::Kind::Location { from, to, .. } = &planned.required.kind
                && [from, to]
                    .into_iter()
                    .chain(planned.witnesses.iter().flatten())
                    .any(|s| s.feature.starts_with("end:") && s.tangent.is_none())
            {
                let reason = format!(
                    "location {} measures from a curved end with no cylinder tangent; not written",
                    planned.required.id
                );
                if general_row {
                    skip(&reason);
                } else {
                    lines.not_written.push(reason);
                }
                continue;
            }
            // A location from a datum given by its simulated plane (`datum:<label>`, a datum the
            // file sets up by targets on several faces: NIST CTC-02's B) is measured from that
            // plane, not from the faces its targets lie on. The writer can relate a location
            // only to faces, which readers would measure from, so it is held, said, until it
            // can relate one to the file's datum.
            if let quiddity::dimensioning::Kind::Location { from, to, .. } = &planned.required.kind
                && let Some(label) = [from, to]
                    .into_iter()
                    .chain(planned.witnesses.iter().flatten())
                    .find_map(|s| s.feature.strip_prefix("datum:"))
            {
                let basis = intent
                    .datums
                    .iter()
                    .find(|d| d.get("letter").and_then(Json::as_str) == Some(label))
                    .and_then(|d| d.get("plane")?.get("basis")?.as_str())
                    .map_or_else(String::new, |b| format!(" ({b})"));
                let reason = format!(
                    "location {} is measured from datum {label}'s simulated plane{basis}, not \
                     from its faces; written once the writer can locate from a datum (quiddity \
                     0.7.0-rc.7)",
                    planned.required.id
                );
                skip(&reason);
                if !general_row {
                    lines.not_written.push(reason);
                }
                continue;
            }
            if mode == Mode::Add && thread_carries_planned(before, &planned) {
                skip("the file's thread manufacturing data already states it");
                continue;
            }
            hole_carriers(&mut planned, &loaded.part, || {
                depth_input
                    .get_or_insert_with(threaded_input)
                    .as_ref()
                    .map_err(|_| ())
            });
            let dimension_kind = if crate::dimensioning::is_straight_depth(&planned.required.kind) {
                let result = match depth_input.get_or_insert_with(threaded_input) {
                    Ok(input) => planned_depth_kind(
                        &planned,
                        input,
                        &loaded.part,
                        &mut f,
                        &mut p,
                        &point_unit,
                    ),
                    Err(reason) => Err(WriteError::Failed(reason.clone())),
                };
                match result {
                    Ok(kind) => kind,
                    Err(reason) => {
                        let reason =
                            format!("depth {}: {reason}; not written", planned.required.id);
                        if general_row {
                            skip(&reason);
                        } else {
                            lines.not_written.push(reason);
                        }
                        continue;
                    }
                }
            } else {
                step_stages(&mut planned, || {
                    depth_input.get_or_insert_with(threaded_input).as_ref().ok()
                });
                planned_kind(&planned, &mut f, &mut p.geometry, &point_unit)?
            };
            // Keep generated measurements at Specify's established six decimal places in mm;
            // sub-nanometre frame-inference noise must not create inspection revisions.
            let measured = if planned.required.id.starts_with("specified:")
                || planned.required.id.starts_with("stored:")
            {
                planned.required.nominal
            } else {
                crate::rules::round(planned.required.nominal, 6)
            };
            let nominal = if matches!(
                &planned.required.kind,
                quiddity::dimensioning::Kind::Size {
                    kind: quiddity::dimensioning::SizeKind::Angle,
                    ..
                }
            ) {
                Value::angle(decimal(measured)?, pmi::AngleUnit::Degree)
            } else {
                mm(measured, &written_unit)?
            };
            let tolerance = match &planned.required.tolerance {
                quiddity::dimensioning::Tolerance::Basic => DimTolerance::Basic,
                quiddity::dimensioning::Tolerance::General
                | quiddity::dimensioning::Tolerance::Untoleranced => DimTolerance::None,
                quiddity::dimensioning::Tolerance::Explicit(_) => {
                    if let Some(name) = req
                        .get("fit")
                        .and_then(Json::as_str)
                        .filter(|s| !s.is_empty())
                    {
                        let (u, l) = crate::standards::fit_limits(name, planned.required.nominal)
                            .map_err(|e| WriteError::Invalid(e.to_string()))?;
                        if (u - number(req, "upper")?).abs() > 1e-9
                            || (l - number(req, "lower")?).abs() > 1e-9
                        {
                            return invalid(format!(
                                "the {name} size limits are not the class's limits"
                            ));
                        }
                        DimTolerance::Fit {
                            class: fit_class(name)?,
                            limits: None,
                        }
                    } else {
                        dimension_tolerance(req, "planned dimension", &written_unit)?
                    }
                }
                // A tolerance this build does not know cannot be written correctly.
                other => {
                    return invalid(format!(
                        "cannot write the planned dimension tolerance {other:?}"
                    ));
                }
            };
            observe("dimensions", p.dimensions.len(), req);
            {
                let mut dimension = Dimension::new(dimension_kind, tolerance);
                dimension.nominal = Some(nominal);
                dimension.modifiers = if planned.required.reference.is_some() {
                    vec![pmi::DimensionModifier::Reference]
                } else {
                    vec![]
                };
                p.dimensions.push(dimension);
            }
            origins.dimension(&mut p, req, under_general, f.0);
            p.attributes.push(crate::pmi_origin::attribute_set(
                "specify dimension plan",
                Some(NoteOwner::Dimension(pmi::DimensionId(
                    p.dimensions.len() - 1,
                ))),
                vec![(
                    "requirement".into(),
                    AttributeValue::Text(
                        crate::dimensioning::metadata(&planned)
                            .map_err(|e| WriteError::Failed(e.to_string()))?,
                    ),
                )],
            ));
            if under_general {
                general += 1;
            } else if kind == "size" {
                lines.written.push(format!(
                    "{} on {}",
                    size_label(req, planned.required.nominal)?,
                    feature_name()
                ));
            } else {
                let how = if req.contains_key("limits") {
                    String::new()
                } else if truthy(req.get("basic")) {
                    "basic".into()
                } else {
                    let (upper, lower) = (number(req, "upper")?, number(req, "lower")?);
                    if upper == -lower {
                        format!("±{}", pyfmt::g(upper))
                    } else {
                        format!("+{}/{}", pyfmt::g(upper), pyfmt::signed_g(lower))
                    }
                };
                lines.written.push(format!(
                    "location {} {how} to {} from faces {}",
                    limit_label(req).unwrap_or_else(|| pyfmt::g(planned.required.nominal)),
                    feature_name(),
                    face_list(req.get("reference"))
                ));
            }
            continue;
        }
        match kind {
            "size" => {
                let feature = f.of(req.get("faces"), &format!("the size on {}", feature_name()))?;
                let nominal = number(req, "nominal")?;
                let fit = req.get("fit");
                let tolerance = match fit {
                    _ if under_general => DimTolerance::None,
                    Some(Json::String(name)) if !name.is_empty() => {
                        // The class alone is written, so it must mean what the intent's
                        // deviations say: an intent whose limits are not its class's is refused
                        // rather than silently changed.
                        let what = format!("the {name} size on {}", feature_name());
                        let (upper, lower) = (number(req, "upper")?, number(req, "lower")?);
                        let (u, l) = crate::standards::fit_limits(name, nominal)
                            .map_err(|e| WriteError::Invalid(format!("{what}: {e}")))?;
                        if (u - upper).abs() > 1e-9 || (l - lower).abs() > 1e-9 {
                            return Err(WriteError::Invalid(format!(
                                "{what}: its limits {} / {} are not the class's {} / {}",
                                pyfmt::repr(upper),
                                pyfmt::repr(lower),
                                pyfmt::repr(u),
                                pyfmt::repr(l)
                            )));
                        }
                        DimTolerance::Fit {
                            class: fit_class(name)?,
                            limits: None,
                        }
                    }
                    _ => dimension_tolerance(
                        req,
                        &format!("size on {}", feature_name()),
                        &written_unit,
                    )?,
                };
                observe("dimensions", p.dimensions.len(), req);
                {
                    let mut dimension = Dimension::new(
                        DimensionKind::Size {
                            feature,
                            kind: SizeKind::Diameter,
                            path: None,
                            angle: None,
                        },
                        tolerance,
                    );
                    dimension.nominal = Some(mm(nominal, &written_unit)?);
                    p.dimensions.push(dimension);
                }
                origins.dimension(&mut p, req, under_general, f.0);
                if under_general {
                    general += 1;
                } else {
                    lines.written.push(format!(
                        "{} on {}",
                        size_label(req, nominal)?,
                        feature_name()
                    ));
                }
            }
            "location" => {
                let to = f.of(
                    req.get("faces"),
                    &format!("the location of {}", feature_name()),
                )?;
                let from = f.of(
                    req.get("reference"),
                    &format!("the reference of the location of {}", feature_name()),
                )?;
                let distance = number(req, "distance")?;
                let basic = truthy(req.get("basic"));
                let (tolerance, how) = if basic {
                    (DimTolerance::Basic, "basic".to_string())
                } else if under_general {
                    (DimTolerance::None, "general".to_string())
                } else {
                    let (upper, lower) = (number(req, "upper")?, number(req, "lower")?);
                    let how = if req.contains_key("limits") {
                        String::new()
                    } else if upper == -lower {
                        format!("±{}", pyfmt::g(upper))
                    } else {
                        format!("+{}/{}", pyfmt::g(upper), pyfmt::signed_g(lower))
                    };
                    let what = format!("location to {}", feature_name());
                    (dimension_tolerance(req, &what, &written_unit)?, how)
                };
                observe("dimensions", p.dimensions.len(), req);
                {
                    let mut dimension = Dimension::new(
                        DimensionKind::Location {
                            from,
                            to,
                            kind: LocationKind::LinearDistance,
                            path: None,
                            directed: false,
                            angle: None,
                        },
                        tolerance,
                    );
                    dimension.nominal = Some(mm(distance, &written_unit)?);
                    p.dimensions.push(dimension);
                }
                origins.dimension(&mut p, req, under_general, f.0);
                if under_general {
                    general += 1;
                } else {
                    lines.written.push(format!(
                        "location {} {how} to {} from faces {}",
                        limit_label(req).unwrap_or_else(|| pyfmt::g(distance)),
                        feature_name(),
                        face_list(req.get("reference"))
                    ));
                }
            }
            "thread" => {
                let feature = f.of(
                    req.get("faces"),
                    &format!("the thread on {}", feature_name()),
                )?;
                let (pmi_thread, attributes) = thread(req, feature, &written_unit)?;
                observe("threads", p.threads.len(), req);
                p.threads.push(pmi_thread);
                p.attributes.push(attributes);
                lines.written.push(format!(
                    "{} thread {}-{} on {}",
                    text(req, "side")?,
                    text(req, "spec")?,
                    text(req, "class")?,
                    feature_name()
                ));
            }
            "knurl" => {
                let pattern = text(req, "pattern")?;
                match knurl(req, pattern, &feature_name(), &written_unit)? {
                    Err(why) => lines.not_written.push(format!(
                        "{pattern} knurl on {}: {why}, so AP242's turned_knurl cannot be \
                         completed (it needs at least three of the number of teeth, tooth \
                         depth, root fillet, helix angle and hand, WR2); state them in the \
                         intent (questions Q4, Q15)",
                        feature_name()
                    )),
                    Ok((mut k, filled)) => {
                        k.feature = f.of(
                            req.get("faces"),
                            &format!("the knurl on {}", feature_name()),
                        )?;
                        observe("knurls", p.knurls.len(), req);
                        p.knurls.push(k);
                        lines.warnings.extend(filled);
                        lines
                            .written
                            .push(format!("{pattern} knurl on {}", feature_name()));
                    }
                }
            }
            "note" if mode == Mode::Add && hole_note_stated(before, req) => {
                lines.warnings.push(format!(
                    "note {} on {} is already stated in the file; not written again",
                    text(req, "text")?,
                    feature_name()
                ));
            }
            "note" => {
                let words = text(req, "text")?;
                let on = f.of(req.get("faces"), &format!("the note on {}", feature_name()))?;
                p.attributes.push(crate::pmi_origin::attribute_set(
                    SEMANTIC_TEXT,
                    Some(NoteOwner::Feature(on)),
                    vec![(HOLE_NOTE.into(), AttributeValue::Text(words.into()))],
                ));
                lines
                    .written
                    .push(format!("note {words} on {}", feature_name()));
            }
            "finish" => {
                let value = py_str(req.get("value").unwrap_or(&Json::Null));
                let faces = face_list(req.get("faces"));
                match texture(&value) {
                    Some(parameter) if face_ids(req.get("faces")).is_some() => {
                        let on = f.of(req.get("faces"), &format!("the surface finish {value}"))?;
                        observe("surface_textures", p.surface_textures.len(), req);
                        let mut texture = SurfaceTexture::new(removal);
                        texture.on = Some(on);
                        texture.parameters = vec![parameter];
                        p.surface_textures.push(texture);
                        lines
                            .written
                            .push(format!("surface finish {value} on faces {faces}"));
                    }
                    Some(_) => lines.not_written.push(format!(
                        "surface finish {value} on faces {faces} names no faces, so nothing in \
                         the file can carry it (question Q17)"
                    )),
                    None => lines.not_written.push(format!(
                        "surface finish {value} on faces {faces}: not a roughness as \
                         'Ra <micrometres>', the only surface texture parameter written"
                    )),
                }
            }
            other => {
                let Some(tolerance_kind) = tolerance_kind(other) else {
                    return invalid(format!(
                        "unknown requirement kind {}",
                        pyfmt::repr_str(other)
                    ));
                };
                let target = f.of(
                    req.get("faces"),
                    &format!("the {other} tolerance on {}", feature_name()),
                )?;
                let value = number(req, "tolerance")?;
                let mmc = truthy(req.get("mmc"));
                observe("tolerances", p.tolerances.len(), req);
                let mut tolerance =
                    GeometricTolerance::new(tolerance_kind, ToleranceTarget::Feature(target));
                tolerance.magnitude = Some(mm(value, &written_unit)?);
                tolerance.zone = truthy(req.get("diametral"))
                    .then(|| Zone::new(ZoneForm::CylindricalOrCircular));
                if mmc {
                    tolerance.modifiers = vec![ToleranceModifier::MaximumMaterialRequirement];
                }
                tolerance.datums = system(req)?;
                tolerance.description = Some(PMI_PROVENANCE.into());
                p.tolerances.push(tolerance);
                let on = if truthy(req.get("feature")) {
                    feature_name()
                } else {
                    face_list(req.get("faces"))
                };
                lines.written.push(format!(
                    "{other} {}{} on {on}",
                    pyfmt::g(value),
                    if mmc { " MMC" } else { "" }
                ));
            }
        }
    }
    if general > 0 {
        lines.written.push(general_count_line(general));
    }
    for d in &intent.datums {
        let letter = d.get("letter").and_then(Json::as_str).unwrap_or("");
        if !had.contains(letter) && !referenced.contains(letter) {
            lines.warnings.push(format!(
                "datum {letter} is in the file but no tolerance references it; OCCT-based \
                 readers (including Draftwright) will not see it"
            ));
        }
    }
    // The material and the general tolerance are one each per part. In add mode a part that
    // already states one keeps it: the same again is not written twice (a warning says so),
    // another is refused, as add cannot replace it (Python adds a second; question Q18). (The
    // rules do not ask for what a part states, but a part of an assembly reports no settings,
    // as in Python.)
    let stated = |what: &str, old: Option<&str>, new: &str, lines: &mut Lines| match old {
        Some(old) if old == new => {
            lines.warnings.push(format!(
                "{what} {new} is already stated in the file; not written again"
            ));
            Ok(false)
        }
        Some(old) => invalid(format!(
            "the part already states {what} {old}; adding {new} would give it two (the \
             file's value stands whoever wrote it: changing it is an explicit edit)"
        )),
        None => Ok(true),
    };
    let add = mode == Mode::Add;
    if let Some(material) = intent.part.get("material").filter(|v| truthy(Some(v))) {
        let name = py_str(material);
        let old = before
            .material
            .as_ref()
            .map(|m| m.id.as_str())
            .filter(|_| add);
        if stated("material", old, &name, &mut lines)? {
            p.material = Some(Material::new(name.clone()));
            lines.written.push(format!("material {name}"));
        }
    }
    if let Some(general) = intent
        .part
        .get("general_tolerance")
        .filter(|v| truthy(Some(v)))
    {
        let text = py_str(general);
        let file_unit = crate::existing::file_length_unit(loaded);
        // What the file states, in any form (a class, a table and its note, a ± note),
        // whoever wrote it: a different one is refused, as add cannot replace it.
        let shown = stated_general(before, &file_unit).filter(|_| add);
        let old = shown.as_deref();
        let block = crate::tolerance_block::parse(&text).map_err(WriteError::Invalid)?;
        if let Some(block) = block {
            // A block as stated (#228): the decimal-place lines as AP242's default tolerance
            // table, in the block's unit; the lines it cannot express in the general tolerance
            // note beside it. Nothing else: no class, no dimension.
            let written = block.written(&file_unit).map_err(WriteError::Invalid)?;
            let new = general_shown(&text, &file_unit)?;
            if stated("general tolerance", old, &new, &mut lines)? {
                lines.warnings.extend(block.warnings());
                if let Some(table) = written.table {
                    p.general.push(table);
                    lines.written.push(format!(
                        "general tolerance table in {}",
                        unit_label(&block.unit_in(&file_unit))
                    ));
                }
                if let Some(note) = written.note {
                    p.attributes.push(general_tolerance_note_set(&note));
                    lines.written.push(format!("general tolerance note {note}"));
                }
                lines.written.push(format!("general tolerance {new}"));
            }
        } else if crate::tolerancing::plus_minus(&text).is_some() {
            // A ± figure is no ISO 2768 class, which the kernel's general tolerance carries:
            // it is written as the part's general tolerance note.
            if stated("general tolerance", old, &text, &mut lines)? {
                p.attributes.push(general_tolerance_note_set(&text));
                lines.written.push(format!("general tolerance note {text}"));
            }
        } else if stated("general tolerance", old, &text, &mut lines)? {
            p.general.push(GeneralTolerance::Class {
                standard: pmi::standards::Iso2768::recognise(&text),
                text: text.clone(),
            });
            lines.written.push(format!("general tolerance {text}"));
        }
    }
    // The part's notes in standard forms (question Q3, decided 2026-10-09): its default finish
    // as a surface texture on the part (ISO 10303-1110), the rest as the PMI practice's
    // 'semantic text' on the part (§7.4), one attribute set per note. Its text item is named by
    // the kind Python's text route gives the note ('surface treatment', 'heat treatment',
    // 'edge condition'), so specify-pmi's `part_settings`, which scans for an item of that
    // name, reads it too.
    for key in crate::rules::NOTES {
        if key == "notes" {
            if let Some(value) = intent.part.get(key) {
                let notes = crate::rules::note_strings(value)
                    .map_err(|e| WriteError::Invalid(e.to_string()))?;
                if add && !notes.is_empty() {
                    let old = crate::existing::general_notes(before);
                    if !old.is_empty() {
                        if notes.iter().copied().eq(old.iter().map(String::as_str)) {
                            lines.warnings.push(
                                "general notes are already stated in the file; not written again"
                                    .into(),
                            );
                            continue;
                        }
                        return invalid(
                            "the part already states general notes; adding a different list \
                             would give it conflicting note indices (it was not written by \
                             specify-pmi, so it is added to, not replaced)",
                        );
                    }
                }
                for (i, words) in notes.into_iter().enumerate() {
                    p.attributes.push(crate::pmi_origin::attribute_set(
                        SEMANTIC_TEXT,
                        None,
                        vec![
                            ("general note".into(), AttributeValue::Text(words.into())),
                            (NOTE_INDEX.into(), AttributeValue::Integer((i + 1) as i64)),
                        ],
                    ));
                    lines
                        .written
                        .push(format!("general note {} {words}", i + 1));
                }
            }
            continue;
        }
        let Some(value) = intent.part.get(key).filter(|v| truthy(Some(v))) else {
            continue;
        };
        let (name, words) = (key.replace('_', " "), py_str(value));
        if key == "surface_finish" {
            let Some(parameter) = texture(&words) else {
                lines.not_written.push(format!(
                    "{name} {words}: not a roughness as 'Ra <micrometres>', the only surface \
                     texture parameter written"
                ));
                continue;
            };
            let mut texture = SurfaceTexture::new(removal);
            texture.parameters = vec![parameter];
            p.surface_textures.push(texture);
        } else {
            let kind = crate::existing::PART_NOTES
                .iter()
                .find(|(k, _)| *k == key)
                .map_or(name.as_str(), |(_, kind)| kind);
            p.attributes.push(crate::pmi_origin::attribute_set(
                SEMANTIC_TEXT,
                None,
                vec![(kind.to_string(), AttributeValue::Text(words.clone()))],
            ));
        }
        lines.written.push(format!("{name} {words}"));
    }
    // How the part is made: a user defined attribute on its product definition, only when
    // answered or a suggestion was accepted (an unanswered part is machined, and writes none).
    if let Some(process) = intent
        .part
        .get(crate::process::INTENT_KEY)
        .and_then(Json::as_str)
    {
        if crate::process::normalised(process) != Some(process) {
            return invalid(format!(
                "the intent's process {} is not one of {}",
                pyfmt::repr_str(process),
                crate::process::PROCESSES.join(", ")
            ));
        }
        let suggested = truthy(intent.part.get(crate::process::INTENT_DEFAULT_KEY));
        // Add retains the source's process UDA. Accept an equal intent without writing a
        // second UDA, and refuse a contradictory direct intent that bypassed the rules.
        if add && before.attributes.iter().any(crate::process::is_process_set) {
            let old = crate::process::indexed_pmi(before, true);
            let old = old.as_ref().and_then(|(_, field)| field.value.as_str());
            if old != Some(process) {
                let old = old.unwrap_or("with an unsupported value");
                return invalid(format!(
                    "the part already states process {old}; adding {process} would give it two"
                ));
            }
            lines.warnings.push(format!(
                "process {process} is already stated in the file; not written again"
            ));
        } else {
            p.attributes
                .push(crate::process::attribute_set(process, suggested));
            lines.written.push(format!(
                "process {process}{}",
                if suggested { " (suggested)" } else { "" }
            ));
        }
    }
    p.features = features;
    Ok((p, lines))
}

/// A thread of the intent as haecceity's `Thread`, with what is not thread semantics (pitch,
/// tapping drill, depths, through) as a user defined attribute set on its feature. haecceity's
/// own mapping of specify-pmi's threads (its `pmi_write.rs` test): one thread ('number of
/// threads' 1), form "M", the designation as the qualifier, the major diameter the nominal
/// (upstream need U8: what 'number of threads' counts and where the pitch goes are open). The
/// attribute names are Python's UDA names; 'through' is the string "true" as Python writes it
/// (haecceity refuses booleans in attribute sets: its reader cannot read them back).
fn thread(
    req: &Map<String, Json>,
    feature: FeatureId,
    unit: &LengthUnit,
) -> Result<(Thread, AttributeSet), WriteError> {
    let side = text(req, "side")?;
    let internal = match side {
        "internal" => true,
        "external" => false,
        other => {
            return invalid(format!(
                "thread side {} is not internal or external",
                pyfmt::repr_str(other)
            ));
        }
    };
    let major = match req.get("nominal") {
        Some(Json::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        _ => {
            let designation = text(req, "designation")?;
            designation
                .strip_prefix('M')
                .and_then(pyfmt::parse_float)
                .ok_or_else(|| {
                    WriteError::Invalid(format!(
                        "thread designation {} is not a metric size",
                        pyfmt::repr_str(designation)
                    ))
                })?
        }
    };
    let major = length(major, unit)?;
    let mut thread = Thread::new(
        feature,
        if internal {
            ThreadSide::Internal
        } else {
            ThreadSide::External
        },
        major.clone(),
        // The literal 1. is a valid Decimal, independent of the STEP input.
        Ratio(Decimal::parse("1.").expect("a decimal")),
        "M".into(),
        text(req, "class")?.into(),
        if req.get("hand").and_then(Json::as_str) == Some("LH") {
            Hand::Left
        } else {
            Hand::Right
        },
    );
    thread.partial_area = Some(feature);
    thread.qualifier = Some(text(req, "spec")?.into());
    thread.nominal_size = Some(major);
    let mut items = vec![(
        "pitch".to_string(),
        AttributeValue::Measure(mm(number(req, "pitch")?, unit)?),
    )];
    let mut measure = |key: &str, name: &str| -> Result<(), WriteError> {
        items.push((
            name.into(),
            AttributeValue::Measure(mm(number(req, key)?, unit)?),
        ));
        Ok(())
    };
    if internal {
        measure("drill_diameter", "tapping drill diameter")?;
        if truthy(req.get("through")) {
            items.push(("through".into(), AttributeValue::Text("true".into())));
        } else {
            measure("drill_depth", "tapping drill depth")?;
            measure("full_thread", "minimum full thread")?;
        }
    } else if req.get("length").is_some_and(|v| !v.is_null()) {
        measure("length", "thread length")?;
    }
    Ok((
        thread,
        crate::pmi_origin::attribute_set(
            "thread manufacturing",
            Some(NoteOwner::Feature(feature)),
            items,
        ),
    ))
}

/// A knurl of the intent as haecceity's `Knurl` (its feature left for the caller to set), with a
/// warning for each value filled in, or why it cannot be written. AP242's `turned_knurl`
/// states six to nine parameters (WR2): the major and nominal diameters, the diametral pitch,
/// and at least three of the number of teeth, tooth depth, root fillet, helix angle and hand;
/// a diamond knurl needs the helix angle (WR9), a diagonal one the hand too (WR10). The
/// intent's diameter is the finished knurl's (DIN 82's nominal diameter d1), so it is both the
/// major and the nominal diameter; its pitch is the diametral pitch. The rest is the intent's
/// where it states them (editable), else derived from the knurling standard as the rules derive
/// them (`standards::knurl_parameters`), for an intent made without them (Python's, or one
/// stored before; questions Q4, Q15), and the report's warnings say so. A diamond knurl states
/// no hand: it is two crossed helices.
fn knurl(
    req: &Map<String, Json>,
    pattern: &str,
    name: &str,
    unit: &LengthUnit,
) -> Result<Result<(pmi::Knurl, Vec<String>), String>, WriteError> {
    let diamond = match pattern {
        "straight" => false,
        "diamond" => true,
        other => {
            return Ok(Err(format!(
                "the pattern {} is not straight or diamond",
                pyfmt::repr_str(other)
            )));
        }
    };
    let (pitch, diameter) = (number(req, "pitch")?, number(req, "diameter")?);
    let stated = |key: &str| req.get(key).filter(|v| !v.is_null());
    let mut teeth = match stated("teeth") {
        None => None,
        Some(v) => Some(
            v.as_u64()
                .and_then(|t| u32::try_from(t).ok())
                .filter(|t| *t > 0)
                .ok_or_else(|| {
                    WriteError::Invalid(format!(
                        "the knurl on {name}: teeth {} is not a whole number of teeth",
                        py_str(v)
                    ))
                })?,
        ),
    };
    let optional = |key: &str| match stated(key) {
        None => Ok(None),
        Some(_) => number(req, key).map(Some),
    };
    let mut tooth_depth = optional("tooth_depth")?;
    let mut root_fillet = optional("root_fillet")?;
    let mut helix_angle = optional("helix_angle")?;
    let mut missing = Vec::new();
    for (absent, what) in [
        (teeth.is_none(), "number of teeth"),
        (tooth_depth.is_none(), "tooth depth"),
        (root_fillet.is_none(), "root fillet"),
        (diamond && helix_angle.is_none(), "helix angle"),
    ] {
        if absent {
            missing.push(what);
        }
    }
    let mut warnings = Vec::new();
    if !missing.is_empty() {
        let k = match crate::standards::knurl_parameters(pattern, pitch, diameter) {
            Ok(k) => k,
            Err(why) => return Ok(Err(why)),
        };
        let mut filled = Vec::new();
        if teeth.is_none() {
            teeth = Some(k.teeth);
            filled.push(format!("{} teeth", k.teeth));
        }
        if tooth_depth.is_none() {
            tooth_depth = Some(k.tooth_depth);
            filled.push(format!("tooth depth {}", pyfmt::g(k.tooth_depth)));
        }
        if root_fillet.is_none() {
            root_fillet = Some(k.root_fillet);
            filled.push(format!("root fillet {}", pyfmt::g(k.root_fillet)));
        }
        if diamond && helix_angle.is_none() {
            helix_angle = k.helix_angle;
            filled.push(format!(
                "helix angle {}° and no hand",
                pyfmt::g(crate::standards::KNURL_HELIX_ANGLE)
            ));
        }
        warnings.push(format!(
            "{pattern} knurl on {name}: the intent states no {}; written with {} from {} \
             (questions Q4, Q15)",
            missing.join(", "),
            filled.join(", "),
            crate::standards::KNURL_STANDARD
        ));
    }
    let optional_length = |x: Option<f64>| x.map(|x| length(x, unit)).transpose();
    let mut k = pmi::Knurl::new(
        FeatureId(0),
        if diamond {
            pmi::KnurlPattern::Diamond
        } else {
            pmi::KnurlPattern::Straight
        },
        length(diameter, unit)?,
        length(diameter, unit)?,
        length(pitch, unit)?,
    );
    k.number_of_teeth = teeth.map(pmi::Count);
    k.tooth_depth = optional_length(tooth_depth)?;
    k.root_fillet = optional_length(root_fillet)?;
    k.helix_angle = helix_angle
        .map(|a| Ok::<_, WriteError>(pmi::Angle::new(decimal(a)?, pmi::AngleUnit::Degree)))
        .transpose()?;
    Ok(Ok((k, warnings)))
}
