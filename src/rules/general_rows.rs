//! General dimensions that have no question of their own.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use super::{Ctx, Intent, Question};

type Dimension = Map<String, Value>;

fn face_ids<'a>(row: &'a Dimension, key: &str) -> impl Iterator<Item = i64> + 'a {
    row.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
}

fn kind(row: &Dimension) -> &str {
    row.get("kind").and_then(Value::as_str).unwrap_or_default()
}

pub(crate) struct Owners<'a>(Vec<(&'static str, &'a str, BTreeSet<i64>)>);

impl<'a> Owners<'a> {
    pub(crate) fn new(qs: &'a [Question]) -> Self {
        Self(
            qs.iter()
                .filter_map(|q| {
                    let (question, _) = q.id.split_once(':')?;
                    let kind = match question {
                        "hole.function" | "diameter.fit" => "size",
                        "hole.position" | "hole.location" => "location",
                        _ => return None,
                    };
                    let faces = q.faces.iter().chain(q.parts.iter().flat_map(|(_, f)| f));
                    Some((kind, q.id.as_str(), faces.copied().collect()))
                })
                .collect(),
        )
    }

    pub(crate) fn of(&self, row: &Dimension) -> impl Iterator<Item = &'a str> {
        let kind = kind(row);
        // A location to a curved end measures to the part's bound, whatever bores also open
        // on it there (GRM-01's ⌀8 and ⌀2.5 holes break out where the shank's side touches its
        // bound): no hole question owns it, so it is asked as its own row.
        let to_end = row
            .get("planner")
            .and_then(|p| p.get("supports"))
            .and_then(Value::as_array)
            .is_some_and(|supports| {
                supports.iter().any(|s| {
                    s.get("feature")
                        .and_then(Value::as_str)
                        .is_some_and(|f| f.starts_with("end:"))
                })
            });
        let on: BTreeSet<_> = face_ids(row, "faces")
            .chain(face_ids(row, "reference").filter(|_| kind == "location"))
            .collect();
        self.0
            .iter()
            .filter(move |(k, _, faces)| !to_end && *k == kind && !faces.is_disjoint(&on))
            .map(|(_, id, _)| *id)
    }
}

pub(crate) fn is_id(id: &str) -> bool {
    ["length:planes:", "location:holes:"].iter().any(|prefix| {
        id.strip_prefix(prefix).is_some_and(|faces| {
            !faces.is_empty() && faces.split(['.', '-']).all(|n| n.parse::<usize>().is_ok())
        })
    })
}

/// The value of a suggestion independent of the name of its reference face.
pub(crate) fn measure_text(value: &Value) -> Option<&str> {
    Some(value.as_str()?.split_once(" from ")?.0)
}

pub(crate) struct Suggestion {
    pub(crate) question: Question,
    pub(crate) dimension: Dimension,
}

/// A shared offset locates only the holes that still lack position PMI. Keep the
/// planner's representative, coverage and STEP carrier in agreement with the row.
fn unpositioned_location(row: &mut Dimension, positioned: impl Fn(i64) -> bool) -> Option<()> {
    if !measurement_id(row)?.starts_with("location:holes:") {
        return Some(());
    }
    if let Some(value) = row.get_mut("planner") {
        let mut plan: crate::dimensioning::Planned = serde_json::from_value(value.clone()).ok()?;
        let quiddity::dimensioning::Kind::Location { to, .. } = &mut plan.required.kind else {
            return Some(());
        };
        let alias = format!("coincident:{}", plan.required.id);
        if let Some(members) = plan.groups.get_mut(&alias) {
            let old_len = members.len();
            let has_position = |id: &str| {
                plan.supports
                    .iter()
                    .find(|s| s.feature == id)
                    .is_some_and(|s| s.faces.iter().any(|&f| positioned(f as i64)))
            };
            members.retain(|id| !has_position(id));
            let first = members.first()?;
            if members.len() == old_len {
                return Some(());
            }
            if !members.contains(&to.feature) {
                *to = plan.supports.iter().find(|s| &s.feature == first)?.clone();
            }
            plan.required.covers.retain(|id| !has_position(id));
            let faces = Value::from(to.faces.clone());
            let feature = to.feature.replacen("hole:", "holes:", 1);
            *value = serde_json::to_value(plan).ok()?;
            row.insert("faces".into(), faces);
            row.insert("feature".into(), Value::from(feature));
            return Some(());
        }
        return (!to.faces.iter().any(|&f| positioned(f as i64))).then_some(());
    }
    let faces: Vec<_> = face_ids(row, "faces").filter(|&f| !positioned(f)).collect();
    if faces.is_empty() {
        return None;
    }
    row.insert("faces".into(), Value::from(faces));
    Some(())
}

