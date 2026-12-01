//! The feature table (Specify 0.3.0, ADR P11): for each feature of the part and each kind of
//! requirement it can need, whether the file *states* it (a requirement of that kind on the
//! feature's faces, whoever wrote it), it is a *gap* (with Specify's suggestion), or it was
//! *decided: none*.
//!
//! The table is read from the file alone. A requirement is matched to a feature and kind by
//! the faces it sits on and its kind; its authorship marker plays no part. PMI on no
//! recognised feature and kind is listed as `file_pmi`. The only things stored beside the
//! PMI are the decided-none answers (and the characteristic-number history, which is read
//! elsewhere): nothing here duplicates what the file states.
//!
//! Each row's id is the question id of its feature and kind (`hole.position:holes:12`: the
//! position of hole 12). The rows are the questions the part has with its PMI set aside, so
//! a stated feature-and-kind keeps its row.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Questions that are not a requirement of a feature: how holes are located is a choice
/// that shapes other requirements, and writes no PMI of its own.
const NOT_REQUIREMENTS: [&str; 1] = ["part.locating"];

/// Questions that are never counted open (as [`crate::rules::open_questions`]).
const NEVER_OPEN: [&str; 2] = ["hole.full_thread", crate::process::QUESTION];

/// The state of one feature-and-kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// The file has a requirement of this kind on the feature's faces.
    Stated,
    /// Nothing is there yet.
    Gap,
    /// Someone decided nothing is needed (stored in the file, as it leaves no PMI).
    DecidedNone,
}

/// One requirement in the file: a PMI item, or a part setting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Requirement {
    /// Its characteristic number, `#N`, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// `dimension`, `geometric_tolerance`, `datum`, `note` or `setting`.
    pub kind: String,
    /// The PMI type (`Position`, `Size_Diameter`), the datum's letter, the note's kind, or
    /// the setting's key.
    pub r#type: String,
    /// The faces it sits on (both sides of a location).
    pub faces: Vec<usize>,
    /// Its value in full notation, as a drawing states it (`⌀3.3 H11`, `⌖ ⌀0.3Ⓜ A`): the
    /// `existing` entry's `text`.
    pub text: String,
    /// It states something only its text holds (`existing`'s `text_only`): it cannot be
    /// changed field by field.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub text_only: bool,
    /// File PMI only: the item's id, `file_pmi:#<STEP entity>` ([`crate::edits::FILE_PMI`]),
    /// which `items.remove` takes as `{"id": ...}`. It names the entity the item's number is
    /// on, so it stays the same while the file is saved in place. Absent for an item Specify
    /// cannot locate by its entity (a note that is no thread, knurl or finish).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

/// The support a row applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Part,
    Feature,
}

/// One feature-and-kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    /// The feature-and-kind's id, the question's (`hole.position:holes:12`).
    pub id: String,
    /// The kind (`hole.position`).
    pub kind: String,
    /// The feature (`holes:12`, `part`, `datum.A`).
    pub feature: String,
    pub scope: Scope,
    /// The feature's faces, empty for part settings.
    pub faces: Vec<usize>,
    pub state: State,
    /// Stated: the file's value, its requirements' notation joined. Decided none: the
    /// stored answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    /// Stated: the requirements that state it. A location gap: those that locate the feature
    /// in some of its directions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirements: Vec<Requirement>,
    /// Gap: Specify's suggestion (`null` when it has none).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<Value>,
    /// A location gap the file already locates in some directions: the directions still to
    /// locate (`x`, `y`, `z`), the only ones its suggestion covers (D8).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
    /// Beside `missing`: the directions the file already locates the feature in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub located: Vec<String>,
    /// A gap to ask about: a gap whose suggestion is "none" isn't open (leaving it and
    /// accepting "none" give the same file).
    pub open: bool,
}

/// The table, the file's PMI on no recognised feature-and-kind, and the decided-none list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FeatureTable {
    pub rows: Vec<Row>,
    pub file_pmi: Vec<Requirement>,
    /// The feature-and-kinds decided none, as read back from the file.
    pub decided_none: Vec<String>,
}

impl FeatureTable {
    /// The table of a part whose feature-and-kinds could not be listed: every requirement the
    /// file states is file PMI, and nothing is asked on the table's account.
    pub fn unread(analysis: &Value) -> FeatureTable {
        FeatureTable {
            rows: Vec::new(),
            file_pmi: analysis["existing"]
                .as_array()
                .into_iter()
                .flatten()
                .map(requirement)
                .collect(),
            decided_none: Vec::new(),
        }
    }

    /// The row of `id`.
    pub fn row(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.id == id)
    }

    /// Set the open flags from the same interview used by CLI and sessions.
    /// With the table available, the planner can see partially stated locations,
    /// so it may offer a different set of remaining measurements.
    pub(crate) fn align_questions(
        &mut self,
        questions: &[crate::rules::Question],
        answers: &Map<String, Value>,
        analysis: &Value,
        plans: &[crate::rules::general_rows::Suggestion],
    ) {
        use crate::rules::general_rows::is_id;

        let open: BTreeSet<_> = crate::rules::open_questions(questions, answers)
            .into_iter()
            .map(|q| q.id.as_str())
            .collect();
        let measurements: BTreeMap<_, _> = questions
            .iter()
            .filter(|q| is_id(&q.id))
            .map(|q| (q.id.as_str(), q))
            .collect();
        self.rows.retain_mut(|row| {
            row.open = open.contains(row.id.as_str());
            if is_id(&row.id) && row.state == State::Gap {
                let Some(q) = measurements.get(row.id.as_str()) else {
                    return false;
                };
                row.suggestion = q.default.clone();
            }
            true
        });
        let represented: BTreeSet<_> = self.rows.iter().map(|r| r.id.as_str()).collect();
        let missing = questions
            .iter()
            .filter(|q| is_id(&q.id) && !represented.contains(q.id.as_str()))
            .map(|q| {
                let (kind, feature) = kind_and_feature(&q.id);
                Row {
                    id: q.id.clone(),
                    kind,
                    feature,
                    scope: Scope::Feature,
                    faces: q
                        .faces
                        .iter()
                        .filter_map(|&f| usize::try_from(f).ok())
                        .collect(),
                    state: State::Gap,
                    value: None,
                    requirements: Vec::new(),
                    suggestion: q.default.clone(),
                    missing: Vec::new(),
                    located: Vec::new(),
                    open: open.contains(q.id.as_str()),
                }
            })
            .collect::<Vec<_>>();
        self.rows.extend(missing);

        // With the table present the planner can regroup measurements. Ground new
        // interview rows against the file as well, including a hole already located
        // by its datum or position and a length on the same pair of plane supports.
        let existing: Vec<_> = analysis["existing"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        let features = analysis["features"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let facts = analysis["located"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let located = Located::new(&existing, facts, features);
        let plans: BTreeMap<_, _> = plans
            .iter()
            .map(|plan| (plan.question.id.as_str(), &plan.dimension))
            .collect();
        let mut claimed = Vec::new();
        for row in self.rows.iter_mut().filter(|row| row.state == State::Gap) {
            let Some(plan) = plans.get(row.id.as_str()) else {
                continue;
            };
            let items = general_matches(plan, &existing, &located)
                .into_iter()
                .map(|i| requirement(existing[i]))
                .collect::<Vec<_>>();
            if !items.is_empty() {
                row.value = Some(Value::from(
                    items
                        .iter()
                        .map(|item| item.text.as_str())
                        .collect::<Vec<_>>()
                        .join("; "),
                ));
                claimed.extend(items.iter().cloned());
                row.requirements = items;
                row.suggestion = None;
                row.state = State::Stated;
                row.open = false;
            }
        }
        self.file_pmi.retain(|item| !claimed.contains(item));
    }
}

/// Whether an answer or suggestion means "nothing is needed": absent, empty, or a choice
/// that reads "none" (`none`, `None`, `None (as machined)`).
pub fn is_none_value(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => {
            let s = s.trim();
            s.is_empty() || s.to_ascii_lowercase().starts_with("none")
        }
        Value::Array(items) => items.is_empty(),
        _ => false,
    }
}

/// Whether an answer leaves no PMI of its own behind ("none"): such an answer is stored. A
/// hole left to the general tolerance (`general`) writes its size dimension, so it is not.
pub fn leaves_nothing(value: &Value) -> bool {
    is_none_value(value)
}

/// Whether the answer `id` writes a requirement (a question's feature-and-kind, or an added
/// requirement, `extra.*`) rather than a choice that writes no PMI of its own, or bookkeeping.
pub fn is_requirement(id: &str) -> bool {
    !(id.starts_with('_') || id.starts_with("bom.") || NOT_REQUIREMENTS.contains(&id))
}

/// The key, in the answers' metadata (`_specify`) and in the stored payload, listing the
/// requirement answers that wrote no PMI: an approval the planner had nothing to write for (a
/// hole's location left general). ADR P11 rule 2: such an answer is stored, as nothing in the
/// file states it, so the feature-and-kind stays decided. Files saved before #339 also list a
/// general size on a datum's own faces here; that approval reopens open (it is written now).
pub const NO_PMI: &str = "no_pmi";

/// A "general" approval on a size or hole function, or a hole's location left to the general
/// tolerance. Since #339 a general size on a datum's own faces is written, so in practice only a
/// hole's location left general (`hole.location` "general", the question's default) leaves no
/// PMI: no ± is written, the general tolerance governs. The size kinds are still matched so a
/// client sending older `_specify.no_pmi` metadata is read consistently.
pub(crate) fn is_datum_size_approval(id: &str, value: &Value) -> bool {
    id.split_once(':')
        .is_some_and(|(kind, _)| matches!(kind, "diameter.fit" | "hole.function" | "hole.location"))
        && value == "general"
}

/// A hole's location left to the general tolerance: decided, and nothing of its own to write.
pub(crate) fn is_general_location(id: &str, value: &Value) -> bool {
    id.starts_with("hole.location:") && value == "general"
}

/// The answers listed under [`NO_PMI`] in `answers`' metadata.
pub fn wrote_nothing(answers: &Map<String, Value>) -> BTreeSet<String> {
    answers
        .get(crate::answer_file::META)
        .and_then(|meta| meta.get(NO_PMI))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|id| {
            answers
                .get(*id)
                .is_some_and(|v| is_datum_size_approval(id, v))
        })
        .map(str::to_string)
        .collect()
}