pub(crate) fn without_positioned(
    s: Suggestion,
    ctx: &Ctx<'_>,
    datums: &[Dimension],
) -> Option<Suggestion> {
    if ctx.positioned.is_empty() {
        return Some(s);
    }
    let Suggestion {
        question,
        dimension: mut row,
    } = s;
    unpositioned_location(&mut row, |f| ctx.positioned.contains(&f))?;
    if measurement_id(&row).is_some_and(|id| id == question.id) {
        Some(Suggestion {
            question,
            dimension: row,
        })
    } else {
        suggestion(&row, datums)
    }
}

fn support<T: ToString>(faces: &BTreeSet<T>) -> String {
    faces
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

pub(super) fn measurement_id(row: &Dimension) -> Option<String> {
    identity(
        row,
        &face_ids(row, "reference").collect(),
        &face_ids(row, "faces").collect(),
    )
}

fn identity(row: &Dimension, from: &BTreeSet<i64>, to: &BTreeSet<i64>) -> Option<String> {
    if kind(row) != "location" || from.is_empty() || to.is_empty() {
        return None;
    }
    let hole = row
        .get("feature")
        .and_then(Value::as_str)
        .is_some_and(|f| f.starts_with("holes:") || f.starts_with("hole_patterns"))
        || row.get("planner").is_some_and(|p| {
            let support = &p["required"]["kind"]["location"]["to"];
            support["plane"] == false
                && support["feature"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("hole:") || s.starts_with("pattern["))
        });
    let kind = if hole {
        "location:holes"
    } else {
        "length:planes"
    };
    // Distinct offsets can share the same pair of hole axes, but a plane fixes the axis.
    let axis = row.get("planner").and_then(|p| {
        let location = &p["required"]["kind"]["location"];
        (hole && location["from"]["plane"] == false)
            .then(|| {
                // quiddity 0.7 states a direction; a principal one keeps its axis's id.
                location["axis"].as_u64().or_else(|| {
                    let d: Vec<f64> = location["direction"]
                        .as_array()?
                        .iter()
                        .map(Value::as_f64)
                        .collect::<Option<_>>()?;
                    (0..3u64).find(|&k| d == quiddity::dimensioning::axis_direction(k as usize))
                })
            })
            .flatten()
    });
    Some(row_id(kind, from, to, axis))
}

fn row_id<T: Ord + std::fmt::Display>(
    kind: &str,
    from: &BTreeSet<T>,
    to: &BTreeSet<T>,
    axis: Option<u64>,
) -> String {
    let (a, b) = if kind == "length:planes" && to < from {
        (to, from)
    } else {
        (from, to)
    };
    let mut id = format!("{kind}:{}-{}", support(a), support(b));
    if let Some(axis) = axis {
        id.push_str(&format!("-{axis}"));
    }
    id
}

/// A planar length's identity, independent of which endpoint is the reference.
pub(crate) fn plane_length_id(from: &[usize], to: &[usize]) -> String {
    row_id(
        "length:planes",
        &from.iter().collect(),
        &to.iter().collect(),
        None,
    )
}

/// Rebind both supports of a measurement to a new revision, keeping its direction.
pub(crate) fn remap_id<E: From<&'static str>>(
    id: &str,
    map: impl Fn(usize) -> Result<usize, E>,
) -> Result<String, E> {
    let (kind, sides) = id.rsplit_once(':').ok_or("invalid measurement id")?;
    let mut sides = sides.split('-');
    let faces = |side: Option<&str>| {
        side.ok_or("missing measurement support")?
            .split('.')
            .map(|n| map(n.parse().map_err(|_| "invalid measurement support")?))
            .collect::<Result<BTreeSet<_>, _>>()
    };
    let from = faces(sides.next())?;
    let to = faces(sides.next())?;
    let axis = sides
        .next()
        .map(str::parse)
        .transpose()
        .map_err(|_| "invalid measurement axis")?;
    Ok(row_id(kind, &from, &to, axis))
}