/// The answers worth storing in the file (ADR P11): those that leave no PMI behind, being
/// decided none, a choice that is not a requirement, or an approval that wrote nothing
/// ([`NO_PMI`]). An answer that writes PMI is not stored: the file states it.
pub fn storable(answers: &Map<String, Value>) -> Map<String, Value> {
    let nothing = wrote_nothing(answers);
    answers
        .iter()
        .filter(|(id, value)| {
            !is_requirement(id) || leaves_nothing(value) || nothing.contains(id.as_str())
        })
        .map(|(id, value)| (id.clone(), value.clone()))
        .collect()
}

/// The kind and feature of a question id: `hole.position:holes:12` → (`hole.position`,
/// `holes:12`); `datum.A.flatness` → (`datum.A.flatness`, `datum.A`); `part.coating` →
/// (`part.coating`, `part`).
pub(crate) fn kind_and_feature(id: &str) -> (String, String) {
    if let Some((kind, feature)) = id.split_once(':') {
        return (kind.to_string(), feature.to_string());
    }
    if let Some(rest) = id.strip_prefix("datum.") {
        let letter = rest.split('.').next().unwrap_or(rest);
        return (id.to_string(), format!("datum.{letter}"));
    }
    let feature = id.split('.').next().unwrap_or(id);
    (id.to_string(), feature.to_string())
}

pub(crate) fn faces_of(value: &Value, key: &str) -> Vec<usize> {
    value[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .map(|f| f as usize)
        .collect()
}

fn number(v: f64) -> String {
    crate::pyfmt::repr(v)
}

/// The notation of an `existing` entry: its own full `text`; for an entry without one (an
/// analysis from before it had one), a short notation of its common fields.
fn text_of(item: &Value) -> String {
    if let Some(text) = item["text"].as_str().filter(|t| !t.is_empty()) {
        return text.to_string();
    }
    let kind = item["kind"].as_str().unwrap_or_default();
    let r#type = item["type"].as_str().unwrap_or_default();
    let value = item["value"].as_f64();
    match kind {
        "datum" => format!("datum {type}"),
        "geometric_tolerance" => {
            let mut out = format!("{type} {}", value.map(number).unwrap_or_default());
            let datums: Vec<&str> = item["datums"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if !datums.is_empty() {
                out.push_str(&format!(" | {}", datums.join(" | ")));
            }
            out
        }
        "dimension" => {
            let mut out = format!(
                "{} {}",
                crate::existing::readable_type(r#type),
                value.map(number).unwrap_or_default()
            );
            if item["basic"] == Value::Bool(true) {
                out.push_str(" basic");
            } else if let Some([lo, hi]) = item["limits"]
                .as_array()
                .map(|l| l.iter().filter_map(Value::as_f64).collect::<Vec<_>>())
                .as_deref()
            {
                out.push_str(&format!(" [{}, {}]", number(*lo), number(*hi)));
            } else if let (Some(u), Some(l)) = (item["upper"].as_f64(), item["lower"].as_f64()) {
                out.push_str(&format!(" +{} {}", number(u), number(l)));
            }
            out
        }
        _ => match value {
            Some(v) => format!("{type} {}", number(v)),
            None => r#type.to_string(),
        },
    }
    .trim()
    .to_string()
}

fn requirement(item: &Value) -> Requirement {
    let mut faces = faces_of(item, "faces");
    faces.extend(faces_of(item, "faces2"));
    Requirement {
        number: item["number"].as_u64().map(|n| format!("#{n}")),
        kind: item["kind"].as_str().unwrap_or_default().to_string(),
        r#type: item["type"].as_str().unwrap_or_default().to_string(),
        faces,
        text: text_of(item),
        text_only: item["text_only"] == Value::Bool(true),
        id: None,
    }
}

/// Whether the `existing` entry `item` is a requirement of kind `kind` on `faces`.
fn states(kind: &str, faces: &BTreeSet<usize>, item: &Value) -> bool {
    let item_kind = item["kind"].as_str().unwrap_or_default();
    let r#type = item["type"].as_str().unwrap_or_default();
    let on = |key: &str| faces_of(item, key).iter().any(|f| faces.contains(f));
    // A location's located side is its second set (`faces2`, the "to"); one with a single
    // set locates what it is on. Its reference side locates nothing (D8).
    let on_located = if faces_of(item, "faces2").is_empty() {
        on("faces")
    } else {
        on("faces2")
    };
    let family = kind.rsplit('.').next().unwrap_or(kind);
    if let Some(rest) = kind.strip_prefix("datum.") {
        let mut parts = rest.split('.');
        let letter = parts.next().unwrap_or_default();
        return match parts.next() {
            None => item_kind == "datum" && r#type == letter,
            Some("flatness") => {
                item_kind == "geometric_tolerance" && r#type == "Flatness" && on("faces")
            }
            Some(_) => {
                item_kind == "geometric_tolerance"
                    && !matches!(r#type, "Position" | "Flatness")
                    && on("faces")
            }
        };
    }
    match family {
        // A hole's location, whichever scheme the file uses: a position tolerance, or a
        // location dimension (basic, toleranced or general) whose located side it is on. The
        // part's locating setting only decides what is suggested for a hole the file does not
        // locate; a hole is never located twice by two schemes (Paul, 2026-11-21). Holes are
        // located per direction ([`Located`]); this is the match for what is not a hole.
        "position" | "frame" => {
            (item_kind == "geometric_tolerance" && r#type == "Position" && on("faces"))
                || (item_kind == "dimension" && r#type.starts_with("Location_") && on_located)
        }
        "location" => item_kind == "dimension" && r#type.starts_with("Location_") && on_located,
        // A hole's or a diameter's size: its dimension, or the thread or knurl callout that
        // states it.
        "function" | "fit" | "size" => {
            (item_kind == "dimension" && r#type.starts_with("Size_") && on("faces"))
                || (item_kind == "note"
                    && (r#type.ends_with("thread") || r#type == "knurl")
                    && on("faces"))
        }
        "full_thread" | "thread" => {
            item_kind == "note" && r#type.ends_with("thread") && on("faces")
        }
        "knurl" => item_kind == "note" && r#type == "knurl" && on("faces"),
        "note" => item_kind == "note" && on("faces"),
        "finish" => item_kind == "note" && r#type.starts_with("surface") && on("faces"),
        "flatness" => item_kind == "geometric_tolerance" && r#type == "Flatness" && on("faces"),
        "runout" | "total_runout" => {
            item_kind == "geometric_tolerance" && r#type.contains("Runout") && on("faces")
        }
        _ => item_kind != "datum" && on("faces"),
    }
}

/// A dimension's value and a distance measured on the part (mm) closer than this agree.
const SAME_VALUE: f64 = 1e-2;
/// Unit directions whose dot product is within this of 0 are perpendicular (quiddity's).
const PERPENDICULAR: f64 = 1e-6;
/// Unit directions whose dot product is within this of ±1 are the same direction.
const PARALLEL: f64 = 1e-9;

/// Whether a question's kind is a hole's location (`hole.position`, `hole.frame`,
/// `hole.location`, or a direct intent's `requirement.location`), matched per direction.
fn is_location_kind(kind: &str) -> bool {
    !kind.starts_with("datum.")
        && matches!(
            kind.rsplit('.').next().unwrap_or(kind),
            "position" | "frame" | "location"
        )
}

/// A unit vector in file coordinates.
type Direction = [f64; 3];

fn vector(value: &Value, key: &str) -> Option<[f64; 3]> {
    triple(value.get(key)?)
}

fn triple(value: &Value) -> Option<[f64; 3]> {
    match value.as_array()?.as_slice() {
        [x, y, z] => Some([x.as_f64()?, y.as_f64()?, z.as_f64()?]),
        _ => None,
    }
}

fn dot(a: Direction, b: Direction) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn cross(a: Direction, b: Direction) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(v: [f64; 3]) -> Option<Direction> {
    let n = dot(v, v).sqrt();
    (n.is_finite() && n > 0.).then(|| v.map(|x| x / n))
}

/// `v` pointing to a positive first non-zero component, as quiddity reports directions.
fn canonical(v: Direction) -> Direction {
    if v.iter().find(|x| x.abs() > 1e-9).is_some_and(|x| *x < 0.) {
        v.map(|x| -x)
    } else {
        v
    }
}

fn parallel(a: Direction, b: Direction) -> bool {
    dot(a, b).abs() > 1. - PARALLEL
}

fn principal(k: usize) -> Direction {
    quiddity::dimensioning::axis_direction(k)
}

/// A direction as the table words it: `x`, `y` or `z` along a principal axis, else its
/// components.
fn direction_name(d: Direction) -> String {
    match (0..3).find(|&k| parallel(d, principal(k))) {
        Some(k) => ["x", "y", "z"][k].to_string(),
        None => format!(
            "({})",
            d.map(|c| number((c * 1e3).round() / 1e3 + 0.)).join(", ")
        ),
    }
}

/// The two directions across `axis` a hole's location is asked in: the principal axes across
/// it, or (an inclined hole) the principal axis across it, if any, and the direction across
/// both.
fn frame(axis: Direction) -> [Direction; 2] {
    let across: Vec<Direction> = (0..3)
        .map(principal)
        .filter(|&e| dot(e, axis).abs() < PERPENDICULAR)
        .collect();
    let first = match across.as_slice() {
        [a, b, ..] => return [*a, *b],
        [a] => *a,
        [] => {
            let m = (0..3)
                .max_by(|&i, &j| axis[i].abs().total_cmp(&axis[j].abs()))
                .unwrap_or(2);
            canonical(unit(cross(axis, principal(m))).unwrap_or(principal(0)))
        }
    };
    let second = canonical(unit(cross(axis, first)).unwrap_or(first));
    [first, second]
}

/// The planned measuring direction of a requirement or suggested row: its own `direction`, or
/// its planner row's (a pre-0.7.0 row's principal `axis` read as that axis's direction).
fn planned_direction(req: &Map<String, Value>) -> Option<Direction> {
    if let Some(d) = req.get("direction").and_then(triple) {
        return Some(d);
    }
    let location = &req.get("planner")?["required"]["kind"]["location"];
    vector(location, "direction").or_else(|| {
        location["axis"]
            .as_u64()
            .filter(|&k| k < 3)
            .map(|k| principal(k as usize))
    })
}

/// A recognised hole (the analysis's `holes` features): its faces and its axis.
struct Hole {
    faces: BTreeSet<usize>,
    axis: Direction,
}

/// An `existing` item that locates a hole along a direction (none: every direction across it).
struct Cover {
    hole: usize,
    direction: Option<Direction>,
    item: usize,
}

/// Where the file locates the part's holes, direction by direction (D8, Paul 2026-11-21), as
/// quiddity finds it ([`located_facts`]). A location
/// dimension locates, along its measured direction, the holes on its located side and on the
/// same line; a datum hole is the origin the part is measured from in the directions no other
/// datum plane measures. Which directions a hole is asked in, and how they are worded, is the
/// table's.
pub(crate) struct Located {
    holes: Vec<Hole>,
    covers: Vec<Cover>,
}

/// How the file locates one feature's holes.
pub(crate) struct Location {
    /// The directions (`x`, `y`, `z`, or components) some hole of the feature needs and
    /// nothing locates it in.
    pub missing: BTreeSet<String>,
    /// The directions some hole of the feature needs.
    pub needed: BTreeSet<String>,
    /// The `existing` items that locate it in the others.
    pub items: BTreeSet<usize>,
}

/// Where quiddity finds `items` (JSON `existing` items, `refs[i]` the dimension or datum of
/// `pmi` item `i` lists) locate the part's recognised holes: one fact per item and hole, the
/// item named by its kind, type and faces (so it is found in any list of the same items), the
/// hole by its faces, and the direction a unit vector, or null for every direction across it.
pub(crate) fn located_facts(
    loaded: &crate::part::LoadedPart,
    recognition: &quiddity::correspondence::Recognition,
    pmi: &haecceity::pmi::PartPmi,
    items: &[Value],
    refs: &[Option<crate::existing::PmiRef>],
) -> Vec<Value> {
    use crate::existing::PmiRef;
    use quiddity::dimensioning::LocatedBy;
    let mut facts = Vec::new();
    for fact in quiddity::dimensioning::located(&loaded.part, recognition, pmi) {
        // The planner's hole id: `hole:<faces>`.
        let Some(hole) = fact.feature.strip_prefix("hole:").and_then(|faces| {
            faces
                .split('.')
                .map(str::parse::<usize>)
                .collect::<Result<Vec<_>, _>>()
                .ok()
        }) else {
            continue;
        };
        for by in &fact.by {
            let by = match *by {
                LocatedBy::Dimension(i) => PmiRef::Dimension(i),
                LocatedBy::Datum(i) => PmiRef::Datum(i),
                _ => continue,
            };
            for (item, _) in items.iter().zip(refs).filter(|(_, r)| **r == Some(by)) {
                facts.push(serde_json::json!({
                    "item": item_key(item),
                    "hole": hole,
                    "direction": fact.direction,
                }));
            }
        }
    }
    facts
}

/// What names an `existing` item in [`located_facts`]: its kind, type and faces.
fn item_key(item: &Value) -> Value {
    serde_json::json!([
        item["kind"],
        item["type"],
        faces_of(item, "faces"),
        faces_of(item, "faces2")
    ])
}

impl Located {
    /// The holes `existing` locates by `facts` ([`located_facts`]), among the part's recognised
    /// `features` (the analysis's).
    pub(crate) fn new(existing: &[&Value], facts: &[Value], features: &[Value]) -> Located {
        let holes: Vec<Hole> = features
            .iter()
            .filter(|f| f["family"] == "holes")
            .filter_map(|f| {
                Some(Hole {
                    faces: faces_of(f, "faces").into_iter().collect(),
                    axis: unit(vector(&f["record"], "axis")?)?,
                })
            })
            .collect();
        let keys: Vec<Value> = existing.iter().map(|item| item_key(item)).collect();
        let mut covers = Vec::new();
        for fact in facts {
            let on = faces_of(fact, "hole");
            let direction = vector(fact, "direction").and_then(unit);
            for item in (0..keys.len()).filter(|&i| keys[i] == fact["item"]) {
                for (hole, h) in holes.iter().enumerate() {
                    if on.iter().any(|f| h.faces.contains(f)) {
                        covers.push(Cover {
                            hole,
                            direction,
                            item,
                        });
                    }
                }
            }
        }
        Located { holes, covers }
    }

    /// The recognised holes among `faces`.
    fn holes(&self, faces: &BTreeSet<usize>) -> Vec<usize> {
        (0..self.holes.len())
            .filter(|&h| !self.holes[h].faces.is_disjoint(faces))
            .collect()
    }

    /// What locates hole `h` across its axis: along `direction` when given (none: in every
    /// direction), or in some direction across it.
    fn covers(&self, h: usize, direction: Option<Direction>) -> impl Iterator<Item = &Cover> {
        let axis = self.holes[h].axis;
        self.covers.iter().filter(move |c| {
            c.hole == h
                && match (c.direction, direction) {
                    (None, _) => true,
                    (Some(d), Some(along)) => parallel(d, along),
                    (Some(d), None) => dot(d, axis).abs() < PERPENDICULAR,
                }
        })
    }

    /// Hole `h`'s location: the directions it needs and those nothing locates it in, and the
    /// items that locate it.
    fn hole_location(&self, h: usize) -> Location {
        let axis = self.holes[h].axis;
        let covers: Vec<&Cover> = self.covers(h, None).collect();
        let items = covers.iter().map(|c| c.item).collect();
        let mut directions: Vec<Direction> = Vec::new();
        for d in covers.iter().filter_map(|c| c.direction) {
            if !directions.iter().any(|&e| parallel(d, e)) {
                directions.push(d);
            }
        }
        let frame = frame(axis);
        let names = |ds: &[Direction]| ds.iter().map(|&d| direction_name(d)).collect();
        let everywhere = covers.iter().any(|c| c.direction.is_none()) || directions.len() > 1;
        let (needed, missing) = match directions.as_slice() {
            _ if everywhere => (names(&frame), BTreeSet::new()),
            [] => (names(&frame), names(&frame)),
            [d] => match frame.iter().position(|&f| parallel(f, *d)) {
                Some(i) => (names(&frame), names(&[frame[1 - i]])),
                None => {
                    let other = canonical(unit(cross(axis, *d)).unwrap_or(*d));
                    (names(&[*d, other]), names(&[other]))
                }
            },
            _ => unreachable!("two directions locate a hole everywhere"),
        };
        Location {
            missing,
            needed,
            items,
        }
    }

    /// How the file locates the holes among `faces`, in every direction across their axes;
    /// none when `faces` has no hole.
    pub(crate) fn location(&self, faces: &BTreeSet<usize>) -> Option<Location> {
        let holes = self.holes(faces);
        if holes.is_empty() {
            return None;
        }
        let mut location = Location {
            missing: BTreeSet::new(),
            needed: BTreeSet::new(),
            items: BTreeSet::new(),
        };
        for h in holes {
            let one = self.hole_location(h);
            location.missing.extend(one.missing);
            location.needed.extend(one.needed);
            location.items.extend(one.items);
        }
        Some(location)
    }

    /// Whether every hole among `faces` is located along `direction` (in every direction it
    /// needs, when the direction is not known); none when `faces` has no hole.
    pub(crate) fn locates(
        &self,
        faces: &BTreeSet<usize>,
        direction: Option<Direction>,
    ) -> Option<bool> {
        let holes = self.holes(faces);
        if holes.is_empty() {
            return None;
        }
        Some(holes.iter().all(|&h| match direction {
            None => self.hole_location(h).missing.is_empty(),
            Some(d) => {
                self.covers(h, Some(d)).next().is_some()
                    || (dot(d, self.holes[h].axis).abs() < PERPENDICULAR
                        && self.hole_location(h).missing.is_empty())
            }
        }))
    }
}

/// Whether the file's `existing` PMI states the feature-and-kind a writer's requirement
/// (`intent.requirements` or `intent.general`) fills: the table's matching, by the faces it
/// sits on and its kind (the question it answers, or its own kind for a direct intent).
/// `located` is what quiddity finds `existing` locates ([`located_facts`]) and `features` is
/// the part's recognised features as the analysis lists them. A location dimension is stated when the file
/// already locates every hole it measures along its planned direction (D8: never a second
/// location in a direction); a hole's position when the file locates it in every direction.
pub(crate) fn requirement_stated(
    req: &serde_json::Map<String, Value>,
    existing: &[Value],
    located: &[Value],
    features: &[Value],
) -> bool {
    let ids = |key: &str| -> Vec<usize> {
        req.get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .map(|f| f as usize)
            .collect()
    };
    let items: Vec<&Value> = existing.iter().collect();
    let located = Located::new(&items, located, features);
    if req
        .get("question")
        .and_then(Value::as_str)
        .is_some_and(crate::rules::general_rows::is_id)
    {
        return !general_matches(req, &items, &located).is_empty();
    }
    if req.get("kind").and_then(Value::as_str) == Some("location") {
        let on = ids("faces");
        if let Some(stated) = located.locates(&on.into_iter().collect(), planned_direction(req)) {
            return stated;
        }
    }
    // An added requirement (`extra.*`) names no feature-and-kind: its own kind does.
    let question = req
        .get("question")
        .and_then(Value::as_str)
        .filter(|q| !q.starts_with(crate::extras::PREFIX));
    let kind = match question {
        Some(question) => kind_and_feature(question).0,
        // The dimension planner's own rows (a depth, a pitch) are no feature-and-kind of the
        // table; the writer compares them measure by measure.
        None if req.contains_key("planner") => return false,
        None => match req.get("kind").and_then(Value::as_str) {
            // A control on a datum feature (perpendicularity, parallelism, ...).
            Some(k) if !KNOWN_KINDS.contains(&k) => "datum.X.control".to_string(),
            Some(k) => format!("requirement.{k}"),
            None => return false,
        },
    };
    let faces: BTreeSet<usize> = req
        .get("faces")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .map(|f| f as usize)
        .collect();
    if faces.is_empty() || kind.starts_with("part.") {
        return false;
    }
    if is_location_kind(&kind)
        && let Some(location) = located.location(&faces)
    {
        return location.missing.is_empty()
            || existing
                .iter()
                .any(|item| is_position(item) && on_any(item, &faces));
    }
    existing.iter().any(|item| states(&kind, &faces, item))
}

/// The file items that state a separately offered measurement.
fn general_matches(
    req: &Map<String, Value>,
    existing: &[&Value],
    located: &Located,
) -> BTreeSet<usize> {
    let row = |key| {
        req.get(key).map_or_else(Vec::new, |v| {
            v.as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .map(|f| f as usize)
                .collect()
        })
    };
    let to = row("faces");
    let faces: BTreeSet<_> = to.iter().copied().collect();
    let id = req
        .get("question")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let from = row("reference");
    if id.starts_with("location:holes:") {
        let nominal = req.get("distance").and_then(Value::as_f64);
        let exact_support: BTreeSet<_> = existing
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                item["type"] == "Location_LinearDistance"
                    && item["value"]
                        .as_f64()
                        .zip(nominal)
                        .is_some_and(|(stated, nominal)| (stated - nominal).abs() < SAME_VALUE)
                    && faces_of(item, "faces")
                        .iter()
                        .copied()
                        .collect::<BTreeSet<_>>()
                        == from.iter().copied().collect()
                    && !to.is_empty()
                    && faces.is_subset(&faces_of(item, "faces2").into_iter().collect())
            })
            .map(|(i, _)| i)
            .collect();
        if !exact_support.is_empty() {
            return exact_support;
        }
        let direction = planned_direction(req);
        let holes = located.holes(&faces);
        if !holes.is_empty() {
            let mut matches = BTreeSet::new();
            for h in holes {
                let members: BTreeSet<_> = located.holes[h]
                    .faces
                    .intersection(&faces)
                    .copied()
                    .collect();
                let positions: BTreeSet<_> = existing
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| is_position(item) && on_any(item, &members))
                    .map(|(i, _)| i)
                    .collect();
                if !positions.is_empty() {
                    matches.extend(positions);
                    continue;
                }
                let axis = located.holes[h].axis;
                let Some(direction) = direction.filter(|&d| dot(d, axis).abs() < PERPENDICULAR)
                else {
                    return BTreeSet::new();
                };
                let covered: BTreeSet<_> =
                    located.covers(h, Some(direction)).map(|c| c.item).collect();
                if covered.is_empty() {
                    return BTreeSet::new();
                }
                matches.extend(covered);
            }
            return matches;
        }
    }
    if id.starts_with("length:planes:") {
        return existing
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                item["type"] == "Location_LinearDistance"
                    && id
                        == crate::rules::general_rows::plane_length_id(
                            &faces_of(item, "faces"),
                            &faces_of(item, "faces2"),
                        )
            })
            .map(|(i, _)| i)
            .collect();
    }
    let overlaps = |faces: &[usize], side: &[usize]| faces.iter().any(|f| side.contains(f));
    existing
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            if item["kind"] != "dimension" || item["type"] != "Location_LinearDistance" {
                return false;
            }
            let a = faces_of(item, "faces");
            let b = faces_of(item, "faces2");
            (overlaps(&a, &from) && overlaps(&b, &to)) || (overlaps(&a, &to) && overlaps(&b, &from))
        })
        .map(|(i, _)| i)
        .collect()
}

/// Whether `item` is a position tolerance.
fn is_position(item: &Value) -> bool {
    item["kind"] == "geometric_tolerance" && item["type"] == "Position"
}

/// Whether `item` sits on any of `faces` (its first set).
fn on_any(item: &Value, faces: &BTreeSet<usize>) -> bool {
    faces_of(item, "faces").iter().any(|f| faces.contains(f))
}

/// The requirement kinds [`states`] knows by name; any other is a datum control.
const KNOWN_KINDS: [&str; 12] = [
    "note",
    "size",
    "location",
    "position",
    "flatness",
    "runout",
    "total_runout",
    "thread",
    "knurl",
    "finish",
    "fit",
    "frame",
];

/// The setting key a part question reads (`part.notes` → `notes`).
fn setting(id: &str) -> Option<&str> {
    id.strip_prefix("part.")
}

pub(crate) fn setting_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
            .collect::<Vec<_>>()
            .join("; "),
        other => other.to_string(),
    }
}