fn suggestion(row: &Dimension, datums: &[Dimension]) -> Option<Suggestion> {
    let to: BTreeSet<_> = face_ids(row, "faces").collect();
    let from: BTreeSet<_> = face_ids(row, "reference").collect();
    let id = identity(row, &from, &to)?;
    let label = if id.starts_with("location:holes:") {
        "Hole location"
    } else {
        "Length"
    };
    let datum = datums.iter().find_map(|datum| {
        let faces: BTreeSet<_> = face_ids(datum, "faces").collect();
        (faces == from)
            .then(|| datum.get("letter")?.as_str())
            .flatten()
    });
    let reference = datum.map(str::to_owned).unwrap_or_else(|| {
        let noun = if from.len() == 1 { "face" } else { "faces" };
        format!(
            "{noun} {}",
            from.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        )
    });
    let text = format!("{} from {reference}", notation(row, "distance")?);
    let mut question = Question::new(
        id,
        "choice",
        format!("{label} {text}?"),
        to.into_iter().collect(),
    );
    question.title = Some(label.into());
    question.basis = "Measured on the part under the general tolerance.".into();
    question.source = Some(&crate::rule_sources::GENERAL_DIMENSION);
    question.options = vec![text.clone(), super::NONE.into()];
    question.default = Some(Value::String(text));
    let mut dimension = row.clone();
    dimension.insert("question".into(), Value::String(question.id.clone()));
    Some(Suggestion {
        question,
        dimension,
    })
}

/// A call-out's tolerance: an answer `±t` (t > 0 mm) to a planned dimension's question.
pub(crate) fn called_out(value: &Value) -> Option<f64> {
    value
        .as_str()?
        .trim()
        .strip_prefix('±')?
        .trim()
        .trim_end_matches("mm")
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|t| t.is_finite() && *t > 0.0)
}

/// The planned dimension called out: its own supports (a curved end's tangent point and face
/// as the plan gives them) and planned nominal, under `tolerance` rather than the general one.
pub(super) fn call_out(row: &mut Dimension, tolerance: f64) {
    row.shift_remove("general");
    row.insert("upper".into(), Value::from(tolerance));
    row.insert("lower".into(), Value::from(-tolerance));
    if let Some(planner) = row.get_mut("planner") {
        planner["required"]["tolerance"] = serde_json::json!({"explicit": "called out"});
    }
}

/// If the note itself was left as a gap, preserve the approved deviation on the dimension.
pub(super) fn explicit_limits(row: &mut Dimension) {
    if row.get("upper").is_none() {
        return;
    }
    row.shift_remove("general");
    if let Some(planner) = row.get_mut("planner") {
        planner["required"]["tolerance"] = serde_json::json!({"explicit": "approved limits"});
    }
}

/// A planned nominal as the writer writes it: at Specify's six decimal places in mm
/// (`writer.rs`), shortest (`32`, `56.855272`), so the value approved is the value saved and
/// read back.
fn nominal_text(nominal: f64) -> String {
    let text = crate::pyfmt::repr(crate::rules::round(nominal, 6) + 0.);
    text.strip_suffix(".0").map(str::to_owned).unwrap_or(text)
}

fn notation(row: &Dimension, key: &str) -> Option<String> {
    let nominal = row.get(key)?.as_f64()?;
    let mut text = nominal_text(nominal);
    if let Some(upper) = row.get("upper").and_then(Value::as_f64) {
        text.push_str(&format!(" ±{}", crate::pyfmt::g(upper)));
    }
    Some(text)
}

pub(super) fn suggestions(ctx: &Ctx<'_>, intent: &Intent, owners: &Owners<'_>) -> Vec<Suggestion> {
    // Legacy analyses have their own interview. With the feature table, keep
    // the planned position scheme's dimensions together with its position.
    let positioned: BTreeSet<_> = if ctx.has_table() {
        intent
            .requirements
            .iter()
            .filter(|r| kind(r) == "position")
            .flat_map(|r| face_ids(r, "faces"))
            .collect()
    } else {
        BTreeSet::new()
    };
    intent
        .general
        .iter()
        .filter(|r| owners.of(r).next().is_none())
        // A row reported not written (with its reason) is not offered: no answer could write it.
        .filter(|r| !r.contains_key("not_written_reason"))
        .filter_map(|r| {
            if !ctx.has_table() || (ctx.positioned.is_empty() && positioned.is_empty()) {
                return suggestion(r, &intent.datums);
            }
            let mut row = r.clone();
            unpositioned_location(&mut row, |f| {
                ctx.positioned.contains(&f) || positioned.contains(&f)
            })?;
            suggestion(&row, &intent.datums)
        })
        .collect()
}