/// Whether a setting's value states nothing: absent, empty text or an empty list.
fn blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(items) => items.is_empty(),
        _ => false,
    }
}

/// The file's value of a part question, if it states one.
fn stated_setting<'a>(settings: &'a Map<String, Value>, id: &str) -> Option<&'a Value> {
    settings.get(setting(id)?).filter(|v| !blank(v))
}

/// The question's bore filter can miss rounded feature diameters. The recognised
/// members still identify the support, including for each of several merged targets.
fn feature_support(
    ctx: &crate::rules::Ctx<'_>,
    feature: &str,
    bores_only: bool,
) -> Result<Vec<i64>, crate::rules::Error> {
    let Ok(target) = ctx.feature(feature) else {
        return Ok(Vec::new());
    };
    let mut faces = Vec::new();
    for member in std::iter::once(target)
        .filter(|_| target.members.is_empty())
        .chain(target.members.iter().filter_map(|id| ctx.feature(id).ok()))
    {
        let support = member.faces()?;
        let start = faces.len();
        faces.extend(
            support
                .iter()
                .copied()
                .filter(|&f| !bores_only || ctx.faces.at(f).is_ok_and(|face| face.is_cylinder())),
        );
        if faces.len() == start {
            faces.extend_from_slice(support);
        }
    }
    Ok(faces)
}