/// What a general row's id says it measures: from one support to another, and the hole axis
/// a location between two holes is along.
struct Measured {
    hole: bool,
    from: BTreeSet<i64>,
    to: BTreeSet<i64>,
    axis: Option<u64>,
}

fn measured(id: &str) -> Option<Measured> {
    let (hole, rest) = match id.strip_prefix("location:holes:") {
        Some(rest) => (true, rest),
        None => (false, id.strip_prefix("length:planes:")?),
    };
    let mut sides = rest.split('-');
    let mut faces =
        || -> Option<BTreeSet<i64>> { sides.next()?.split('.').map(|n| n.parse().ok()).collect() };
    let (from, to) = (faces()?, faces()?);
    let axis = sides.next().map(str::parse).transpose().ok()?;
    Some(Measured {
        hole,
        from,
        to,
        axis,
    })
}

/// Whether the row `new` measures between the supports of `old` (both ids in one revision),
/// either support having gained faces: a reference plane grown by a coplanar face, or a
/// curved end now also touched by a chamfer. A length's id does not say which side is which.
pub(crate) fn grows_into(old: &str, new: &str) -> bool {
    let (Some(old), Some(new)) = (measured(old), measured(new)) else {
        return false;
    };
    old.hole == new.hole
        && old.axis == new.axis
        && ((old.from.is_subset(&new.from) && old.to.is_subset(&new.to))
            || (!old.hole && old.from.is_subset(&new.to) && old.to.is_subset(&new.from)))
}

/// The same support: the same faces, or one plane grown or shrunk within its coplanar group.
fn same_support(ctx: &Ctx<'_>, a: &BTreeSet<i64>, b: &BTreeSet<i64>) -> bool {
    if a == b {
        return true;
    }
    if !(a.is_subset(b) || b.is_subset(a)) {
        return false;
    }
    let faces: Option<Vec<_>> = a.union(b).map(|&f| ctx.faces.get(f)).collect();
    let Some(faces) = faces.filter(|f| f.iter().all(|f| f.plane.is_some())) else {
        return false;
    };
    faces
        .iter()
        .all(|f| super::datums::coplanar(faces[0], f).unwrap_or(false))
}

/// Two plane supports square to one line: a measurement from either is along it.
fn parallel_planes(ctx: &Ctx<'_>, a: &BTreeSet<i64>, b: &BTreeSet<i64>) -> bool {
    let normal = |faces: &BTreeSet<i64>| Some(ctx.faces.get(*faces.first()?)?.plane?.normal);
    normal(a)
        .zip(normal(b))
        .is_some_and(|(a, b)| haecceity::measure::parallel(a, b))
}

/// Whether the offered row measures what `old` measured: the same located feature or far
/// plane, along the same line, whatever it is now measured from.
fn measures_same(ctx: &Ctx<'_>, old: &Measured, offered: &Suggestion) -> bool {
    let Some(new) = measured(&offered.question.id) else {
        return false;
    };
    let from: BTreeSet<_> = face_ids(&offered.dimension, "reference").collect();
    let to: BTreeSet<_> = face_ids(&offered.dimension, "faces").collect();
    same_measurement(ctx, old, &new, &from, &to)
}

/// Whether `new`, measured `from` one support `to` another, measures what `old` measured.
fn same_measurement(
    ctx: &Ctx<'_>,
    old: &Measured,
    new: &Measured,
    from: &BTreeSet<i64>,
    to: &BTreeSet<i64>,
) -> bool {
    if old.hole != new.hole {
        return false;
    }
    if old.hole {
        new.axis == old.axis
            && same_support(ctx, to, &old.to)
            && (old.axis.is_some() || parallel_planes(ctx, from, &old.from))
    } else {
        // A length's id does not say which end was its reference.
        (same_support(ctx, to, &old.to) && parallel_planes(ctx, from, &old.from))
            || (same_support(ctx, to, &old.from) && parallel_planes(ctx, from, &old.to))
    }
}