/// The feature table of `analysis` (its `existing` the file's whole PMI, whoever wrote it),
/// with `settings` the part's settings as the file states them (the material and general
/// tolerance too, for a part of an assembly), and `answers` the answers stored in the file
/// that leave no PMI behind ([`storable`]): decided none, choices that are not
/// requirements, and approvals that wrote nothing ([`NO_PMI`], decided as answered).
pub fn build(
    analysis: &Value,
    settings: &Map<String, Value>,
    answers: &Map<String, Value>,
) -> Result<FeatureTable, crate::rules::Error> {
    build_with_depths(analysis, settings, answers, &BTreeMap::new())
}

/// Build from a semantic read, where each dimension in `existing` is in its
/// original order, including the endpoint dimensions that measure hole depths.
pub(crate) fn build_with_depths(
    analysis: &Value,
    settings: &Map<String, Value>,
    answers: &Map<String, Value>,
    depths: &BTreeMap<usize, BTreeSet<usize>>,
) -> Result<FeatureTable, crate::rules::Error> {
    let existing: Vec<&Value> = analysis["existing"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    let no_pmi = wrote_nothing(answers);
    let (bare, mut given) = set_aside(analysis, answers);
    let bare_ctx = crate::rules::Ctx::new(&bare)?;
    if let Some(tolerance) = settings.get("general_tolerance").filter(|v| !blank(v)) {
        // A foreign tolerance table can state ranges or asymmetric deviations we cannot
        // enter as an answer. Keep its text in settings and omit it from suggestion planning.
        let id = "part.general_tolerance";
        let process = crate::process::current(&bare_ctx, &given);
        if let Some(question) = crate::rules::part_questions_for(process)
            .into_iter()
            .find(|q| q.id == id)
        {
            let value =
                if crate::choices::check(id, tolerance, &question.options, None, None).is_ok() {
                    tolerance.clone()
                } else {
                    Value::from("none")
                };
            given.insert(id.into(), value);
        }
    }
    let (all, mut questions) = crate::rules::settled(&bare_ctx, &given).or_else(|_| {
        crate::rules::ordinary_questions_in(&bare_ctx, &given).map(|qs| (given.clone(), qs))
    })?;

    let geometry: Vec<Value> = analysis["faces"].as_array().cloned().unwrap_or_default();
    let features = analysis["features"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let facts = analysis["located"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let located = Located::new(&existing, facts, features);
    // Re-plan with the file's PMI in place for the remaining gaps. The bare plan also
    // supplies the measurements that disappeared from planning because the file states them.
    let mut dimensions = BTreeMap::new();
    let ctx = crate::rules::Ctx::new(analysis)?;
    let current = crate::rules::dimension_suggestions(&ctx, answers);
    let bare = if existing.is_empty() {
        Vec::new()
    } else {
        crate::rules::dimension_suggestions(&bare_ctx, &all)
    };
    let file_datums: Vec<_> = existing
        .iter()
        .filter(|item| item["kind"] == "datum")
        .map(|item| {
            Map::from_iter([
                ("letter".into(), item["type"].clone()),
                ("faces".into(), item["faces"].clone()),
            ])
        })
        .collect();
    let stated = bare
        .into_iter()
        .filter_map(|s| crate::rules::general_rows::without_positioned(s, &ctx, &file_datums))
        .filter(|s| !general_matches(&s.dimension, &existing, &located).is_empty());
    let current = current
        .into_iter()
        .filter_map(|s| crate::rules::general_rows::without_positioned(s, &ctx, &file_datums));
    for s in current.chain(stated) {
        if let std::collections::btree_map::Entry::Vacant(entry) =
            dimensions.entry(s.question.id.clone())
        {
            entry.insert(s.dimension);
            questions.push(s.question);
        }
    }
    // A file with datums proposes no letter it lacks (the questions' rule): the bare plan, which
    // takes the file's datums as given, would suggest one anyway (B on the face the file's A
    // is on). Such a letter's row suggests what the questions on the file ask: a turned part's
    // shoulder once cited when the file's A is its seat axis, else none; and a lacking letter's
    // control is not offered unless the questions ask it.
    if !file_datums.is_empty()
        && let Ok(asked) = crate::rules::ordinary_questions_in(&ctx, answers)
    {
        let in_file = |letter: &str| file_datums.iter().any(|d| d["letter"] == letter);
        questions.retain_mut(|q| {
            let Some(rest) = q.id.strip_prefix("datum.") else {
                return true;
            };
            let letter = rest.split('.').next().unwrap_or_default();
            if in_file(letter) {
                return true;
            }
            match asked.iter().find(|a| a.id == q.id) {
                Some(a) => {
                    q.default.clone_from(&a.default);
                    q.basis.clone_from(&a.basis);
                    q.faces.clone_from(&a.faces);
                    true
                }
                // The letter itself keeps its row, suggesting none (and on no face); its
                // controls go.
                None if !rest.contains('.') => {
                    q.default = Some(Value::Array(Vec::new()));
                    q.faces.clear();
                    true
                }
                None => false,
            }
        });
    }
    let mut claimed = vec![false; existing.len()];
    let mut claimed_settings = BTreeSet::new();
    let mut rows = Vec::new();
    let mut decided_none = Vec::new();
    for q in &questions {
        if !is_requirement(&q.id) {
            continue;
        }
        let (kind, feature) = kind_and_feature(&q.id);
        let scope = if feature == "part" {
            Scope::Part
        } else {
            Scope::Feature
        };
        let mut faces: BTreeSet<usize> = q
            .faces
            .iter()
            .chain(q.parts.iter().flat_map(|(_, faces)| faces))
            .filter_map(|&f| usize::try_from(f).ok())
            .collect();
        if scope == Scope::Part {
            faces.clear();
        } else {
            let missing = q
                .parts
                .iter()
                .filter(|(_, faces)| faces.is_empty())
                .map(|(id, _)| id.as_str())
                .chain((q.parts.is_empty() && q.faces.is_empty()).then_some(feature.as_str()));
            for id in missing {
                faces.extend(
                    feature_support(&bare_ctx, id, true)?
                        .into_iter()
                        .filter_map(|f| usize::try_from(f).ok()),
                );
            }
        }
        let mut requirements = Vec::new();
        let mut value = None;
        let mut missing = Vec::new();
        let mut located_in = Vec::new();
        let location = is_location_kind(&kind)
            .then(|| located.location(&faces))
            .flatten();
        if let Some(dimension) = dimensions.get(&q.id) {
            for i in general_matches(dimension, &existing, &located) {
                claimed[i] = true;
                requirements.push(requirement(existing[i]));
            }
            if !requirements.is_empty() {
                value = Some(Value::String(
                    requirements
                        .iter()
                        .map(|r| r.text.as_str())
                        .collect::<Vec<_>>()
                        .join("; "),
                ));
            }
        } else if let Some(location) = location {
            // A hole's location, per direction (D8): stated by a position tolerance, or when
            // every direction it needs is located; otherwise a gap for the directions left.
            let positions: BTreeSet<usize> = if kind.ends_with(".location") {
                BTreeSet::new()
            } else {
                (0..existing.len())
                    .filter(|&i| is_position(existing[i]) && on_any(existing[i], &faces))
                    .collect()
            };
            for &i in positions.union(&location.items) {
                claimed[i] = true;
                requirements.push(requirement(existing[i]));
            }
            let unresolved = if positions.is_empty() {
                Some(location)
            } else if q.parts.is_empty()
                || positions
                    .iter()
                    .any(|&i| existing[i]["provenance"].is_null())
            {
                // Imported PMI may use one representative carrier for a repeated callout.
                None
            } else {
                // Identical groups share one question, but each needs its own location.
                // A single position may represent a pattern, not a separate pattern.
                let mut unpositioned = BTreeSet::new();
                for (id, on) in &q.parts {
                    let support = if on.is_empty() {
                        feature_support(&bare_ctx, id, true)?
                    } else {
                        on.clone()
                    };
                    let support = support
                        .into_iter()
                        .filter_map(|f| usize::try_from(f).ok())
                        .collect();
                    if !positions.iter().any(|&i| on_any(existing[i], &support)) {
                        unpositioned.extend(support);
                    }
                }
                located.location(&unpositioned)
            };
            if let Some(unresolved) = unresolved.filter(|r| !r.missing.is_empty()) {
                if !positions.is_empty()
                    || unresolved.items.iter().any(|&i| {
                        let item = existing[i];
                        kind.ends_with(".location")
                            || (item["basic"] != true
                                && (item["kind"] != "datum"
                                    || q.frame
                                        .as_deref()
                                        .or_else(|| q.default.as_ref().and_then(Value::as_str))
                                        .is_some_and(|frame| {
                                            frame.split('|').any(|letter| item["type"] == letter)
                                        })))
                    })
                {
                    missing = unresolved.missing.iter().cloned().collect();
                    located_in = unresolved
                        .needed
                        .difference(&unresolved.missing)
                        .cloned()
                        .collect();
                }
            } else {
                value = Some(Value::String(
                    requirements
                        .iter()
                        .map(|r| r.text.as_str())
                        .collect::<Vec<_>>()
                        .join("; "),
                ));
            }
        } else if q.id.starts_with("part.") {
            if let Some(v) = stated_setting(settings, &q.id) {
                value = Some(Value::String(setting_text(v)));
                if let Some(key) = setting(&q.id) {
                    claimed_settings.insert(key.to_string());
                }
            }
        } else {
            let mut support = faces.clone();
            if kind == "hole.function" {
                for id in
                    std::iter::once(feature.as_str()).chain(q.parts.iter().map(|p| p.0.as_str()))
                {
                    support.extend(
                        feature_support(&bare_ctx, id, false)?
                            .into_iter()
                            .filter_map(|f| usize::try_from(f).ok()),
                    );
                }
            }
            let bore_faces = (kind == "hole.function").then(|| {
                support
                    .iter()
                    .copied()
                    .filter(|&f| {
                        matches!(
                            geometry.get(f).and_then(|face| face["kind"].as_str()),
                            Some("cylinder" | "cone")
                        )
                    })
                    .collect()
            });
            let mut has_requirement = false;
            for (i, item) in existing.iter().enumerate() {
                let carriers = bore_faces
                    .as_ref()
                    .filter(|_| {
                        item["type"]
                            .as_str()
                            .is_some_and(|t| t.starts_with("Size_"))
                    })
                    .unwrap_or(&support);
                let states_kind = states(&kind, carriers, item);
                let hole_depth = kind == "hole.function"
                    && depths
                        .get(&i)
                        .is_some_and(|measured| !support.is_disjoint(measured));
                if states_kind || hole_depth {
                    claimed[i] = true;
                    requirements.push(requirement(item));
                }
                has_requirement |= states_kind;
            }
            if has_requirement {
                value = Some(Value::String(
                    requirements
                        .iter()
                        .map(|r| r.text.as_str())
                        .collect::<Vec<_>>()
                        .join("; "),
                ));
            }
        }
        let never_open = NEVER_OPEN.contains(&kind.as_str());
        let row = if value.is_some() {
            if kind == feature && kind.starts_with("datum.") {
                faces = requirements
                    .iter()
                    .flat_map(|r| r.faces.iter().copied())
                    .collect();
            }
            Row {
                id: q.id.clone(),
                kind,
                feature,
                scope,
                faces: faces.into_iter().collect(),
                state: State::Stated,
                value,
                requirements,
                suggestion: None,
                missing: Vec::new(),
                located: Vec::new(),
                open: false,
            }
        } else if let Some(stored) = answers
            .get(&q.id)
            .filter(|v| leaves_nothing(v) || no_pmi.contains(q.id.as_str()))
        {
            decided_none.push(q.id.clone());
            Row {
                id: q.id.clone(),
                kind,
                feature,
                scope,
                faces: faces.into_iter().collect(),
                state: State::DecidedNone,
                value: Some(stored.clone()),
                requirements,
                suggestion: None,
                missing: Vec::new(),
                located: Vec::new(),
                open: false,
            }
        } else {
            let suggestion = q.default.clone().unwrap_or(Value::Null);
            // No suggestion at all (a material) is open; a suggestion of "none" is not.
            let open = !never_open && (q.default.is_none() || !is_none_value(&suggestion));
            Row {
                id: q.id.clone(),
                kind,
                feature,
                scope,
                faces: faces.into_iter().collect(),
                state: State::Gap,
                value: None,
                requirements,
                suggestion: Some(suggestion),
                missing,
                located: located_in,
                open,
            }
        };
        rows.push(row);
    }
    // The file's own plane lengths (D8): a linear distance between planes that the file
    // states is that length's row, stated from the file's PMI. The plan is told the file's
    // locations, so it does not plan that span again, and no planned row stands for it.
    let planar = |faces: &[usize]| {
        !faces.is_empty()
            && faces
                .iter()
                .all(|&f| geometry.get(f).and_then(|g| g["kind"].as_str()) == Some("plane"))
    };
    for i in 0..existing.len() {
        let item = existing[i];
        let (from, to) = (faces_of(item, "faces"), faces_of(item, "faces2"));
        if claimed[i]
            || item["kind"] != "dimension"
            || item["type"] != "Location_LinearDistance"
            || !planar(&from)
            || !planar(&to)
        {
            continue;
        }
        let id = crate::rules::general_rows::plane_length_id(&from, &to);
        let at = match rows.iter().position(|r| r.id == id) {
            Some(at) if rows[at].state == State::Gap => at,
            Some(_) => continue,
            None => {
                let (kind, feature) = kind_and_feature(&id);
                rows.push(Row {
                    id: id.clone(),
                    kind,
                    feature,
                    scope: Scope::Feature,
                    faces: to,
                    state: State::Gap,
                    value: None,
                    requirements: Vec::new(),
                    suggestion: None,
                    missing: Vec::new(),
                    located: Vec::new(),
                    open: false,
                });
                rows.len() - 1
            }
        };
        let row = &mut rows[at];
        let requirements: Vec<Requirement> = (i..existing.len())
            .filter(|&j| {
                !claimed[j]
                    && existing[j]["type"] == "Location_LinearDistance"
                    && crate::rules::general_rows::plane_length_id(
                        &faces_of(existing[j], "faces"),
                        &faces_of(existing[j], "faces2"),
                    ) == id
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|j| {
                claimed[j] = true;
                requirement(existing[j])
            })
            .collect();
        row.value = Some(Value::String(
            requirements
                .iter()
                .map(|r| r.text.as_str())
                .collect::<Vec<_>>()
                .join("; "),
        ));
        row.requirements = requirements;
        row.state = State::Stated;
        row.suggestion = None;
        row.missing = Vec::new();
        row.located = Vec::new();
        row.open = false;
    }
    let mut file_pmi: Vec<Requirement> = existing
        .iter()
        .zip(&claimed)
        .filter(|(_, claimed)| !**claimed)
        .map(|(item, _)| requirement(item))
        .collect();
    for (key, value) in settings {
        if !claimed_settings.contains(key) && !blank(value) {
            file_pmi.push(Requirement {
                number: None,
                kind: "setting".into(),
                r#type: key.clone(),
                faces: Vec::new(),
                text: setting_text(value),
                text_only: false,
                id: None,
            });
        }
    }
    Ok(FeatureTable {
        rows,
        file_pmi,
        decided_none,
    })
}

/// Every numbered requirement the table does not list yet, added where it belongs, so each can
/// be removed by its number: a finish on the whole part (`Ra`, a surface texture on no faces)
/// on the `part.surface_finish` row when that row is stated, anything else as file PMI.
pub fn add_numbered(table: &mut FeatureTable, numbers: &[crate::characteristics::Characteristic]) {
    let listed: BTreeSet<String> = table
        .rows
        .iter()
        .flat_map(|r| &r.requirements)
        .chain(&table.file_pmi)
        .filter_map(|r| r.number.clone())
        .collect();
    for c in numbers {
        let tag = format!("#{}", c.number);
        if listed.contains(&tag) {
            continue;
        }
        let mut faces = c.reference.clone();
        faces.extend(&c.faces);
        let mut requirement = Requirement {
            number: Some(tag),
            kind: c.kind.clone(),
            r#type: c.r#type.clone(),
            faces,
            text: c.r#type.clone(),
            text_only: false,
            id: None,
        };
        let finish = table.rows.iter_mut().find(|r| {
            r.id == "part.surface_finish" && r.state == State::Stated && c.faces.is_empty()
        });
        match finish {
            Some(row) if c.kind == "surface_texture" => {
                if let Some(Value::String(text)) = &row.value {
                    requirement.text = text.clone();
                }
                row.requirements.push(requirement);
            }
            _ => table.file_pmi.push(requirement),
        }
    }
}

/// Gives each item of the file's other PMI its id, `file_pmi:#<entity>`, from where it is in
/// the file (`located`, as [`crate::characteristics::located`] lists the part's requirements).
pub(crate) fn name_file_pmi(table: &mut FeatureTable, located: &[crate::characteristics::Located]) {
    let mut taken = BTreeSet::new();
    for req in &mut table.file_pmi {
        if let Some(l) = crate::writer::apply::locate(req, located, &taken) {
            if let Some(found) = located.iter().find(|x| (x.at.0.to_string(), x.at.1) == l) {
                req.id = Some(format!("{}#{}", crate::edits::FILE_PMI, found.entity));
            }
            taken.insert(l);
        }
    }
}

/// `analysis` with the file's PMI set aside, so its questions are every feature-and-kind the
/// part has (a stated feature is not asked, but keeps its row), and `answers` with the file's
/// datums standing for their questions, so the controls are on the faces the file gives them.
fn set_aside(analysis: &Value, answers: &Map<String, Value>) -> (Value, Map<String, Value>) {
    let mut bare = analysis.clone();
    // A file datum stated by its plane (one set up by targets on several faces, NIST CTC-02's
    // B) keeps its plane, so the rules take its faces as that datum.
    let planes: Vec<Value> = analysis["existing"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["kind"] == "datum" && item["plane"].get("normal").is_some())
        .cloned()
        .collect();
    if let Some(object) = bare.as_object_mut() {
        object.insert("existing".into(), Value::Array(Vec::new()));
        object.insert(crate::rules::DATUM_PLANES.into(), Value::Array(planes));
        object.insert("part".into(), Value::Object(Map::new()));
        object.remove("resume");
        object.remove("table");
        object.remove("dimensioning_stated");
        object.remove("process");
    }
    let mut given: Map<String, Value> = answers
        .iter()
        .filter(|(id, _)| !id.starts_with('_'))
        .map(|(id, value)| (id.clone(), value.clone()))
        .collect();
    for item in analysis["existing"].as_array().into_iter().flatten() {
        if item["kind"] == "datum"
            && let Some(letter) = item["type"].as_str()
        {
            let faces = faces_of(item, "faces");
            let id = format!("datum.{letter}");
            // A datum the file sets up by targets none of which haecceity finds on a face (one
            // on a vertex, or off the part) is the file's, on no faces: given as none, so no
            // default places its letter and no frame cites it. Nothing is guessed.
            if faces.is_empty()
                && item["targets_left_out"].is_array()
                && item["plane"].get("normal").is_none()
                && !given.contains_key(&id)
            {
                given.insert(id, Value::Array(Vec::new()));
                continue;
            }
            if !faces.is_empty() && !given.contains_key(&id) {
                // A file datum the rules cannot take as an answer (faces that form no one
                // datum feature, NIST FTC-09's E) still names its row; only its controls'
                // faces fall back to the suggestion's.
                let mut trial = given.clone();
                trial.insert(id, Value::from(faces));
                if crate::rules::Ctx::new(&bare)
                    .and_then(|ctx| crate::rules::ordinary_questions_in(&ctx, &trial))
                    .is_ok()
                {
                    given = trial;
                }
            }
        }
    }
    // A hole the plan would take for a general-purpose one (no clearance or tap size fits its
    // diameter) is asked no position; where the file fits its size (⌀8 H7), the fit stands
    // for its function, so the hole keeps the position row the file's tolerance states.
    if let Ok(questions) = crate::rules::Ctx::new(&bare)
        .and_then(|ctx| crate::rules::ordinary_questions_in(&ctx, &given))
    {
        for q in questions {
            if !q.id.starts_with("hole.function:")
                || given.contains_key(&q.id)
                || q.default.as_ref().and_then(Value::as_str) != Some(crate::rules::GENERAL)
            {
                continue;
            }
            let bores: BTreeSet<usize> = q
                .faces
                .iter()
                .filter_map(|&f| usize::try_from(f).ok())
                .collect();
            let fit = analysis["existing"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|item| item["kind"] == "dimension" && item["type"] == "Size_Diameter")
                .filter(|item| {
                    faces_of(item, "faces").into_iter().collect::<BTreeSet<_>>() == bores
                })
                .find_map(|item| item["fit"].as_str())
                .map(|class| format!("fit:{class}"))
                .filter(|answer| q.options.contains(answer));
            if let Some(fit) = fit {
                let mut trial = given.clone();
                trial.insert(q.id.clone(), Value::from(fit));
                if crate::rules::Ctx::new(&bare)
                    .and_then(|ctx| crate::rules::ordinary_questions_in(&ctx, &trial))
                    .is_ok()
                {
                    given = trial;
                }
            }
        }
    }
    (bare, given)
}

/// The analysis and answers that plan what the file states, as nearly as they can be told from
/// it: the part with its PMI set aside, and the stored `answers`, the file's datums and every
/// other question's suggestion. A file keeps no answer that writes PMI (ADR P11), so the scene
/// names a file's requirements by this plan.
pub(crate) fn planned_answers(
    analysis: &Value,
    answers: &Map<String, Value>,
) -> (Value, Map<String, Value>) {
    let (bare, given) = set_aside(analysis, answers);
    let all = crate::rules::with_all_defaults(&bare, &given).unwrap_or(given);
    (bare, all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn none_values() {
        for v in [
            json!(null),
            json!("none"),
            json!("None (as machined)"),
            json!([]),
            json!(""),
        ] {
            assert!(is_none_value(&v), "{v}");
        }
        for v in [json!("0.05"), json!([2]), json!("general"), json!("Ra 3.2")] {
            assert!(!is_none_value(&v), "{v}");
        }
    }

    #[test]
    fn ids_split_into_kind_and_feature() {
        assert_eq!(
            kind_and_feature("hole.position:holes:12"),
            ("hole.position".into(), "holes:12".into())
        );
        assert_eq!(
            kind_and_feature("datum.A.flatness"),
            ("datum.A.flatness".into(), "datum.A".into())
        );
        assert_eq!(
            kind_and_feature("part.coating"),
            ("part.coating".into(), "part".into())
        );
    }

    #[test]
    fn only_answers_that_leave_no_pmi_are_stored() {
        let answers = json!({
            "part.locating": "position tolerances",
            "part.coating": "None (as machined)",
            "datum.C": [],
            "datum.A": [2],
            "hole.position:holes:12": "0.1",
            "datum.A.flatness": "none",
        });
        let stored = storable(answers.as_object().unwrap());
        let keys: Vec<&str> = stored.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "part.locating",
                "part.coating",
                "datum.C",
                "datum.A.flatness"
            ]
        );
    }
}