/// The row the file states that measures what `old` measured, with what the file states
/// of it: the saved answer's question is the file's now.
fn stated_measurement<'c>(ctx: &'c Ctx<'_>, old: &Measured) -> Option<(&'c str, String)> {
    let rows = ctx.analysis.get("table")?.get("rows")?.as_array()?;
    rows.iter()
        .filter(|r| r["state"] == "stated")
        .find_map(|r| {
            let id = r["id"].as_str()?;
            let new = measured(id)?;
            // A stated length's id does not say which end it is measured from either.
            let same = same_measurement(ctx, old, &new, &new.from, &new.to)
                || (!new.hole && same_measurement(ctx, old, &new, &new.to, &new.from));
            let text = match &r["value"] {
                Value::String(text) => text.clone(),
                Value::Null => String::new(),
                other => other.to_string(),
            };
            same.then_some((id, text))
        })
}

/// Saved answers to general rows the plan no longer has, because the reference they were
/// measured from moved (a datum given to another face, a reference plane grown by a coplanar
/// face): each follows the one offered row that measures the same thing from the new
/// reference, which records it in [`Question::follows`]. An answer no row, or more than one,
/// could take is left (and the rows open); it is returned with why, to be reported.
pub(super) fn follow(
    ctx: &Ctx<'_>,
    planned: &[Dimension],
    offered: &mut [Suggestion],
    answers: &Map<String, Value>,
) -> Vec<(String, String)> {
    let planned: BTreeSet<String> = planned.iter().filter_map(measurement_id).collect();
    let stated = ctx.table_stated();
    let saved: Vec<(&String, Measured)> = answers
        .keys()
        .filter(|id| {
            is_id(id)
                && !planned.contains(*id)
                && !stated.contains(id.as_str())
                && !offered.iter().any(|s| &s.question.id == *id)
        })
        .filter_map(|id| Some((id, measured(id)?)))
        .collect();
    if saved.is_empty() {
        return Vec::new();
    }
    let candidates: Vec<Vec<usize>> = saved
        .iter()
        .map(|(_, old)| {
            (0..offered.len())
                .filter(|&i| measures_same(ctx, old, &offered[i]))
                .collect()
        })
        .collect();
    let mut unfollowed = Vec::new();
    let mut follows = Vec::new();
    for ((id, old), found) in saved.iter().zip(&candidates) {
        let ids = |rows: &[usize]| {
            rows.iter()
                .map(|&i| offered[i].question.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let why = match found.as_slice() {
            [] => match stated_measurement(ctx, old) {
                Some((row, text)) => {
                    let value = answers
                        .get(*id)
                        .map(|v| crate::choices::short_repr(v, 6))
                        .unwrap_or_default();
                    let text = if text.is_empty() {
                        String::new()
                    } else {
                        format!(" ({text})")
                    };
                    format!(
                        "is not asked: the file now states {row}{text}, so the saved {id} = \
                         {value} no longer applies"
                    )
                }
                None => {
                    "is not asked: no general dimension now measures what it measured".to_string()
                }
            },
            &[i] => {
                let rivals: Vec<&str> = saved
                    .iter()
                    .zip(&candidates)
                    .filter(|((other, _), c)| other != id && c.contains(&i))
                    .map(|((other, _), _)| other.as_str())
                    .collect();
                let row = &offered[i].question.id;
                if answers.contains_key(row) {
                    format!(
                        "is not asked: its reference has moved, and {row} now measures what it \
                         measured, with its own answer"
                    )
                } else if rivals.is_empty() {
                    follows.push((i, (*id).clone()));
                    continue;
                } else {
                    format!(
                        "is not asked: its reference has moved, and {row} now measures what it \
                         and {} measured; answer that row",
                        rivals.join(", ")
                    )
                }
            }
            several => format!(
                "is not asked: its reference has moved, and {} each measure what it measured; \
                 answer the one meant",
                ids(several)
            ),
        };
        unfollowed.push(((*id).clone(), why));
    }
    for (i, id) in follows {
        offered[i].question.follows = Some(id);
    }
    unfollowed
}
