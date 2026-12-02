//! Haecceity's semantic/presentation documents with Specify's interview metadata.
//! `Scene` caches the parsed source; answering never reloads STEP or geometry.
use std::collections::{BTreeMap, BTreeSet};

use haecceity::{
    json::{self as wire, Semantic, presentation},
    p21::Document,
    pmi::{self, NoteOwner, PartId, PartPmi},
    step,
};
use serde_json::{Map, Value, json};

use crate::{api, characteristics, part::LoadedPart, pmi_origin, resume, writer};

mod notes;

type PlannedScene = (
    Semantic,
    Map<String, Value>,
    BTreeMap<String, usize>,
    Option<Written>,
);

/// What Save writes of a plan that shows suggestions too (#348): the plan of the answers less
/// the suggestions, laid out on its own so a suggestion never moves a callout Save writes. Each
/// of its requirements the shown plan has too is named by the shown plan's id (`ids`).
struct Written {
    semantic: Semantic,
    ids: BTreeSet<String>,
    /// What is shown beside it, planned on its own, each of its items the shown plan has named
    /// as the plan names it (`beside_ids`); `None` when nothing is.
    beside: Option<Semantic>,
    beside_ids: BTreeSet<String>,
}

impl Written {
    /// What Save writes laid out as Save lays it out, and what is beside it around it
    /// ([`presentation::generated_around`]): Save's layout never moves. With the beside items
    /// no spot clear of it was found for, named.
    fn arranged(
        &self,
        loaded: &LoadedPart,
    ) -> Result<(presentation::Presentation, Vec<String>), String> {
        let mut graphics =
            presentation::generated(&self.semantic, &loaded.part).map_err(|e| e.to_string())?;
        // Save's items the shown plan names, and its notes block.
        graphics.items.retain(|id, _| !id.starts_with(WRITTEN));
        let Some(beside) = &self.beside else {
            return Ok((graphics, Vec::new()));
        };
        let arranged = presentation::generated_around(beside, &loaded.part, &graphics)
            .map_err(|e| e.to_string())?;
        let mut around = arranged.presentation;
        // A graphic named as one of Save's (each layout names its notes block
        // `generated:general-notes`) is renamed, with its plane and view: they are two.
        let taken: BTreeSet<String> = graphics
            .items
            .values()
            .flatten()
            .chain(&graphics.unlinked)
            .filter_map(|g| g.id.clone())
            .collect();
        let beside = |id: &str| format!("{id}/beside");
        let mut renamed = BTreeMap::new();
        for g in around
            .items
            .values_mut()
            .flatten()
            .chain(&mut around.unlinked)
        {
            if let Some(id) = g.id.clone().filter(|id| taken.contains(id)) {
                g.id = Some(beside(&id));
                if let Some(plane) = g.plane_id.take() {
                    g.plane_id = Some(beside(&plane));
                    let to = beside(&plane);
                    renamed.insert(plane, to);
                }
                renamed.insert(id.clone(), beside(&id));
            }
        }
        for plane in &mut around.planes {
            if let Some(id) = renamed.get(&plane.id) {
                plane.id = id.clone();
            }
        }
        for view in &mut around.views {
            if let Some(plane) = view.id.strip_suffix("/view").and_then(|p| renamed.get(p)) {
                view.id = format!("{plane}/view");
            }
            for g in &mut view.graphics {
                if let Some(id) = renamed.get(g) {
                    *g = id.clone();
                }
            }
        }
        // A datum of Save's its tolerances cite is drawn where Save draws it: an item of Save's
        // is never drawn from the layout beside it.
        around.items.retain(|id, _| {
            !graphics.items.contains_key(id)
                && (self.beside_ids.contains(id)
                    || !(self.ids.contains(id) || id.starts_with(WRITTEN)))
        });
        debug_assert!(around.items.keys().all(|id| !self.ids.contains(id)));
        graphics.items.extend(around.items);
        graphics.unlinked.extend(around.unlinked);
        let used: BTreeSet<String> = graphics
            .items
            .values()
            .flatten()
            .chain(&graphics.unlinked)
            .filter_map(|g| g.plane_id.clone())
            .collect();
        graphics.planes.extend(around.planes);
        graphics.planes.retain(|p| used.contains(&p.id));
        graphics.views.extend(around.views);
        graphics.views.retain(|v| {
            graphics
                .planes
                .iter()
                .any(|p| v.id == format!("{}/view", p.id))
        });
        Ok((graphics, arranged.warnings))
    }
}

/// Every id of `semantic`'s document, its units' among them, sorted: a presentation's
/// `semantic_ids`, as haecceity lists them.
fn semantic_ids(semantic: &Semantic) -> Result<Vec<String>, String> {
    let mut ids: Vec<String> = semantic.ids.values().flatten().cloned().collect();
    let encoded = wire::to_value(semantic).map_err(|e| e.to_string())?;
    for table in ["length", "angle", "density", "other"] {
        ids.extend(
            encoded["units"][table]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|unit| unit["id"].as_str().map(str::to_string)),
        );
    }
    ids.sort();
    Ok(ids)
}

/// The prefix of an id of a plan laid out apart that the shown plan does not name.
const WRITTEN: &str = "apart/";

/// Save's own plan of the answers it writes ([`Scene::saved_plan`]).
struct SavedPlan {
    intent: crate::rules::Intent,
    pmi: PartPmi,
    /// Each requirement's id ([`requirement_id`]), by its collection and index.
    ids: BTreeMap<(String, usize), String>,
}

/// What `all` (the intent of every answer shown, suggestions among them) makes beside what Save
/// writes (`saved`, its own intent): each requirement of an id Save's has none of (one Save holds
/// back, as a position waiting for the datums it cites, with its general dimensions, or a
/// suggestion's), each datum Save writes none of, each part setting Save writes none of. A
/// requirement of an id Save's has is Save's, as Save writes it ("46 ±0.3" where a suggested
/// general tolerance would leave "46").
fn besides(saved: &crate::rules::Intent, all: crate::rules::Intent) -> crate::rules::Intent {
    let ids: BTreeSet<String> = saved
        .requirements
        .iter()
        .chain(&saved.general)
        .map(requirement_id)
        .collect();
    let letters: BTreeSet<&str> = saved
        .datums
        .iter()
        .filter_map(|d| d.get("letter").and_then(Value::as_str))
        .collect();
    let mut beside = crate::rules::Intent::new(all.binding.clone());
    beside.datums = all
        .datums
        .into_iter()
        .filter(|d| {
            d.get("letter")
                .and_then(Value::as_str)
                .is_none_or(|l| !letters.contains(l))
        })
        .collect();
    beside.requirements = all
        .requirements
        .into_iter()
        .filter(|r| !ids.contains(&requirement_id(r)))
        .collect();
    beside.general = all
        .general
        .into_iter()
        .filter(|r| !ids.contains(&requirement_id(r)))
        .collect();
    beside.part = all
        .part
        .into_iter()
        .filter(|(key, _)| !saved.part.contains_key(key))
        .collect();
    beside
}

/// The intent shown: what Save writes, with what is beside it ([`besides`]).
fn shown_intent(
    saved: &crate::rules::Intent,
    beside: &crate::rules::Intent,
    all: &crate::rules::Intent,
) -> crate::rules::Intent {
    let mut intent = saved.clone();
    // A general dimension Save's plan names the answer approving (a diameter left to the general
    // tolerance) is the general tolerance's, with no question of its own, as the plan of the
    // answers shows it (#338) and the file Save writes keeps it.
    let unasked: BTreeSet<String> = all
        .general
        .iter()
        .filter(|r| r.get("question").is_none())
        .map(requirement_id)
        .collect();
    for r in &mut intent.general {
        if unasked.contains(&requirement_id(r)) {
            r.remove("question");
        }
    }
    intent.datums.extend(beside.datums.iter().cloned());
    intent
        .requirements
        .extend(beside.requirements.iter().cloned());
    intent.general.extend(beside.general.iter().cloned());
    intent
        .part
        .extend(beside.part.iter().map(|(k, v)| (k.clone(), v.clone())));
    intent
}

/// `pmi` without each dimension, tolerance, thread and knurl whose requirement id (`at`) is in
/// `saved` and that nothing kept refers to (a frame on a dimension, a relation), with the notes and
/// attributes on what goes; `at` renumbered as they are. A datum stays: a frame cites it.
fn without(
    mut pmi: PartPmi,
    at: BTreeMap<(String, usize), String>,
    saved: &BTreeSet<String>,
) -> (PartPmi, BTreeMap<(String, usize), String>) {
    let gone = |c: &str, i: usize| {
        at.get(&(c.to_string(), i))
            .is_some_and(|id| saved.contains(id))
    };
    let related: BTreeSet<usize> = pmi
        .tolerance_relations
        .iter()
        .flat_map(|r| [r.relating.0, r.related.0])
        .collect();
    let keep_t: Vec<bool> = (0..pmi.tolerances.len())
        .map(|i| !gone("tolerances", i) || related.contains(&i))
        .collect();
    let targeted: BTreeSet<usize> = pmi
        .tolerances
        .iter()
        .zip(&keep_t)
        .filter(|(_, k)| **k)
        .filter_map(|(t, _)| match t.target {
            pmi::ToleranceTarget::Dimension(d) => Some(d.0),
            _ => None,
        })
        .collect();
    let keep_d: Vec<bool> = (0..pmi.dimensions.len())
        .map(|i| !gone("dimensions", i) || targeted.contains(&i))
        .collect();
    let keep_th: Vec<bool> = (0..pmi.threads.len())
        .map(|i| !gone("threads", i))
        .collect();
    let keep_k: Vec<bool> = (0..pmi.knurls.len()).map(|i| !gone("knurls", i)).collect();
    // Each kept item's new index.
    let renumber = |keep: &[bool]| -> Vec<Option<usize>> {
        let mut n = 0;
        keep.iter()
            .map(|k| {
                k.then(|| {
                    n += 1;
                    n - 1
                })
            })
            .collect()
    };
    let (new_d, new_t) = (renumber(&keep_d), renumber(&keep_t));
    let (new_th, new_k) = (renumber(&keep_th), renumber(&keep_k));
    fn retain<T>(v: &mut Vec<T>, keep: &[bool]) {
        let mut i = 0;
        v.retain(|_| {
            i += 1;
            keep[i - 1]
        });
    }
    retain(&mut pmi.dimensions, &keep_d);
    retain(&mut pmi.tolerances, &keep_t);
    retain(&mut pmi.threads, &keep_th);
    retain(&mut pmi.knurls, &keep_k);
    for t in &mut pmi.tolerances {
        if let pmi::ToleranceTarget::Dimension(d) = &mut t.target
            && let Some(n) = new_d[d.0]
        {
            d.0 = n;
        }
    }
    for r in &mut pmi.tolerance_relations {
        for t in [&mut r.relating, &mut r.related] {
            if let Some(n) = new_t[t.0] {
                t.0 = n;
            }
        }
    }
    // What is on a requirement that goes goes with it; the rest follows its owner.
    let owner = |on: &mut Option<NoteOwner>| -> bool {
        match on {
            Some(NoteOwner::Dimension(d)) => new_d[d.0].map(|n| d.0 = n).is_some(),
            Some(NoteOwner::Tolerance(t)) => new_t[t.0].map(|n| t.0 = n).is_some(),
            _ => true,
        }
    };
    pmi.notes.retain_mut(|n| owner(&mut n.on));
    pmi.attributes.retain_mut(|a| owner(&mut a.on));
    let at = at
        .into_iter()
        .filter_map(|((c, i), id)| {
            let n = match c.as_str() {
                "dimensions" => new_d[i]?,
                "tolerances" => new_t[i]?,
                "threads" => new_th[i]?,
                "knurls" => new_k[i]?,
                _ => i,
            };
            Some(((c, n), id))
        })
        .collect();
    (pmi, at)
}

/// [`besides`] to be planned on its own: with Save's datums its tolerances cite.
fn citing(saved: &crate::rules::Intent, beside: &crate::rules::Intent) -> crate::rules::Intent {
    let cited: BTreeSet<&str> = beside
        .requirements
        .iter()
        .chain(&beside.general)
        .filter_map(|r| r.get("datums").and_then(Value::as_array))
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut intent = beside.clone();
    let datums: Vec<_> = saved
        .datums
        .iter()
        .filter(|d| {
            d.get("letter")
                .and_then(Value::as_str)
                .is_some_and(|l| cited.contains(l))
        })
        .cloned()
        .collect();
    intent.datums.splice(0..0, datums);
    intent
}

/// A scene with each id's item in the file's PMI, `(collection, index)`.
type IndexedScene = (Value, BTreeMap<String, (String, usize)>);

type Bindings = BTreeMap<(String, usize), (String, Value, usize)>;

/// A scene item's status is the feature table's state of the requirement it belongs to (ADR
/// P11, D3): the file states it, it is planned (a preview: for an open gap, or a change of what
/// the file states, [`Scene::changed`]), or it was decided none. Who wrote an item, and whether a
/// value was answered or suggested, is never shown.
const STATED: &str = "stated";
const GAP: &str = "gap";
const DECIDED_NONE: &str = "decided_none";

const NUMBERED: [&str; 6] = [
    "datums",
    "dimensions",
    "tolerances",
    "surface_textures",
    "threads",
    "knurls",
];

pub struct Scene {
    doc: Document,
    read: pmi::PmiRead,
    index: usize,
    stored: Option<Map<String, Value>>,
    /// Read for `diff`: the file's PMI only, whoever wrote it.
    of_file: bool,
    /// The file's requirements' names ([`Scene::names`]), made once: they depend on the file only.
    names: std::sync::OnceLock<Option<Map<String, Value>>>,
}

impl Scene {
    pub fn new(loaded: &LoadedPart) -> Result<Self, String> {
        Self::with(loaded, None)
    }

    /// [`Scene::new`] with `loaded`'s features already recognised, when the caller has them.
    pub(crate) fn with(
        loaded: &LoadedPart,
        features: Option<&[crate::features::Feature]>,
    ) -> Result<Self, String> {
        let doc = Document::parse(loaded.bytes.to_vec()).map_err(|e| e.to_string())?;
        let defs = step::read_part_definitions(&loaded.bytes).map_err(|e| e.to_string())?;
        let read = crate::pmi_read::read(&doc, &defs).map_err(|e| e.to_string())?;
        let stored = match features {
            Some(features) => resume::answers_with(loaded, features),
            None => resume::answers_for(loaded),
        }
        .map_err(|e| e.to_string())?;
        Ok(Self {
            doc,
            read,
            index: loaded.binding.part,
            stored,
            of_file: false,
            names: std::sync::OnceLock::new(),
        })
    }

    /// The file's PMI only, read as any file's is: no stored answers are read, so nothing
    /// depends on which tool wrote an item (ADR P11). For `diff`.
    pub(crate) fn of_file(loaded: &LoadedPart) -> Result<Self, String> {
        let doc = Document::parse(loaded.bytes.to_vec()).map_err(|e| e.to_string())?;
        let defs = step::read_part_definitions(&loaded.bytes).map_err(|e| e.to_string())?;
        let read = crate::pmi_read::read(&doc, &defs).map_err(|e| e.to_string())?;
        Ok(Self {
            doc,
            read,
            index: loaded.binding.part,
            stored: None,
            of_file: true,
            names: std::sync::OnceLock::new(),
        })
    }

    /// The file's requirements in current semantic notation, for a revision comparison.
    pub(crate) fn file_comparison(&self, loaded: &LoadedPart) -> Result<Value, String> {
        self.file(loaded, None, true)
    }

    pub(crate) fn carries_numbers(&self, answers: &Map<String, Value>) -> Result<bool, String> {
        characteristics::carries_history(&self.read.parts[self.index], answers)
    }

    /// `None` shows only the file; `Some` shows the current answers. Stored origin/source are authoritative when showing the file.
    pub fn scene(
        &self,
        loaded: &LoadedPart,
        analysis: Option<&Value>,
        answers: Option<&Map<String, Value>>,
    ) -> Result<Value, String> {
        let mut scene =
            self.scene_mode(loaded, analysis, answers, false, None, &BTreeSet::new())?;
        self.link_targets(loaded, &mut scene);
        Ok(scene)
    }

    /// Each datum target the scene draws (#395's symbols) is shown as its datum is: with the
    /// datum's status and question (`datum`: the datum's id), and on the faces haecceity
    /// reports the target on (`faces`: stated, or measured for a target placed on a point,
    /// [`pmi::target_faces`]), which the file's own link may not name.
    fn link_targets(&self, loaded: &LoadedPart, scene: &mut Value) {
        let found = pmi::target_faces(&loaded.part, &self.read.parts[self.index]);
        let faces_of = |label: &str, number: u64| -> Option<Vec<usize>> {
            found
                .iter()
                .find(|t| t.label.as_str() == label && u64::from(t.number) == number)
                .and_then(|t| match &t.faces {
                    pmi::TargetOn::Stated(f) | pmi::TargetOn::Measured(f) => {
                        Some(f.iter().map(|f| f.0).collect())
                    }
                    _ => None,
                })
        };
        let numbers: BTreeMap<String, u64> = scene["pmi"]["pmi"]["datum_targets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| {
                Some((
                    t["id"].as_str()?.to_string(),
                    t["value"]["number"].as_u64()?,
                ))
            })
            .collect();
        let mut links = Vec::new();
        for d in scene["pmi"]["pmi"]["datums"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let (Some(id), Some(label)) = (d["id"].as_str(), d["value"]["label"].as_str()) else {
                continue;
            };
            for target in d["value"]["targets"].as_array().into_iter().flatten() {
                if let Some(target) = target.as_str() {
                    let faces = numbers.get(target).and_then(|&n| faces_of(label, n));
                    links.push((target.to_string(), id.to_string(), faces));
                }
            }
        }
        let Some(overlay) = scene["specify"].as_object_mut() else {
            return;
        };
        for (target, datum, faces) in links {
            let of_datum = overlay.get(&datum).cloned().unwrap_or_else(|| json!({}));
            let meta = overlay.entry(target).or_insert_with(|| json!({}));
            for key in ["status", "question"] {
                match of_datum.get(key) {
                    Some(v) => meta[key] = v.clone(),
                    None => {
                        if let Some(m) = meta.as_object_mut() {
                            m.remove(key);
                        }
                    }
                }
            }
            meta["datum"] = json!(datum);
            if let Some(faces) = faces {
                meta["faces"] = json!(faces);
            }
        }
    }

    // Revision comparisons need current semantic notation, never stale As Drawn text.
    pub(crate) fn comparison(
        &self,
        loaded: &LoadedPart,
        analysis: &Value,
        answers: Option<&Map<String, Value>>,
    ) -> Result<Value, String> {
        self.scene_mode(
            loaded,
            Some(analysis),
            answers,
            true,
            None,
            &BTreeSet::new(),
        )
    }

    fn plans_add(&self) -> bool {
        // ADR P11: answers are added to the file's PMI, whoever wrote it.
        has_pmi(&self.read.parts[self.index])
    }

    fn scene_mode(
        &self,
        loaded: &LoadedPart,
        analysis: Option<&Value>,
        answers: Option<&Map<String, Value>>,
        comparison: bool,
        prepared: Option<(PlannedScene, &Value)>,
        suggested: &BTreeSet<String>,
    ) -> Result<Value, String> {
        let before = &self.read.parts[self.index];
        let foreign = self.plans_add();
        if let Some(answers) = answers
            && foreign
            && prepared.is_none()
            && !comparison
            && !self.of_file
            && let Some(scene) = self.changed(loaded, analysis, answers, suggested)?
        {
            return Ok(scene);
        }
        if let Some(answers) = answers {
            let owned;
            let analysis = match analysis {
                Some(a) => a,
                None => {
                    owned = api::analyse(loaded).map_err(|e| e.to_string())?;
                    &owned
                }
            };
            if foreign {
                // The file's datums keep their names in the plan that adds to them.
                self.names(loaded, Some(analysis))?;
            }
            let ((semantic, metadata, counts, written), file) = match prepared {
                Some((plan, file)) => (plan, Some(file)),
                None => (
                    self.planned(
                        loaded,
                        analysis,
                        answers,
                        foreign,
                        suggested,
                        !foreign && !comparison && !self.of_file,
                    )?,
                    None,
                ),
            };
            // Reusing a foreign datum does not author a new item or redraw its callout.
            if foreign
                && semantic.pmi.material.is_none()
                && !metadata.values().any(|meta| meta["status"] == GAP)
            {
                return self.file(loaded, self.names(loaded, Some(analysis))?, comparison);
            }
            // What Save writes is laid out as Save lays it out, and what is shown beside it
            // (suggestions, answers Save holds back) around it, never moving it (#348).
            let (mut graphics, placement) = match &written {
                Some(written) => {
                    let (mut graphics, warnings) = written.arranged(loaded)?;
                    // The presentation is the shown plan's, as `generated` would list its ids.
                    graphics.semantic_ids = semantic_ids(&semantic)?;
                    (graphics, Some(warnings))
                }
                None => (
                    presentation::generated(&semantic, &loaded.part).map_err(|e| e.to_string())?,
                    None,
                ),
            };
            if foreign {
                let mut planes = std::collections::BTreeSet::new();
                for id in &semantic.ids["datums"] {
                    if metadata
                        .get(id)
                        .is_some_and(|meta| meta["status"] == STATED)
                        && let Some(rows) = graphics.items.remove(id)
                    {
                        planes.extend(rows.into_iter().filter_map(|graphic| graphic.plane_id));
                    }
                }
                graphics.planes.retain(|plane| !planes.contains(&plane.id));
            }
            // A patterned item's name says its count; its drawn text is haecceity's, as Save
            // writes it (#335: a count put in the text landed in a position frame's first cell).
            // haecceity draws a patterned size with its count ("4× ⌀5.5 H11", rc.7) and names it
            // so: it is not prefixed again. The count belongs on the size (ISO 129-1, ASME Y14.5
            // §1.9.5), so a frame on a feature whose size shows it is not named with it either.
            let faces = |f: pmi::FeatureId| crate::existing::faces_of(&semantic.pmi, &[f]);
            let counted_sizes: Vec<Vec<usize>> = semantic.ids["dimensions"]
                .iter()
                .zip(&semantic.pmi.dimensions)
                .filter_map(|(id, d)| match d.kind {
                    pmi::DimensionKind::Size { feature, .. }
                        if graphics.items.get(id).is_some_and(|items| {
                            items
                                .iter()
                                .any(|g| leading_count(&g.name).is_some_and(|n| n > 1))
                        }) =>
                    {
                        Some(faces(feature))
                    }
                    _ => None,
                })
                .collect();
            // A frame and a size are on one feature when they stand for the same faces (a
            // position frame is on the holes' axes, the size on the pattern).
            let frame_counted = |id: &String| {
                semantic.ids["tolerances"]
                    .iter()
                    .zip(&semantic.pmi.tolerances)
                    .any(|(tid, t)| {
                        tid == id
                            && matches!(&t.target, pmi::ToleranceTarget::Feature(f)
                                if counted_sizes.contains(&faces(*f)))
                    })
            };
            for (id, count) in counts {
                if comparison || count <= 1 || frame_counted(&id) {
                    continue;
                }
                if let Some(items) = graphics.items.get_mut(&id) {
                    for item in items {
                        if !item.name.starts_with(&format!("{count}×")) {
                            item.name = format!("{count}× {}", item.name);
                        }
                    }
                }
            }
            let mut result = encode(&semantic, graphics, metadata)?;
            // The file scene's ids (renamed to the plan's stable ids for a file Specify wrote),
            // by collection and index, so the combined notes block is keyed as its rows are.
            let mut file_ids = BTreeMap::new();
            if foreign {
                let (file, index) = self.file_indexed(
                    loaded,
                    self.names(loaded, Some(analysis))?,
                    comparison,
                    None,
                )?;
                file_ids = index;
                merge(&mut result, file, comparison)?;
            } else if comparison {
                // Replace plans rebuild Specify requirements; keep CAD requirements even
                // when the source also contains saved interview answers.
                let mut file = match file {
                    Some(file) => file.clone(),
                    None => {
                        self.scene_mode(loaded, Some(analysis), None, true, None, &BTreeSet::new())?
                    }
                };
                let existing: std::collections::BTreeSet<String> = file["specify"]
                    .as_object()
                    .ok_or("invalid metadata")?
                    .iter()
                    .filter(|(_, meta)| meta["status"] == STATED)
                    .map(|(id, _)| id.clone())
                    .collect();
                let replaced: std::collections::BTreeSet<String> = file["specify"]
                    .as_object()
                    .ok_or("invalid metadata")?
                    .keys()
                    .filter(|id| !existing.contains(*id))
                    .cloned()
                    .collect();
                for rows in file["pmi"]["pmi"]
                    .as_object_mut()
                    .ok_or("invalid PMI")?
                    .values_mut()
                {
                    if let Some(rows) = rows.as_array_mut() {
                        rows.retain(|row| {
                            row["id"].as_str().is_some_and(|id| !replaced.contains(id))
                        });
                    }
                }
                file["specify"]
                    .as_object_mut()
                    .ok_or("invalid metadata")?
                    .retain(|id, _| existing.contains(id));
                file["presentation"]["items"]
                    .as_object_mut()
                    .ok_or("invalid graphics")?
                    .retain(|id, _| existing.contains(id));
                // This is a scene of the retained CAD requirements, not the whole
                // file. Remove replaced identities along with their semantic rows
                // before merging it into the rebuilt answer scene.
                file["presentation"]["semantic_ids"]
                    .as_array_mut()
                    .ok_or("invalid semantic ids")?
                    .retain(|id| id.as_str().is_some_and(|id| !replaced.contains(id)));
                // Only notation is consumed here; the two generated layouts may place
                // the same part note differently when the file has extra foreign PMI.
                file["presentation"]["planes"] = json!([]);
                file["presentation"]["views"] = json!([]);
                merge(&mut result, file, comparison)?;
            }
            let original = foreign
                .then(|| {
                    wire::identify(
                        before.clone(),
                        Some(&self.read.identifiers.parts[self.index]),
                    )
                    .map_err(|e| e.to_string())
                    .map(|mut original| {
                        for (id, (collection, i)) in file_ids {
                            if let Some(slot) = original
                                .ids
                                .get_mut(&collection)
                                .and_then(|ids| ids.get_mut(i))
                            {
                                *slot = id;
                            }
                        }
                        original
                    })
                })
                .transpose()?;
            match placement {
                // Its notes blocks are Save's and the suggested settings', as laid out.
                Some(warnings) => {
                    notes::aliased_material(&mut result, &semantic);
                    result["placement_warnings"] = json!(warnings);
                }
                None => notes::combined(&mut result, &semantic, original.as_ref(), loaded)?,
            }
            return Ok(result);
        }
        self.file(loaded, self.names(loaded, analysis)?, comparison)
    }

    /// The scene of `answers` that change rows the file states (an answer other than the file's
    /// value), drawn as Save writes them (Paul, 2026-11-29): the changes applied in memory, as
    /// Save applies them ([`writer::apply`]), and that file's scene drawn for the other answers.
    /// Each requirement a change writes is planned, not yet stated (`gap`): unsaved; what it
    /// replaces is not drawn, and what it keeps (a frame's basic dimensions) stays stated.
    /// `None` when no answer changes a stated row, or Save would refuse the changes (the file's
    /// own requirement is drawn, and the review names why).
    fn changed(
        &self,
        loaded: &LoadedPart,
        analysis: Option<&Value>,
        answers: &Map<String, Value>,
        suggested: &BTreeSet<String>,
    ) -> Result<Option<Value>, String> {
        let owned;
        let analysis = match analysis {
            Some(a) => a,
            None => {
                owned = api::analyse(loaded).map_err(|e| e.to_string())?;
                &owned
            }
        };
        let Ok(table) =
            serde_json::from_value::<crate::feature_table::FeatureTable>(analysis["table"].clone())
        else {
            return Ok(None);
        };
        let mut list = crate::edits::EditList::default();
        for row in &table.rows {
            if row.state != crate::feature_table::State::Stated {
                continue;
            }
            let Some(to) = answers.get(&row.id) else {
                continue;
            };
            let stated = crate::edits::stated_value(row);
            if *to != stated && Some(to) != row.value.as_ref() {
                list.change.insert(
                    row.id.clone(),
                    crate::edits::Change {
                        to: to.clone(),
                        expect: stated,
                    },
                );
            }
        }
        if list.change.is_empty() {
            return Ok(None);
        }
        let Ok(applied) = writer::apply::apply(loaded, &list) else {
            return Ok(None);
        };
        if applied.unchanged {
            return Ok(None);
        }
        let part = loaded.binding.part;
        let changed = crate::part::File::of_bytes(&loaded.path, applied.bytes)
            .and_then(|f| f.load(Some(part)))
            .map_err(|e| e.to_string())?;
        let rest: Map<String, Value> = answers
            .iter()
            .filter(|(q, _)| !list.change.contains_key(*q))
            .map(|(q, v)| (q.clone(), v.clone()))
            .collect();
        let after = api::analyse(&changed).map_err(|e| e.to_string())?;
        let mut scene = Scene::new(&changed)?.scene_mode(
            &changed,
            Some(&after),
            Some(&rest),
            false,
            None,
            suggested,
        )?;
        let file = self.file(loaded, self.names(loaded, Some(analysis))?, false)?;
        let rows = |scene: &Value| -> BTreeMap<String, Value> {
            scene["pmi"]["pmi"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(_, rows)| rows.as_array())
                .flatten()
                .filter_map(|row| Some((row["id"].as_str()?.to_string(), row.clone())))
                .collect()
        };
        // What a change wrote is each item of its row that the file did not state as it is now.
        // An item's row is its question, else its number's row in the changed file's table.
        let (was, now) = (rows(&file), rows(&scene));
        let mut questions = Map::new();
        table_questions(&mut questions, &after);
        for (id, meta) in scene["specify"].as_object_mut().ok_or("invalid metadata")? {
            if meta["status"] != STATED || !now.contains_key(id) || was.get(id) == now.get(id) {
                continue;
            }
            let question = meta.get("question").cloned().or_else(|| {
                let n = meta.get("number")?;
                Some(questions.get(&n.to_string())?["question"].clone())
            });
            if let Some(question) = question
                && question
                    .as_str()
                    .is_some_and(|q| list.change.contains_key(q))
            {
                meta["status"] = json!(GAP);
                meta["question"] = question;
            }
        }
        Ok(Some(scene))
    }

    /// The names of the file's requirements: each id and interview metadata as the plan names
    /// it, by its characteristic number, so a requirement keeps its id from the preview to the
    /// file and back (ADR P11, D3). Only Specify-written files are named; PMI values and #77
    /// metadata always come from the stored model.
    fn names(
        &self,
        loaded: &LoadedPart,
        analysis: Option<&Value>,
    ) -> Result<Option<&Map<String, Value>>, String> {
        if let Some(names) = self.names.get() {
            return Ok(names.as_ref());
        }
        // A file keeps no answer that writes PMI (ADR P11), so the plan is of what the file
        // can tell: its stored answers, its datums and the suggestions.
        let numbered = self.stored.is_some()
            || !characteristics::read(loaded)
                .map_err(|e| e.to_string())?
                .is_empty();
        let names = if numbered {
            let owned;
            let analysis = match analysis {
                Some(a) => a,
                None => {
                    owned = api::analyse(loaded).map_err(|e| e.to_string())?;
                    &owned
                }
            };
            let (bare, answers) = crate::feature_table::planned_answers(
                analysis,
                self.stored.as_ref().unwrap_or(&Map::new()),
            );
            // A plan that cannot be made names nothing: the file's own ids stand.
            let mut planned = self
                .planned(loaded, &bare, &answers, false, &BTreeSet::new(), false)
                .map_or_else(|_| Map::new(), |plan| plan.1);
            table_questions(&mut planned, analysis);
            Some(planned)
        } else {
            None
        };
        Ok(self.names.get_or_init(|| names).as_ref())
    }

    /// The scene of the editor's review state. Whether an answer was accepted automatically
    /// is not shown (ADR P11, D3): an item planned for a gap is a gap either way.
    pub fn scene_with_state(
        &self,
        loaded: &LoadedPart,
        analysis: Option<&Value>,
        state: &crate::tolerancing::State,
    ) -> Result<Value, String> {
        self.scene(loaded, analysis, Some(&state.answers))
    }

    /// [`Scene::scene_with_state`], where the answers to `suggested` questions are shown as
    /// suggestions Save does not write. Their requirements take no characteristic number, and
    /// the others are numbered as the writer numbers the answers without them
    /// (docs/characteristic-numbers.md), so every number shown is the one Save writes.
    pub fn scene_with_suggestions(
        &self,
        loaded: &LoadedPart,
        analysis: Option<&Value>,
        state: &crate::tolerancing::State,
        suggested: &BTreeSet<String>,
    ) -> Result<Value, String> {
        let mut scene = self.scene_mode(
            loaded,
            analysis,
            Some(&state.answers),
            false,
            None,
            suggested,
        )?;
        self.link_targets(loaded, &mut scene);
        Ok(scene)
    }

    fn planned(
        &self,
        loaded: &LoadedPart,
        analysis: &Value,
        answers: &Map<String, Value>,
        foreign: bool,
        suggested: &BTreeSet<String>,
        saved: bool,
    ) -> Result<PlannedScene, String> {
        let all = api::preview(analysis, answers).map_err(|e| e.to_string())?;
        // What Save writes (#348): its own plan of the answers less the suggestions, and the
        // plan shown, which is Save's with the rest of what the answers make beside it.
        let save = if saved {
            self.saved_plan(loaded, analysis, answers, suggested)
        } else {
            None
        };
        let (intent, beside) = match &save {
            Some(save) => {
                let beside = besides(&save.intent, all.clone());
                (shown_intent(&save.intent, &beside, &all), Some(beside))
            }
            None => (all, None),
        };
        let mut bindings = Bindings::new();
        let mut observe = |collection: &str, index: usize, req: &Map<String, Value>| {
            let id = requirement_id(req);
            let question = req.get("question").and_then(Value::as_str);
            let status = if question.is_some_and(|q| decided_none(answers, q)) {
                DECIDED_NONE
            } else {
                GAP
            };
            let mut meta = json!({"status":status});
            if req.get("general") == Some(&Value::Bool(true)) {
                meta["general"] = json!(true);
            }
            if let Some(q) = question {
                meta["question"] = json!(q);
            }
            let count = req
                .get("planner")
                .and_then(|p| p.get("required"))
                .and_then(|r| {
                    r.get("pattern")
                        .and_then(|p| p.get("pitch"))
                        .and_then(|p| p.get("intervals"))
                        .or_else(|| r.get("count"))
                })
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or_else(|| {
                    analysis["features"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|feature| {
                            feature["id"] == req.get("feature").cloned().unwrap_or(Value::Null)
                        })
                        .and_then(|feature| feature["members"].as_array())
                        .map_or(1, |members| {
                            let on = req.get("faces").and_then(Value::as_array);
                            members
                                .iter()
                                .filter(|id| {
                                    analysis["features"]
                                        .as_array()
                                        .into_iter()
                                        .flatten()
                                        .find(|f| f["id"] == **id)
                                        .and_then(|f| f["faces"].as_array())
                                        .is_some_and(|faces| {
                                            faces
                                                .iter()
                                                .any(|face| on.is_some_and(|on| on.contains(face)))
                                        })
                                })
                                .count()
                                .max(1)
                        })
                });
            bindings.insert((collection.into(), index), (id, meta, count));
        };
        let (baseline_doc, baseline_read) = (&self.doc, &self.read);
        let before = &baseline_read.parts[self.index];
        let mode = if foreign {
            pmi::write::Mode::Add
        } else {
            pmi::write::Mode::Replace
        };
        // The one allocation the writer makes, of the requirements `answers` write.
        let numbered = |p: &mut PartPmi, answers: &Map<String, Value>| {
            characteristics::allocate(
                loaded,
                p,
                &self.read.parts[self.index],
                &self.read.provenance.parts[self.index],
                &self.doc,
                Some(answers),
                if foreign {
                    characteristics::Allocation::Add
                } else {
                    characteristics::Allocation::Replace
                },
            )
        };
        let mut p = writer::scene_model(loaded, &intent, before, mode, &mut observe)
            .map_err(|e| e.to_string())?;
        numbered(&mut p, answers)?;
        let numbers = if let Some(save) = &save {
            // Each number shown is the one Save writes; what Save does not write has none.
            characteristics::planned_numbers_by(&p, &save.pmi)?
        } else if answers.keys().any(|q| suggested.contains(q)) {
            // Save writes the answers less the suggestions: the numbers are those of that plan,
            // and a requirement only a suggestion makes has none.
            let written: Map<String, Value> = answers
                .iter()
                .filter(|(q, _)| !suggested.contains(*q))
                .map(|(q, v)| (q.clone(), v.clone()))
                .collect();
            let intent = api::preview(analysis, &written).map_err(|e| e.to_string())?;
            let mut w = writer::scene_model(loaded, &intent, before, mode, &mut |_, _, _| {})
                .map_err(|e| e.to_string())?;
            numbered(&mut w, &written)?;
            characteristics::planned_numbers_by(&p, &w)?
        } else {
            characteristics::planned_numbers(&p)?
        };
        // Where each of the plan's requirements is, by its id.
        let shown: BTreeMap<String, (String, usize)> = bindings
            .iter()
            .map(|(at, (id, _, _))| (id.clone(), at.clone()))
            .collect();
        let mut semantic = wire::identify(p, None).map_err(|e| e.to_string())?;
        let mut metadata = Map::new();
        let mut counts = BTreeMap::new();
        let mut number_index = 0;
        // Same collection order as characteristics::items.
        for collection in [
            "datums",
            "dimensions",
            "tolerances",
            "surface_textures",
            "threads",
            "knurls",
        ] {
            let len = semantic.ids[collection].len();
            for i in 0..len {
                let number = numbers.get(number_index).copied().flatten();
                number_index += 1;
                if let Some((id, mut meta, count)) = bindings.remove(&(collection.into(), i)) {
                    if let Some(n) = number {
                        meta["number"] = json!(n);
                    }
                    stored_metadata(&semantic.pmi, collection, i, &mut meta);
                    semantic
                        .ids
                        .get_mut(collection)
                        .ok_or("missing id collection")?[i] = id.clone();
                    if metadata.insert(id.clone(), meta).is_some() {
                        return Err(format!("ambiguous Specify requirement id {id}"));
                    }
                    if matches!(collection, "dimensions" | "tolerances") {
                        counts.insert(id, count);
                    }
                } else if let Some(number) = number {
                    // Part-level surface textures are numbered too; their question/id
                    // is assigned below alongside the other part settings.
                    metadata.insert(
                        semantic.ids[collection][i].clone(),
                        json!({"number":number}),
                    );
                }
            }
        }
        if foreign {
            let original = wire::identify(
                before.clone(),
                Some(&baseline_read.identifiers.parts[self.index]),
            )
            .map_err(|e| e.to_string())?;
            let recorded = recorded_numbers(
                &original,
                &baseline_read.provenance.parts[self.index],
                baseline_doc,
            )?;
            for (i, datum) in semantic.pmi.datums.iter().enumerate() {
                if let Some(old) = before
                    .datums
                    .iter()
                    .position(|old| old.label() == datum.label())
                {
                    let mut id = original.ids["datums"][old].clone();
                    let mut meta = json!({"status":STATED});
                    if let Some(&number) = recorded
                        .get(&("datums", old))
                        .filter(|n| id.parse::<u64>().ok() == Some(**n))
                    {
                        meta["number"] = json!(number);
                        // Named as the file's scene names it.
                        if let Some((name, named)) = self
                            .names
                            .get()
                            .and_then(Option::as_ref)
                            .and_then(|names| names.iter().find(|(_, m)| m["number"] == number))
                        {
                            id = name.clone();
                            if let Some(question) = named.get("question") {
                                meta["question"] = question.clone();
                            }
                        }
                    }
                    let previous = std::mem::replace(
                        &mut semantic.ids.get_mut("datums").ok_or("missing datum ids")?[i],
                        id.clone(),
                    );
                    metadata.remove(&previous);
                    counts.remove(&previous);
                    metadata.insert(id, meta);
                }
            }
        }
        part_metadata(&mut semantic, &mut metadata, Some(answers))?;
        attribute_ids(&mut semantic, &mut metadata)?;
        fill_metadata(&semantic, &mut metadata, GAP);
        // A plan laid out on its own, each requirement the shown plan has (the same requirement
        // id) and each part setting named as the plan names it.
        let named = |pmi: PartPmi,
                     at: BTreeMap<(String, usize), String>|
         -> Result<(Semantic, BTreeSet<String>), String> {
            let mut apart = wire::identify(pmi, None).map_err(|e| e.to_string())?;
            for id in apart.ids.values_mut().flatten() {
                *id = format!("{WRITTEN}{id}");
            }
            let mut ids = BTreeSet::new();
            for ((collection, j), id) in at {
                let Some((theirs, i)) = shown.get(&id) else {
                    continue;
                };
                if *theirs != collection {
                    continue;
                }
                let id = semantic.ids[theirs][*i].clone();
                apart
                    .ids
                    .get_mut(&collection)
                    .ok_or("missing id collection")?[j] = id.clone();
                ids.insert(id);
            }
            let mut scratch = Map::new();
            part_metadata(&mut apart, &mut scratch, Some(answers))?;
            attribute_ids(&mut apart, &mut scratch)?;
            Ok((apart, ids))
        };
        let written = save
            .map(|save| -> Result<Written, String> {
                let beside = beside.filter(|b| {
                    !(b.datums.is_empty()
                        && b.requirements.is_empty()
                        && b.general.is_empty()
                        && b.part.is_empty())
                });
                // The shown plan's ids of Save's requirements.
                let shown_saved: BTreeSet<String> = save
                    .ids
                    .values()
                    .filter_map(|id| shown.get(id))
                    .map(|(c, i)| semantic.ids[c][*i].clone())
                    .collect();
                let (beside, beside_ids) = match beside {
                    Some(beside) => {
                        let mut at = BTreeMap::new();
                        let pmi = writer::scene_model(
                            loaded,
                            &citing(&save.intent, &beside),
                            before,
                            mode,
                            &mut |c, i, r| {
                                at.insert((c.to_string(), i), requirement_id(r));
                            },
                        )
                        .map_err(|e| e.to_string())?;
                        // A requirement Save's plan has is never laid out again beside it (one
                        // a held-back position plans too: the spool's bolt-circle diameter).
                        let saved: BTreeSet<String> = save.ids.values().cloned().collect();
                        let (pmi, at) = without(pmi, at, &saved);
                        let (beside, ids) = named(pmi, at)?;
                        // What it still has of Save's (a datum its frames cite) is Save's.
                        let ids = ids
                            .into_iter()
                            .filter(|id| !shown_saved.contains(id))
                            .collect();
                        (Some(beside), ids)
                    }
                    None => (None, BTreeSet::new()),
                };
                let (semantic, ids) = named(save.pmi, save.ids)?;
                Ok(Written {
                    semantic,
                    ids,
                    beside,
                    beside_ids,
                })
            })
            .transpose()?;
        Ok((semantic, metadata, counts, written))
    }

    /// Save's own plan of `answers` less `suggested` ([`writer::apply::plan`]: what Save writes
    /// for them, numbered as it numbers them), with each requirement's id by where it is. `None`
    /// when Save would write nothing or refuse them: there is then nothing written to draw apart.
    fn saved_plan(
        &self,
        loaded: &LoadedPart,
        analysis: &Value,
        answers: &Map<String, Value>,
        suggested: &BTreeSet<String>,
    ) -> Option<SavedPlan> {
        let list = crate::edits::EditList {
            fill: answers
                .iter()
                .filter(|(q, _)| !suggested.contains(*q) && !q.starts_with("bom."))
                .map(|(q, v)| (q.clone(), v.clone()))
                .collect(),
            ..Default::default()
        };
        if list.fill.is_empty() {
            return None;
        }
        let mut ids = BTreeMap::new();
        let plan = writer::apply::plan(loaded, &list, analysis.clone(), &mut |c, i, req| {
            ids.insert((c.to_string(), i), requirement_id(req));
        })
        .ok()??;
        Some(SavedPlan {
            intent: plan.intent?,
            pmi: plan.pmi,
            ids,
        })
    }

    fn file(
        &self,
        loaded: &LoadedPart,
        planned: Option<&Map<String, Value>>,
        comparison: bool,
    ) -> Result<Value, String> {
        self.file_from(loaded, planned, comparison, None)
    }

    fn file_from(
        &self,
        loaded: &LoadedPart,
        planned: Option<&Map<String, Value>>,
        comparison: bool,
        source: Option<(&Document, &pmi::PmiRead)>,
    ) -> Result<Value, String> {
        self.file_indexed(loaded, planned, comparison, source)
            .map(|(scene, _)| scene)
    }

    fn file_indexed(
        &self,
        loaded: &LoadedPart,
        planned: Option<&Map<String, Value>>,
        comparison: bool,
        source: Option<(&Document, &pmi::PmiRead)>,
    ) -> Result<IndexedScene, String> {
        let (doc, read) = source.unwrap_or((&self.doc, &self.read));
        let stored = if source.is_some() {
            None
        } else {
            self.stored.as_ref()
        };
        let p = &read.parts[self.index];
        // identify (without named anchor bindings) deliberately exports mesh indices.
        let mut semantic = wire::identify(p.clone(), Some(&read.identifiers.parts[self.index]))
            .map_err(|e| e.to_string())?;
        let recorded = recorded_numbers(&semantic, &read.provenance.parts[self.index], doc)?;
        let mut metadata = Map::new();
        for (collection, ids) in &mut semantic.ids {
            for (i, id) in ids.iter_mut().enumerate() {
                if !is_requirement(p, collection, i) {
                    continue;
                }
                let mut meta = json!({"status":STATED});
                // Specify's own: the file marks the requirement as written by it (`specify-core:written:v1`,
                // docs/pmi-provenance.md), so a consumer can lay it out as Specify lays out an unsaved one.
                let written = written(p, &read.provenance.parts[self.index], doc, collection, i);
                if let Some(&n) = recorded
                    .get(&(collection.as_str(), i))
                    .filter(|n| id.parse::<u64>().ok() == Some(**n))
                {
                    meta["number"] = json!(n);
                    if let Some((stable, saved)) =
                        planned.and_then(|m| m.iter().find(|(_, v)| v["number"] == n))
                    {
                        *id = stable.clone();
                        meta = saved.clone();
                        if let Some(object) = meta.as_object_mut() {
                            object.remove("source");
                            object.remove("general");
                        }
                        // The file states it, whatever planned it.
                        meta["status"] = json!(STATED);
                    }
                }
                if written {
                    meta["written"] = json!(true);
                }
                stored_metadata(p, collection, i, &mut meta);
                metadata.insert(id.clone(), meta);
            }
        }
        if stored.is_some() {
            part_metadata(&mut semantic, &mut metadata, None)?;
            attribute_ids(&mut semantic, &mut metadata)?;
            // Drop obsolete content ids after renaming the part settings.
            let ids: std::collections::BTreeSet<_> = semantic.ids.values().flatten().collect();
            metadata.retain(|id, _| ids.contains(id));
        }
        if self.of_file {
            // A requirement's notes are named by their owner, as for a file Specify wrote, so a
            // thread's manufacturing note is compared with its thread.
            attribute_ids(&mut semantic, &mut metadata)?;
            let ids: std::collections::BTreeSet<_> = semantic.ids.values().flatten().collect();
            metadata.retain(|id, _| ids.contains(id));
        }
        let mut graphics = if comparison {
            presentation::generated(&semantic, &loaded.part)
        } else {
            presentation::read(doc, read, PartId(self.index), &semantic)
        }
        .map_err(|e| e.to_string())?;
        if !comparison {
            notes::file(doc, read, self.index, &semantic, loaded, &mut graphics)?;
            adopt_layout(&semantic, loaded, &mut graphics)?;
        }
        let mut result = encode(&semantic, graphics, metadata)?;
        if self.of_file {
            // Stored answers are no PMI: the scene is the same with or without them (ADR P11).
            let answers: Vec<String> = semantic.ids["attributes"]
                .iter()
                .zip(&semantic.pmi.attributes)
                .filter(|(_, a)| resume::is_answers(a))
                .map(|(id, _)| id.clone())
                .collect();
            if let Some(rows) = result["pmi"]["pmi"]["attributes"].as_array_mut() {
                rows.retain(|row| {
                    row["id"]
                        .as_str()
                        .is_none_or(|id| !answers.iter().any(|a| a == id))
                });
            }
            if let Some(ids) = result["presentation"]["semantic_ids"].as_array_mut() {
                ids.retain(|id| {
                    id.as_str()
                        .is_none_or(|id| !answers.iter().any(|a| a == id))
                });
            }
        }
        // Append keeps the original callout records. Reopening must still draw
        // just one block, including the requirements from both generations.
        if notes::multiple_blocks(&result) {
            notes::combined(&mut result, &semantic, None, loaded)?;
        }
        notes::material(&mut result, &semantic);
        let index = semantic
            .ids
            .iter()
            .flat_map(|(collection, ids)| {
                ids.iter()
                    .enumerate()
                    .map(move |(i, id)| (id.clone(), (collection.clone(), i)))
            })
            .collect();
        Ok((result, index))
    }
}

/// The feature table's question of each numbered requirement the plan does not name: the file
/// states it, under the table's row that matches it (ADR P11, D3). Its id stays the file's.
fn table_questions(planned: &mut Map<String, Value>, analysis: &Value) {
    for row in analysis["table"]["rows"].as_array().into_iter().flatten() {
        for req in row["requirements"].as_array().into_iter().flatten() {
            let Some(n) = req["number"]
                .as_str()
                .and_then(|n| n.strip_prefix('#'))
                .and_then(|n| n.parse::<u64>().ok())
            else {
                continue;
            };
            if !planned.values().any(|meta| meta["number"] == n) {
                planned
                    .entry(n.to_string())
                    .or_insert_with(|| json!({"status":STATED, "number":n, "question":row["id"]}));
            }
        }
    }
}

/// Names the part settings by their question. `answers`: the answers of a planned scene, whose
/// settings are planned for a gap; `None` for the file's, which states them.
fn part_metadata(
    semantic: &mut Semantic,
    metadata: &mut Map<String, Value>,
    answers: Option<&Map<String, Value>>,
) -> Result<(), String> {
    let questions = crate::rules::part_questions();
    for collection in ["general", "surface_textures", "attributes"] {
        for i in 0..semantic.ids[collection].len() {
            let key = match collection {
                "general" => Some("general_tolerance"),
                "attributes"
                    if crate::existing::general_tolerance_text(&semantic.pmi.attributes[i])
                        .is_some() =>
                {
                    Some("general_tolerance")
                }
                "surface_textures" if semantic.pmi.surface_textures[i].on.is_none() => {
                    crate::existing::PART_NOTES
                        .iter()
                        .find(|(_, kind)| *kind == "surface texture")
                        .map(|(key, _)| *key)
                }
                "attributes"
                    if semantic.pmi.attributes[i].name == writer::SEMANTIC_TEXT
                        && semantic.pmi.attributes[i].on.is_none() =>
                {
                    semantic.pmi.attributes[i]
                        .items
                        .iter()
                        .find_map(|(kind, _)| {
                            crate::existing::PART_NOTES
                                .iter()
                                .find(|(_, stored)| *stored == kind)
                                .map(|(key, _)| *key)
                        })
                }
                _ => None,
            };
            if let Some(key) = key {
                let question = questions
                    .iter()
                    .find(|q| q.id.strip_prefix("part.") == Some(key))
                    .ok_or_else(|| format!("no part question for {key}"))?
                    .id
                    .clone();
                let id = if key == "notes" {
                    let index = semantic.pmi.attributes[i]
                        .items
                        .iter()
                        .find_map(|(k, v)| {
                            if k == writer::NOTE_INDEX {
                                if let pmi::AttributeValue::Integer(n) = v {
                                    Some(n.to_string())
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        })
                        .unwrap_or_else(|| i.to_string());
                    format!("{question}:{index}")
                } else {
                    question.clone()
                };
                // Imported entries can use the same index (or state the same scalar
                // setting twice). Each still has its own value and provenance.
                let id = if semantic.ids[collection][i] != id && metadata.contains_key(&id) {
                    format!("{id}:{i}")
                } else {
                    id
                };
                let old = std::mem::replace(
                    &mut semantic
                        .ids
                        .get_mut(collection)
                        .ok_or("missing id collection")?[i],
                    id.clone(),
                );
                let mut meta = metadata.remove(&old).unwrap_or_else(|| json!({}));
                meta["status"] = json!(match answers {
                    None => STATED,
                    Some(answers) if decided_none(answers, &question) => DECIDED_NONE,
                    Some(_) => GAP,
                });
                meta["question"] = json!(question);
                metadata.insert(id, meta);
            }
        }
    }
    Ok(())
}

// Metadata/history are semantic JSON items too. Their identities follow their
// requirement owner and property name, rather than changing with the property's value.
fn attribute_ids(semantic: &mut Semantic, metadata: &mut Map<String, Value>) -> Result<(), String> {
    let mut occurrences = BTreeMap::new();
    for (index, attribute) in semantic.pmi.attributes.iter().enumerate() {
        if attribute.name == writer::SEMANTIC_TEXT && attribute.on.is_none() {
            continue;
        }
        let owner = match attribute.on {
            Some(NoteOwner::Feature(id)) => {
                let thread = semantic
                    .pmi
                    .threads
                    .iter()
                    .position(|t| t.feature == id)
                    .map(|i| ("threads", i));
                let knurl = semantic
                    .pmi
                    .knurls
                    .iter()
                    .position(|k| k.feature == id)
                    .map(|i| ("knurls", i));
                if attribute.name.starts_with("knurl") {
                    knurl.or(thread)
                } else {
                    thread.or(knurl)
                }
                .or(Some(("features", id.0)))
            }
            Some(NoteOwner::Dimension(id)) => Some(("dimensions", id.0)),
            Some(NoteOwner::Tolerance(id)) => Some(("tolerances", id.0)),
            Some(NoteOwner::DatumTarget(id)) => Some(("datum_targets", id.0)),
            // An owner this build does not know is refused, never attached to the part.
            Some(_) => return Err("unrecognised attribute owner".into()),
            None => None,
        }
        .map(|(collection, index)| {
            semantic
                .ids
                .get(collection)
                .and_then(|ids| ids.get(index))
                .cloned()
                .ok_or("unknown attribute owner")
        })
        .transpose()?
        .unwrap_or_else(|| "part".into());
        let base = format!("attribute:{owner}:{}", attribute.name);
        let occurrence = occurrences.entry(base.clone()).or_insert(0usize);
        let id = format!("{base}:{}", *occurrence);
        *occurrence += 1;
        let parent = metadata.get(&owner).map(|parent| {
            let mut meta = json!({"status":parent["status"]});
            if let Some(question) = parent.get("question") {
                meta["question"] = question.clone();
            }
            meta
        });
        let old = std::mem::replace(
            &mut semantic
                .ids
                .get_mut("attributes")
                .ok_or("missing attribute ids")?[index],
            id.clone(),
        );
        let old_meta = metadata.remove(&old);
        if let Some(meta) = parent.or(old_meta) {
            metadata.insert(id, meta);
        }
    }
    Ok(())
}

fn has_pmi(p: &PartPmi) -> bool {
    let mut p = p.clone();
    p.attributes.retain(|a| !resume::is_answers(a));
    p != PartPmi::default()
}

/// Whether `question`'s answer is decided none: it leaves no requirement (the feature table's
/// `decided_none`).
fn decided_none(answers: &Map<String, Value>, question: &str) -> bool {
    crate::feature_table::is_requirement(question)
        && answers
            .get(question)
            .is_some_and(crate::feature_table::leaves_nothing)
}

/// The dimension planner's id of a requirement without how it came to be: the planner marks a
/// requirement an answer specified (`specified:`), one read from the file with its values
/// (`stored:…:{nominal}:{tolerance}`), an answered contract (`answered:`) and a claim of a
/// hole contract (`contract:`, quiddity's, replacing the generated row it claims). The same
/// requirement keeps one scene id whoever stated it, and whatever its value (ADR P11, D3).
pub(crate) fn planner_id(id: &str) -> &str {
    if let Some(rest) = id
        .strip_prefix("specified:")
        .or_else(|| id.strip_prefix("answered:"))
        .or_else(|| id.strip_prefix("contract:"))
    {
        return planner_id(rest);
    }
    let Some(rest) = id.strip_prefix("stored:") else {
        return id;
    };
    // The tolerance is a JSON value: `null`, or a string with no quote inside it.
    let rest = rest
        .strip_suffix(":null")
        .or_else(|| {
            rest.ends_with('"')
                .then(|| rest.rfind(":\"").map(|at| &rest[..at]))
                .flatten()
        })
        .unwrap_or(rest);
    rest.rsplit_once(':').map_or(rest, |(id, _nominal)| id)
}

fn requirement_id(req: &Map<String, Value>) -> String {
    if let Some(id) = req
        .get("planner")
        .and_then(|p| p.get("required"))
        .and_then(|r| r.get("id"))
        .and_then(Value::as_str)
    {
        return format!("planner:{}", planner_id(id));
    }
    if let Some(letter) = req.get("letter").and_then(Value::as_str) {
        return format!("datum:{letter}");
    }
    let kind = req.get("kind").and_then(Value::as_str).unwrap_or("item");
    let question = req.get("question").and_then(Value::as_str).unwrap_or("");
    let target = if question.starts_with("extra.") {
        question.to_string()
    } else if let Some(feature) = req
        .get("feature")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
    {
        feature.to_owned()
    } else {
        format!("faces:{}", req.get("faces").unwrap_or(&Value::Null))
    };
    let mut id = format!("{kind}:{target}");
    if kind == "location" {
        id.push_str(&format!(
            ":{}",
            req.get("reference").unwrap_or(&Value::Null)
        ));
        // A member hole and its pattern can both state this measurement. The
        // question identifies which requirement it is, independently of value.
        if !question.is_empty() {
            id.push(':');
            id.push_str(question);
        }
    }
    id
}

fn stored_metadata(p: &PartPmi, collection: &str, i: usize, meta: &mut Value) {
    if collection != "dimensions" {
        return;
    }
    // The ink frames a basic dimension; say so too, for clients that list notation as text.
    if p.dimensions
        .get(i)
        .is_some_and(|d| d.tolerance == pmi::DimTolerance::Basic)
    {
        meta["basic"] = json!(true);
    }
    // The stored origin says who wrote a dimension, which is never shown (ADR P11, D3); only
    // whether the general tolerance governs it is.
    let stored = pmi_origin::read(p, NoteOwner::Dimension(pmi::DimensionId(i)));
    if stored.origin == Some(pmi_origin::Origin::GeneralTolerance) {
        meta["general"] = json!(true);
    }
    if let Some(source) = stored.source {
        meta["source"] = json!(source);
    }
}

fn fill_metadata(semantic: &Semantic, metadata: &mut Map<String, Value>, status: &str) {
    for (collection, ids) in &semantic.ids {
        for (i, id) in ids.iter().enumerate() {
            if is_requirement(&semantic.pmi, collection, i) {
                metadata
                    .entry(id.clone())
                    .or_insert_with(|| json!({"status":status}));
            }
        }
    }
}

// The documents retain all support rows, but the interview overlay describes PMI only.
/// Whether the file marks this requirement as written by Specify (the provenance marker).
fn written(
    p: &PartPmi,
    prov: &pmi::PartProvenance,
    doc: &Document,
    collection: &str,
    i: usize,
) -> bool {
    let ids = |all: &[Vec<u64>]| all.get(i).cloned().unwrap_or_default();
    match collection {
        "datums" => crate::provenance::marked(doc, &ids(&prov.datums), "datum"),
        "dimensions" => crate::provenance::dimension(doc, &ids(&prov.dimensions)),
        "tolerances" => p
            .tolerances
            .get(i)
            .is_some_and(|t| t.description.as_deref() == Some(crate::provenance::MARKER)),
        "threads" => crate::provenance::marked(doc, &ids(&prov.threads), "thread"),
        "knurls" => crate::provenance::marked(doc, &ids(&prov.knurls), "knurl"),
        "surface_textures" => {
            crate::provenance::marked(doc, &ids(&prov.surface_textures), "surface texture")
        }
        _ => false,
    }
}

fn is_requirement(pmi: &PartPmi, collection: &str, index: usize) -> bool {
    match collection {
        "attributes" => {
            let a = &pmi.attributes[index];
            !resume::is_answers(a) && a.name != characteristics::PROPERTY
        }
        "datums" | "datum_targets" | "dimensions" | "tolerances" | "surface_textures"
        | "threads" | "knurls" | "notes" | "general" => true,
        _ => false,
    }
}

// This walk returns numbers only from validated Specify history, never arbitrary
// numeric ID_ATTRIBUTE values. The caller also checks the actual id on each item.
fn recorded_numbers(
    semantic: &Semantic,
    prov: &pmi::PartProvenance,
    doc: &haecceity::p21::Document,
) -> Result<BTreeMap<(&'static str, usize), u64>, String> {
    let mut numbers = characteristics::recorded_numbers(&semantic.pmi, prov, doc)?.into_iter();
    let mut result = BTreeMap::new();
    for collection in NUMBERED {
        for i in 0..semantic.ids[collection].len() {
            if let Some(number) = numbers.next().flatten() {
                result.insert((collection, i), number);
            }
        }
    }
    Ok(result)
}

// A graphic can render several semantic requirements once (GENERAL NOTES).
// Labels and comparisons belong to each requirement, never to that shared block.
fn manufacturing_notation(
    semantic: &Semantic,
    metadata: &mut Map<String, Value>,
    graphics: &presentation::Presentation,
) {
    for (id, attribute) in semantic.ids["attributes"]
        .iter()
        .zip(&semantic.pmi.attributes)
    {
        if [
            characteristics::PROPERTY,
            pmi_origin::PROPERTY,
            "specify dimension plan",
        ]
        .contains(&attribute.name.as_str())
        {
            continue;
        }
        let Some(meta) = metadata.get_mut(id) else {
            continue;
        };
        let thread = (attribute.name == "thread manufacturing")
            .then(|| semantic.pmi.threads.iter().find(|thread| {
                matches!(attribute.on, Some(NoteOwner::Feature(feature)) if semantic.pmi.same_target(
                    &pmi::ToleranceTarget::Feature(feature),
                    &pmi::ToleranceTarget::Feature(thread.feature)))
            }))
            .flatten();
        if thread.is_none()
            && graphics
                .items
                .get(id)
                .is_some_and(|items| items.iter().any(|g| !g.name.is_empty()))
        {
            continue;
        }
        let notation = if let Some(thread) = thread {
            let notation = haecceity::presentation::thread(thread, &semantic.pmi).notation();
            // A thread written without a callout (an edit list's fill) has no drawing wording
            // of its own: it reads as its manufacturing data does, as a planned one would.
            if let Some(index) = semantic
                .pmi
                .threads
                .iter()
                .position(|t| std::ptr::eq(t, thread))
                && let Some(thread_id) = semantic.ids["threads"].get(index)
                && let Some(Value::Object(own)) = metadata.get_mut(thread_id)
                && !own.contains_key("notation")
            {
                own.insert("notation".into(), json!(notation));
            }
            let Some(meta) = metadata.get_mut(id) else {
                continue;
            };
            meta["notation"] = json!(notation);
            continue;
        } else {
            // Feature-owned attributes (knurl manufacturing, inspection methods,
            // and other CAD notes) have no GENERAL NOTES row or callout name.
            attribute
                .items
                .iter()
                .map(|(key, value)| {
                    use pmi::AttributeValue as A;
                    let value = match value {
                        A::Text(s) => s.clone(),
                        A::Integer(n) => n.to_string(),
                        A::Real(n) => n.to_string(),
                        A::Boolean(b) => b.to_string(),
                        A::Measure(v) => format!(
                            "{} {}",
                            crate::existing::value(v),
                            if matches!(v.quantity, pmi::Quantity::Length(_)) {
                                "mm"
                            } else {
                                "°"
                            }
                        ),
                        A::OtherMeasure { value, unit, .. } => format!("{value} {unit}"),
                        _ => "(unrecognised value)".into(),
                    };
                    format!("{key}: {value}")
                })
                .collect::<Vec<_>>()
                .join("; ")
        };
        meta["notation"] = json!(notation);
    }
    // Manufacturing/finish requirements can exist without any presentation.
    // Use their own semantics only where there is no drawing wording to retain.
    for (id, knurl) in semantic.ids["knurls"].iter().zip(&semantic.pmi.knurls) {
        if graphics
            .items
            .get(id)
            .is_some_and(|items| items.iter().any(|g| !g.name.is_empty()))
        {
            continue;
        }
        let pattern = match knurl.pattern {
            pmi::KnurlPattern::Straight => "straight",
            pmi::KnurlPattern::Diamond => "diamond",
            pmi::KnurlPattern::Diagonal => "diagonal",
            _ => "unrecognised",
        };
        if let Some(meta) = metadata.get_mut(id) {
            meta["notation"] = json!(format!(
                "{pattern} knurl, pitch {} mm, major ⌀{} mm",
                knurl.diametral_pitch.mm(),
                knurl.major_diameter.mm()
            ));
        }
    }
    for (id, texture) in semantic.ids["surface_textures"]
        .iter()
        .zip(&semantic.pmi.surface_textures)
    {
        if !graphics
            .items
            .get(id)
            .is_some_and(|items| items.iter().any(|g| !g.name.is_empty()))
            && let Some(meta) = metadata.get_mut(id)
        {
            meta["notation"] =
                json!(haecceity::presentation::notes::texture_parameters(texture).join(", "));
        }
    }
}

fn note_notation(semantic: &Semantic, metadata: &mut Map<String, Value>) {
    use haecceity::presentation::notes::{Source, general_notes};

    for (id, note) in semantic.ids["notes"].iter().zip(&semantic.pmi.notes) {
        if let Some(meta) = metadata.get_mut(id) {
            meta["notation"] = json!(note.text);
            if note.on.is_none() && crate::existing::edge_break_note(&note.text) {
                meta["question"] = json!("part.edges");
            }
        }
    }
    let mut texts: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for row in general_notes(&semantic.pmi) {
        let (collection, index) = match row.source {
            Source::General(i) => ("general", i),
            Source::Texture(i) => ("surface_textures", i),
            Source::Attribute(i) => ("attributes", i),
            Source::Note(i) => ("notes", i),
            Source::Material => continue,
            // A note source this build does not know cannot be placed on an item.
            _ => continue,
        };
        if let Some(id) = semantic.ids.get(collection).and_then(|ids| ids.get(index)) {
            texts.entry(id).or_default().push(row.text);
        }
    }
    for (id, text) in texts {
        if let Some(meta) = metadata.get_mut(id) {
            meta["notation"] = json!(text.join("; "));
        }
    }
}

/// The count a patterned item's name leads with: "4× ⌀5.5 H11" is 4. Only digits then "× " are
/// a count, so a chamfer's "2×45°" is not one.
fn leading_count(name: &str) -> Option<usize> {
    let (n, _) = name.split_once("× ")?;
    (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .then(|| n.parse().ok())
        .flatten()
}

#[cfg(test)]
#[test]
fn only_a_leading_n_times_and_space_is_a_count() {
    assert_eq!(leading_count("4× ⌀5.5 H11"), Some(4));
    assert_eq!(leading_count("12× ⌀3"), Some(12));
    assert_eq!(leading_count("2×45°"), None);
    assert_eq!(leading_count("0.5 × 45°"), None);
    assert_eq!(leading_count("⌖ ⌀0.1 A B"), None);
}

fn encode(
    semantic: &Semantic,
    graphics: presentation::Presentation,
    mut metadata: Map<String, Value>,
) -> Result<Value, String> {
    // Labels describe the semantic dimension even when imported ink is missing.
    // Haecceity draws Limits as lower - upper and deviations as ± or signed bands.
    for (id, dimension) in semantic.ids["dimensions"]
        .iter()
        .zip(&semantic.pmi.dimensions)
    {
        if let Some(meta) = metadata.get_mut(id) {
            let text = haecceity::presentation::dimension_text(dimension);
            let count = graphics
                .items
                .get(id)
                .into_iter()
                .flatten()
                .find_map(|g| leading_count(&g.name))
                .filter(|&n| n > 1);
            meta["notation"] = json!(count.map_or(text.clone(), |n| format!("{n}× {text}")));
        }
    }
    manufacturing_notation(semantic, &mut metadata, &graphics);
    note_notation(semantic, &mut metadata);
    // Serialize the upstream document directly, including optional stroked flags.
    let mut result = json!({"pmi": wire::to_value(semantic).map_err(|e|e.to_string())?, "presentation": graphics, "specify":metadata});
    prune_views(&mut result["presentation"]);
    Ok(result)
}

fn prune_views(presentation: &mut Value) {
    // Filtering or replacing semantic graphics can leave generated plane views
    // behind. An alias or unlinked graphic still keeps its membership alive.
    let ids: std::collections::BTreeSet<String> = presentation["items"]
        .as_object()
        .into_iter()
        .flat_map(|items| items.values())
        .filter_map(Value::as_array)
        .flatten()
        .chain(presentation["unlinked"].as_array().into_iter().flatten())
        .filter_map(|graphic| graphic["id"].as_str().map(str::to_owned))
        .collect();
    if let Some(views) = presentation.get_mut("views").and_then(Value::as_array_mut) {
        for view in views.iter_mut() {
            if let Some(graphics) = view["graphics"].as_array_mut() {
                graphics.retain(|id| id.as_str().is_some_and(|id| ids.contains(id)));
            }
        }
        views.retain(|view| {
            view["graphics"]
                .as_array()
                .is_some_and(|ids| !ids.is_empty())
        });
    }
}

/// A file callout that is the engine's own layout of what the file states, stroke for stroke, is
/// given that layout's polyline roles, text and text placements: the view then places its balloon
/// as it does before Save, where the same callout carries them. Recognised by its form (its strokes
/// equal the fresh layout's for the same item), never by who wrote the file, callout by callout: one
/// that does not match (another tool's, or one laid out with other options) is left as read.
///
/// Limit: the match holds only while the layout that wrote the file and the one reading it are the
/// same version with the same options. A file saved under quiddity 0.7.0 and reopened under 0.7.1
/// (larger frame and datum-flag text, quiddity#430) will not match on those callouts, which keep
/// the reopened-file placement. To be replaced by haecceity's own read-back roles and placements
/// (quiddity#431).
/// The saved view the engine's layout writes; a file that has it may hold callouts laid out by it.
const CALLOUTS_VIEW: &str = "PMI callouts";

fn adopt_layout(
    semantic: &Semantic,
    loaded: &LoadedPart,
    graphics: &mut presentation::Presentation,
) -> Result<(), String> {
    // Only a file with the saved view the layout writes ("PMI callouts", or "PMI callouts (n)", the
    // name haecceity itself recognises) is laid out again: another tool's file is read at today's speed.
    let laid_out = graphics
        .views
        .iter()
        .any(|v| v.name == CALLOUTS_VIEW || v.name.starts_with(&format!("{CALLOUTS_VIEW} (")));
    if !laid_out || !graphics.items.values().flatten().any(Laid::bare) {
        return Ok(());
    }
    let fresh = presentation::generated(semantic, &loaded.part).map_err(|e| e.to_string())?;
    adopt_from(&fresh.items, &mut graphics.items);
    Ok(())
}

/// A drawn callout as [`adopt_from`] compares and completes it.
trait Laid {
    fn strokes(&self) -> &[Vec<[f64; 3]>];
    /// Read with no roles: what the file gives back of a callout.
    fn bare(&self) -> bool;
    /// Takes `own`'s roles, text and text placements.
    fn adopt(&mut self, own: &Self);
}

impl Laid for presentation::Graphic {
    fn strokes(&self) -> &[Vec<[f64; 3]>] {
        &self.polylines
    }
    fn bare(&self) -> bool {
        self.polyline_roles.is_none() && !self.polylines.is_empty()
    }
    fn adopt(&mut self, own: &Self) {
        self.polyline_roles = own.polyline_roles.clone();
        self.text_placements = own.text_placements.clone();
        self.text = own.text.clone();
    }
}

/// [`adopt_layout`]'s match, callout by callout, against a fresh layout: the same item, the same
/// strokes to a micrometre.
fn adopt_from<G: Laid>(fresh: &BTreeMap<String, Vec<G>>, read: &mut BTreeMap<String, Vec<G>>) {
    let same = |a: &G, b: &G| {
        let (a, b) = (a.strokes(), b.strokes());
        a.len() == b.len()
            && a.iter().zip(b).all(|(p, q)| {
                p.len() == q.len()
                    && p.iter()
                        .zip(q)
                        .all(|(u, v)| (0..3).all(|k| (u[k] - v[k]).abs() <= 1e-6))
            })
    };
    for (item, graphics) in read.iter_mut() {
        let Some(laid) = fresh.get(item) else {
            continue;
        };
        for graphic in graphics.iter_mut().filter(|g| g.bare()) {
            if let Some(own) = laid.iter().find(|own| same(own, graphic)) {
                graphic.adopt(own);
            }
        }
    }
}

fn merge(target: &mut Value, other: Value, comparison: bool) -> Result<(), String> {
    for (collection, rows) in other["pmi"]["pmi"]
        .as_object()
        .ok_or("invalid PMI document")?
    {
        if let Some(rows) = rows.as_array() {
            let output = target["pmi"]["pmi"][collection]
                .as_array_mut()
                .ok_or("missing PMI collection")?;
            for row in rows {
                if let Some(existing) = output.iter_mut().find(|r| r["id"] == row["id"]) {
                    // The source owns reused datums, including their targets/supports.
                    *existing = row.clone();
                } else {
                    output.push(row.clone());
                }
            }
        } else if target["pmi"]["pmi"][collection].is_null() {
            target["pmi"]["pmi"][collection] = rows.clone();
        }
    }
    for table in ["length", "angle", "density", "other"] {
        let output = target["pmi"]["units"][table]
            .as_array_mut()
            .ok_or("missing unit table")?;
        for unit in other["pmi"]["units"][table]
            .as_array()
            .ok_or("invalid unit table")?
        {
            if !output.iter().any(|u| u["id"] == unit["id"]) {
                output.push(unit.clone());
            }
        }
    }
    for key in ["specify", "presentation"] {
        if key == "specify" {
            target[key]
                .as_object_mut()
                .ok_or("invalid metadata")?
                .extend(other[key].as_object().ok_or("invalid metadata")?.clone());
        } else {
            target[key]["items"]
                .as_object_mut()
                .ok_or("invalid graphics")?
                .extend(
                    other[key]["items"]
                        .as_object()
                        .ok_or("invalid graphics")?
                        .clone(),
                );
            for field in ["semantic_ids", "unlinked"] {
                target[key][field]
                    .as_array_mut()
                    .ok_or("invalid graphics")?
                    .extend(
                        other[key][field]
                            .as_array()
                            .ok_or("invalid graphics")?
                            .clone(),
                    );
            }
            let ids = target[key]["semantic_ids"]
                .as_array_mut()
                .ok_or("invalid ids")?;
            ids.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
            ids.dedup();
        }
    }
    // Both inputs are trusted haecceity exports. Keep import/schema validation out
    // of production builds; package tests validate the complete merged documents.
    for field in ["planes", "views"] {
        if let Some(rows) = other["presentation"][field].as_array() {
            let presentation = target["presentation"]
                .as_object_mut()
                .ok_or("invalid graphics")?;
            let output = presentation
                .entry(field)
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .ok_or("invalid presentation collection")?;
            for row in rows {
                if let Some(old) = output.iter().find(|old| old["id"] == row["id"]) {
                    // A comparison can generate two different layouts for the same
                    // general-notes block, and so can answers added to a file that states
                    // part notes (ADR P11). The combined scene lays it out again.
                    // Its stable id is `generated:general-notes` (quiddity rc.8; the UI's NOTES_BLOCK).
                    let notes_block = row["id"]
                        .as_str()
                        .is_some_and(|id| id.starts_with("generated:"))
                        && row["name"] == "General notes";
                    if old != row && !comparison && !notes_block {
                        return Err(format!("conflicting presentation {field} id {}", row["id"]));
                    }
                } else {
                    output.push(row.clone());
                }
            }
        }
    }
    prune_views(&mut target["presentation"]);
    Ok(())
}

/// Raw STEP view-only form. Select an assembly part by its `parts()` index.
pub fn pmi_scene(bytes: &[u8], part: Option<usize>) -> Result<Value, String> {
    let file = crate::part::File::of_bytes(std::path::Path::new("scene.step"), bytes.to_vec())
        .map_err(|e| e.to_string())?;
    let loaded = file.load(part).map_err(|e| e.to_string())?;
    Scene::new(&loaded)?.scene(&loaded, None, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use presentation::{Graphic, Source, TextPlacement, View};

    fn graphic(id: &str, stroked: Option<bool>) -> Graphic {
        let mut placement = TextPlacement::new([0.; 3], [1., 0., 0.], [0., 0., 1.]);
        placement.text_index = Some(0);
        placement.stroked = stroked;
        placement.height = Some(2.);
        let mut g = Graphic::new(Source::File, "Text".into());
        g.id = Some(id.into());
        g.text = vec!["Text".into()];
        g.text_placements = vec![placement];
        g
    }

    /// `Presentation` is non-exhaustive: build it from its default.
    fn presentation(
        items: BTreeMap<String, Vec<Graphic>>,
        unlinked: Vec<Graphic>,
        views: Vec<View>,
    ) -> presentation::Presentation {
        let mut p = presentation::Presentation::default();
        p.items = items;
        p.unlinked = unlinked;
        p.views = views;
        p
    }

    #[test]
    fn planner_ids_say_nothing_of_who_stated_a_requirement_or_its_value() {
        for id in [
            "dim:hole:9/bore.diameter",
            "specified:dim:hole:9/bore.diameter",
            "answered:dim:hole:9/bore.diameter",
            "contract:dim:hole:9/bore.diameter",
            r#"stored:dim:hole:9/bore.diameter:10.0:"Iso286Class { deviation: H }""#,
            "stored:dim:hole:9/bore.diameter:10.0:null",
        ] {
            assert_eq!(planner_id(id), "dim:hole:9/bore.diameter", "{id}");
        }
        // CTC-01's pattern pitches, claimed by its hole-position contract in rc.2.
        assert_eq!(
            planner_id("contract:dim:pattern[hole:0.1,hole:91.92]/pitch/0"),
            "dim:pattern[hole:0.1,hole:91.92]/pitch/0"
        );
        assert_eq!(
            planner_id("specified:dim:plane:0/to/hole:9/0:extra.1"),
            "dim:plane:0/to/hole:9/0:extra.1"
        );
    }

    #[test]
    fn geometry_roles_and_cell_boxes_survive_scene_encoding() {
        let mut g = graphic("geometry", Some(true));
        g.polylines = vec![vec![[0., 0., 0.], [1., 0., 0.]]];
        g.polyline_roles = Some(vec![presentation::PolylineRole::Text]);
        g.leader = Some([3., 4., 5.]);
        g.text_placements[0].cell_box = Some([[-2., -1.], [2., 1.]]);
        let scene = encoded(presentation(BTreeMap::new(), vec![g], vec![]));
        let g = &scene["presentation"]["unlinked"][0];
        assert_eq!(g["polyline_roles"], json!(["text"]));
        assert_eq!(g["leader"], json!([3., 4., 5.]));
        assert_eq!(
            g["text_placements"][0]["cell_box"],
            json!([[-2., -1.], [2., 1.]])
        );
    }

    fn encoded(graphics: presentation::Presentation) -> Value {
        let semantic = wire::identify(PartPmi::default(), None).unwrap();
        encode(&semantic, graphics, Map::new()).unwrap()
    }

    #[test]
    fn text_placement_stroked_survives_true_absent_and_false() {
        for stroked in [Some(true), None, Some(false)] {
            let scene = encoded(presentation(
                BTreeMap::new(),
                vec![graphic("text", stroked)],
                vec![],
            ));
            let placement = &scene["presentation"]["unlinked"][0]["text_placements"][0];
            assert_eq!(placement.get("stroked"), stroked.map(Value::Bool).as_ref());
            assert_eq!(placement["text_index"], 0);
        }
    }

    #[test]
    fn merging_replaced_graphics_prunes_obsolete_views() {
        let document = |id: &str| {
            encoded(presentation(
                BTreeMap::from([("requirement".into(), vec![graphic(id, None)])]),
                vec![],
                vec![View::new(format!("{id}/view"), id.into(), vec![id.into()])],
            ))
        };
        let mut scene = document("generated");
        let file = document("file");
        merge(&mut scene, file.clone(), false).unwrap();
        assert_eq!(
            scene["presentation"]["views"],
            file["presentation"]["views"]
        );
        assert_eq!(
            scene["presentation"]["items"],
            file["presentation"]["items"]
        );
    }

    #[test]
    fn filtered_graphics_are_pruned_from_views_but_aliases_and_unlinked_survive() {
        let mut graphics = presentation(
            BTreeMap::from([
                ("removed".into(), vec![graphic("filtered", None)]),
                ("original".into(), vec![graphic("aliased", None)]),
                ("alias".into(), vec![graphic("aliased", None)]),
            ]),
            vec![graphic("unlinked", None)],
            vec![
                {
                    let mut v = View::new(
                        "mixed".into(),
                        "Mixed view".into(),
                        vec!["filtered".into(), "aliased".into(), "unlinked".into()],
                    );
                    v.direction = Some([0., 0., -1.]);
                    v.up = Some([0., 1., 0.]);
                    v
                },
                View::new(
                    "empty".into(),
                    "Filtered view".into(),
                    vec!["filtered".into()],
                ),
            ],
        );
        graphics.items.remove("removed");
        graphics.items.remove("original");
        let scene = encoded(graphics);
        assert_eq!(scene["presentation"]["views"].as_array().unwrap().len(), 1);
        let view = &scene["presentation"]["views"][0];
        assert_eq!(view["id"], "mixed");
        assert_eq!(view["graphics"], json!(["aliased", "unlinked"]));
        assert_eq!(view["direction"], json!([0., 0., -1.]));
        assert_eq!(view["up"], json!([0., 1., 0.]));
    }

    /// Each numbered callout of `scene` (by its characteristic number) as drawn: its strokes
    /// and fills.
    fn drawn_by_number(scene: &Value) -> BTreeMap<u64, Value> {
        scene["presentation"]["items"]
            .as_object()
            .unwrap()
            .iter()
            .filter_map(|(id, graphics)| {
                let number = scene["specify"][id]["number"].as_u64()?;
                Some((number, drawing(graphics)))
            })
            .collect()
    }

    fn drawing(graphics: &Value) -> Value {
        graphics
            .as_array()
            .unwrap()
            .iter()
            .map(|g| json!({"polylines": g["polylines"], "triangles": g["triangles"]}))
            .collect()
    }

    /// The largest difference between two drawings' numbers, or `None` when they differ in shape
    /// (a callout, stroke or point more or fewer).
    fn farthest(a: &Value, b: &Value) -> Option<f64> {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => Some((x.as_f64()? - y.as_f64()?).abs()),
            (Value::Array(x), Value::Array(y)) if x.len() == y.len() => x
                .iter()
                .zip(y)
                .try_fold(0f64, |m, (x, y)| Some(m.max(farthest(x, y)?))),
            (Value::Object(x), Value::Object(y)) if x.len() == y.len() => x
                .iter()
                .try_fold(0f64, |m, (k, x)| Some(m.max(farthest(x, y.get(k)?)?))),
            _ => (a == b).then_some(0.),
        }
    }

    fn assert_drawn_alike(a: &BTreeMap<u64, Value>, b: &BTreeMap<u64, Value>, what: &str) {
        drawn_alike(a, b, what, 1e-6, &[]);
    }

    /// [`assert_drawn_alike`] to `near` mm, but for the callouts `except` (by number).
    fn drawn_alike(
        a: &BTreeMap<u64, Value>,
        b: &BTreeMap<u64, Value>,
        what: &str,
        near: f64,
        except: &[u64],
    ) {
        assert_eq!(
            a.keys().collect::<Vec<_>>(),
            b.keys().collect::<Vec<_>>(),
            "{what}: the same numbered callouts"
        );
        for (number, drawn) in a {
            if except.contains(number) {
                continue;
            }
            let d = farthest(drawn, &b[number]);
            // The layout's coordinates are computed (#320): alike to a micrometre.
            assert!(
                d.is_some_and(|d| d <= near),
                "{what}: callout {number} is {d:?} mm off"
            );
        }
    }

    fn part(path: &str) -> (Vec<u8>, LoadedPart) {
        let bytes = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/parts")
                .join(path),
        )
        .unwrap();
        (bytes.clone(), load(path, bytes))
    }

    fn load(name: &str, bytes: Vec<u8>) -> LoadedPart {
        crate::part::File::of_bytes(std::path::Path::new(name), bytes)
            .unwrap()
            .load(None)
            .unwrap()
    }

    fn state(answers: &Map<String, Value>) -> crate::tolerancing::State {
        crate::tolerancing::State {
            answers: answers.clone(),
            auto: None,
            gdt: None,
        }
    }

    /// Every table suggestion of `analysis` as an answer, and those of `suggested` (by their
    /// questions' prefixes) left as suggestions: as the editor holds a part when the person takes
    /// its defaults and leaves the datum frame and part settings open.
    fn editor(analysis: &Value, suggested: &[&str]) -> (Map<String, Value>, BTreeSet<String>) {
        let mut answers = Map::new();
        for row in analysis["table"]["rows"].as_array().unwrap() {
            if row["state"] != "stated" && !row["suggestion"].is_null() {
                answers.insert(
                    row["id"].as_str().unwrap().into(),
                    row["suggestion"].clone(),
                );
            }
        }
        let open = answers
            .keys()
            .filter(|q| suggested.iter().any(|p| q.starts_with(p)))
            .cloned()
            .collect();
        (answers, open)
    }

    /// The scene of `answers` with `suggested` shown as suggestions, and the file Save writes of
    /// the rest: its scene as any reader draws it (its own presentation) and its requirements as
    /// `generated` lays them out.
    fn before_and_saved(
        name: &str,
        bytes: &[u8],
        loaded: &LoadedPart,
        answers: &Map<String, Value>,
        suggested: &BTreeSet<String>,
    ) -> (Value, Value, Value) {
        let analysis = api::analyse(loaded).unwrap();
        let scene = Scene::new(loaded)
            .unwrap()
            .scene_with_suggestions(loaded, Some(&analysis), &state(answers), suggested)
            .unwrap();
        let written: Map<String, Value> = answers
            .iter()
            .filter(|(q, _)| !suggested.contains(*q))
            .map(|(q, v)| (q.clone(), v.clone()))
            .collect();
        let list = json!({"fill": written}).to_string();
        let saved = writer::apply::apply_bytes(name, bytes.to_vec(), None, &list)
            .unwrap()
            .bytes;
        let read = pmi_scene(&saved, None).unwrap();
        let saved = load(name, saved);
        let generated = Scene::of_file(&saved)
            .unwrap()
            .file_comparison(&saved)
            .unwrap();
        (scene, read, generated)
    }

    /// #349 on #348: the thumbwheel with every suggestion taken but its lengths (shown, not
    /// kept: datum B would re-base them) and datum B's empty one (a suggestion, not an answer),
    /// and an end face held parallel to B. Save brings the shoulder as B (`cited_datums`, in the
    /// plan Save and the live scene both use); the live scene draws B and the parallelism where
    /// the saved file draws them, numbered alike.
    #[test]
    fn a_datum_the_list_brings_is_drawn_before_save_where_save_writes_it() {
        let name = "GRM-03_thumbwheel_drive_screw.step";
        let (bytes, loaded) = part(name);
        let analysis = api::analyse(&loaded).unwrap();
        let (mut answers, _) = editor(&analysis, &[]);
        answers.insert("part.material".into(), json!("Steel"));
        answers.insert(
            "extra.end".into(),
            json!({"faces": [13], "kind": "parallelism", "value": "0.05", "datums": ["B"]}),
        );
        let suggested: BTreeSet<String> = answers
            .keys()
            .filter(|q| q.starts_with("length:") || *q == "datum.B")
            .cloned()
            .collect();
        let (scene, read, _) = before_and_saved(name, &bytes, &loaded, &answers, &suggested);
        let b = |scene: &Value| scene["specify"]["datum:B"]["number"].as_u64();
        assert!(b(&read).is_some(), "Save writes datum B");
        assert_eq!(
            b(&scene),
            b(&read),
            "B is numbered before Save as Save numbers it"
        );
        drawn_alike(
            &drawn_by_number(&scene),
            &drawn_by_number(&read),
            "thumbwheel, B brought by extra.end",
            1e-6,
            &[],
        );
    }

    /// The parts the live == saved promise is made for (#348): no PMI of their own, millimetre and
    /// inch alike.
    const PARTS: [&str; 4] = [
        "sheet-metal/bent-bracket.step.gz",
        "plate.step",
        "GRM-01_shank.step.gz",
        "GRM-03_thumbwheel_drive_screw.step",
    ];

    /// What the editor leaves open: the datum frame, the part settings, both.
    const OPEN: [&[&str]; 3] = [&["datum.", "part."], &["datum."], &["part."]];

    /// #348: before Save, each callout Save writes is drawn where the file Save writes draws it,
    /// whatever suggestions are shown beside it (quiddity 0.7.0-rc.8: one layout engine, Save's
    /// plan laid out with `generated` and what is beside it around it).
    #[test]
    fn each_callout_save_writes_is_drawn_where_the_saved_file_draws_it() {
        // With the corpus (`SPECIFY_CORPUS`), cadgenbench's flanged spool: with its datum frame
        // open, Save holds back the bolt circle's position, whose plan has the bolt-circle
        // diameter Save writes too (#13, general ⌀90).
        let spool = std::env::var("SPECIFY_CORPUS")
            .ok()
            .map(|c| std::path::Path::new(&c).join("cadgenbench/flanged_spool_132.step"))
            .filter(|p| p.exists())
            .map(|p| {
                let bytes = std::fs::read(&p).unwrap();
                let loaded = load("flanged_spool_132.step", bytes.clone());
                ("flanged_spool_132.step", bytes, loaded)
            });
        let parts = PARTS
            .into_iter()
            .map(|path| {
                let (bytes, loaded) = part(path);
                (path, bytes, loaded)
            })
            .chain(spool);
        for (path, bytes, loaded) in parts {
            let analysis = api::analyse(&loaded).unwrap();
            for open in OPEN {
                let (answers, suggested) = editor(&analysis, open);
                let (scene, read, _) =
                    before_and_saved(path, &bytes, &loaded, &answers, &suggested);
                let file = drawn_by_number(&read);
                assert!(!file.is_empty(), "{path}, {open:?} open: Save numbers some");
                let shown = drawn_by_number(&scene);
                assert_drawn_alike(&shown, &file, &format!("{path}, {open:?} open"));
                // And bit for bit as without the suggestions shown beside them.
                let written: Map<String, Value> = answers
                    .iter()
                    .filter(|(q, _)| !suggested.contains(*q))
                    .map(|(q, v)| (q.clone(), v.clone()))
                    .collect();
                let alone = Scene::new(&loaded)
                    .unwrap()
                    .scene_with_suggestions(
                        &loaded,
                        Some(&analysis),
                        &state(&written),
                        &BTreeSet::new(),
                    )
                    .unwrap();
                drawn_alike(
                    &shown,
                    &drawn_by_number(&alone),
                    &format!("{path}, {open:?} open, alone"),
                    0.,
                    &[],
                );
            }
        }
    }

    /// #348, in inches: NIST CTC-05 without its PMI (the corpus's `_rd`; `SPECIFY_CORPUS`). The
    /// file states inches to its own precision, so alike to 2e-5 mm, every callout (quiddity
    /// 6d35edaa places the two linear hole patterns' frames, #56 and #57, as the file does).
    #[test]
    fn in_inches_each_callout_save_writes_is_drawn_where_the_saved_file_draws_it() {
        let Some(path) = std::env::var("SPECIFY_CORPUS")
            .ok()
            .map(|c| std::path::Path::new(&c).join("nist/nist_ctc_05_asme1_rd.stp"))
            .filter(|p| p.exists())
        else {
            return;
        };
        let name = "nist_ctc_05_asme1_rd.stp";
        let bytes = std::fs::read(&path).unwrap();
        let loaded = load(name, bytes.clone());
        let analysis = api::analyse(&loaded).unwrap();
        for open in OPEN {
            let (answers, suggested) = editor(&analysis, open);
            let (scene, read, generated) =
                before_and_saved(name, &bytes, &loaded, &answers, &suggested);
            let (shown, file) = (drawn_by_number(&scene), drawn_by_number(&read));
            assert!(!file.is_empty(), "{open:?} open: Save numbers some");
            drawn_alike(&shown, &file, &format!("{name}, {open:?} open"), 2e-5, &[]);
            // Those are drawn as `generated` lays out the saved file's own items.
            drawn_alike(
                &shown,
                &drawn_by_number(&generated),
                &format!("{name}, {open:?} open, generated"),
                1e-6,
                &[],
            );
        }
    }

    /// #348: the numbers and notation shown before Save are the ones Save writes, where Save holds
    /// answers back (a position waiting for the datums it cites, a fit for the general tolerance)
    /// and suggestions change what an answer writes (a dimension's ±, with a general tolerance
    /// suggested and not kept).
    #[test]
    fn numbers_and_notation_before_save_are_the_ones_save_writes() {
        for path in PARTS {
            let (bytes, loaded) = part(path);
            let analysis = api::analyse(&loaded).unwrap();
            for open in OPEN {
                let (answers, suggested) = editor(&analysis, open);
                let (scene, _, file) =
                    before_and_saved(path, &bytes, &loaded, &answers, &suggested);
                let notation = |scene: &Value| -> BTreeMap<u64, String> {
                    scene["specify"]
                        .as_object()
                        .unwrap()
                        .values()
                        .filter_map(|m| {
                            let text = m["notation"].as_str()?;
                            // The count Specify names a patterned location with before Save (the
                            // file's scene names none) is not compared; a size's is haecceity's.
                            let text = match leading_count(text) {
                                Some(_) => text.split_once("× ").map_or(text, |(_, t)| t),
                                None => text,
                            };
                            Some((m["number"].as_u64()?, text.to_string()))
                        })
                        .collect()
                };
                let (shown, saved) = (notation(&scene), notation(&file));
                assert!(
                    !saved.is_empty(),
                    "{path}, {open:?} open: Save numbers some"
                );
                assert_eq!(shown, saved, "{path}, {open:?} open");
            }
        }
        // The bracket's "46 ±0.3 from A": with the general tolerance suggested, Save writes its ±.
        let (bytes, loaded) = part("sheet-metal/bent-bracket.step.gz");
        let analysis = api::analyse(&loaded).unwrap();
        let (answers, suggested) = editor(&analysis, &["datum.", "part."]);
        let (scene, _, _) =
            before_and_saved("bent-bracket.step", &bytes, &loaded, &answers, &suggested);
        assert!(
            scene["specify"]
                .as_object()
                .unwrap()
                .values()
                .any(|m| m["number"].is_u64() && m["notation"] == "46 ±0.3"),
            "the bracket's 46 is drawn with the ± Save writes"
        );
    }

    /// The scene of the editor's answers with `open` left as suggestions.
    fn shown(path: &str, open: &[&str]) -> (Value, BTreeSet<String>) {
        let (_, loaded) = part(path);
        let analysis = api::analyse(&loaded).unwrap();
        let (answers, suggested) = editor(&analysis, open);
        let scene = Scene::new(&loaded)
            .unwrap()
            .scene_with_suggestions(&loaded, Some(&analysis), &state(&answers), &suggested)
            .unwrap();
        (scene, suggested)
    }

    /// #348 (B1): a part setting only suggested is drawn, in a notes block of the suggestions
    /// laid out around Save's.
    /// #348: Save's notes block and the suggested settings' are two graphics, each with its own id
    /// and plane (each layout names its block alike): one id is one graphic.
    #[test]
    fn each_graphic_id_is_one_graphic() {
        for path in PARTS {
            for open in [
                &["part.edges", "part.coating", "part.surface_finish"][..],
                &["datum.", "part."],
            ] {
                let (scene, _) = shown(path, open);
                let mut seen: BTreeMap<String, Value> = BTreeMap::new();
                for g in scene["presentation"]["items"]
                    .as_object()
                    .unwrap()
                    .values()
                    .flat_map(|g| g.as_array().unwrap())
                {
                    let Some(id) = g["id"].as_str() else { continue };
                    let drawn = json!([g["polylines"], g["plane_id"]]);
                    if let Some(was) = seen.insert(id.to_string(), drawn.clone()) {
                        assert_eq!(was, drawn, "{path}, {open:?} open: {id} is two graphics");
                    }
                }
                let planes: Vec<&str> = scene["presentation"]["planes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(|p| p["id"].as_str())
                    .collect();
                let unique: BTreeSet<&str> = planes.iter().copied().collect();
                assert_eq!(
                    planes.len(),
                    unique.len(),
                    "{path}, {open:?} open: a plane id twice"
                );
            }
        }
    }

    #[test]
    fn suggested_part_settings_are_drawn() {
        for path in PARTS {
            let (scene, suggested) = shown(path, &["part."]);
            let mut drawn = 0;
            for (id, meta) in scene["specify"].as_object().unwrap() {
                let Some(question) = meta["question"].as_str() else {
                    continue;
                };
                // A setting that writes a note: process and locating write none.
                if !id.starts_with("part.")
                    || !suggested.contains(question)
                    || meta["notation"].is_null()
                {
                    continue;
                }
                let graphics = &scene["presentation"]["items"][id];
                assert!(
                    graphics.as_array().is_some_and(|g| !g.is_empty()),
                    "{path}: {id} is drawn"
                );
                drawn += 1;
            }
            assert!(drawn > 0, "{path}: a setting is suggested");
        }
    }

    /// #348 (B2): every requirement shown is drawn, those Save holds back among them (a position
    /// waiting for the datums it cites, the general dimensions of a fit waiting for the general
    /// tolerance), with no number.
    #[test]
    fn every_requirement_shown_is_drawn() {
        for path in PARTS.into_iter().chain(["general_locations_plate.step"]) {
            for open in OPEN {
                let (scene, _) = shown(path, open);
                // Each requirement the plan of every answer shown makes (as the scene drew them
                // all before #348), Save's or not, is among them.
                let (_, loaded) = part(path);
                let analysis = api::analyse(&loaded).unwrap();
                let (answers, suggested) = editor(&analysis, open);
                let (all, metadata, _, _) = Scene::new(&loaded)
                    .unwrap()
                    .planned(&loaded, &analysis, &answers, false, &suggested, false)
                    .unwrap();
                for collection in ["datums", "dimensions", "tolerances", "threads", "knurls"] {
                    for id in &all.ids[collection] {
                        if metadata.contains_key(id) {
                            assert!(
                                scene["presentation"]["items"][id]
                                    .as_array()
                                    .is_some_and(|g| !g.is_empty()),
                                "{path}, {open:?} open: {id} is shown and drawn"
                            );
                        }
                    }
                }
                for collection in ["datums", "dimensions", "tolerances", "threads", "knurls"] {
                    for row in scene["pmi"]["pmi"][collection]
                        .as_array()
                        .into_iter()
                        .flatten()
                    {
                        let id = row["id"].as_str().unwrap();
                        if scene["specify"].get(id).is_none() {
                            continue;
                        }
                        assert!(
                            scene["presentation"]["items"][id]
                                .as_array()
                                .is_some_and(|g| !g.is_empty()),
                            "{path}, {open:?} open: {id} is drawn"
                        );
                    }
                }
            }
        }
    }

    /// The pairs of items whose text, frames and symbols are drawn over each other as seen square
    /// to a plane: on that plane or one parallel to it, at any depth. Leaders, extension and
    /// dimension lines may cross, as on any drawing; one graphic drawn for two items (a datum and
    /// its feature, a notes block and its notes) is not two.
    fn clashes(scene: &Value) -> Vec<(String, String)> {
        type V3 = [f64; 3];
        let presentation = &scene["presentation"];
        let planes: BTreeMap<&str, &Value> = presentation["planes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some((p["id"].as_str()?, p)))
            .collect();
        let point = |v: &Value| -> V3 {
            let v = v.as_array().unwrap();
            [
                v[0].as_f64().unwrap(),
                v[1].as_f64().unwrap(),
                v[2].as_f64().unwrap(),
            ]
        };
        let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let mut drawn = Vec::new();
        for (id, graphics) in presentation["items"].as_object().unwrap() {
            for g in graphics.as_array().unwrap() {
                let Some(plane) = g["plane_id"].as_str().and_then(|p| planes.get(p)) else {
                    continue;
                };
                let roles = g["polyline_roles"].as_array();
                let ink: Vec<V3> = g["polylines"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| {
                        roles.is_none_or(|r| {
                            r.get(*i)
                                .and_then(Value::as_str)
                                .is_none_or(|r| matches!(r, "text" | "frame" | "symbol"))
                        })
                    })
                    .flat_map(|(_, l)| l.as_array().unwrap().iter().map(point))
                    .collect();
                if !ink.is_empty() {
                    let gid = g["id"].as_str().unwrap_or_default().to_string();
                    drawn.push((
                        id.clone(),
                        gid,
                        point(&plane["x_axis"]),
                        point(&plane["normal"]),
                        ink,
                    ));
                }
            }
        }
        let mut out = Vec::new();
        for (k, (a, ga, x, n, ink)) in drawn.iter().enumerate() {
            let y = [
                n[1] * x[2] - n[2] * x[1],
                n[2] * x[0] - n[0] * x[2],
                n[0] * x[1] - n[1] * x[0],
            ];
            let boxed = |points: &[V3]| {
                points
                    .iter()
                    .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, &q| {
                        let (u, v) = (dot(q, *x), dot(q, y));
                        [b[0].min(u), b[1].min(v), b[2].max(u), b[3].max(v)]
                    })
            };
            let p = boxed(ink);
            for (b, gb, _, m, theirs) in &drawn[k + 1..] {
                if a == b || ga == gb || (dot(*n, *m).abs() - 1.).abs() > 1e-9 {
                    continue;
                }
                let q = boxed(theirs);
                const NEAR: f64 = 1e-6;
                if p[0] < q[2] - NEAR
                    && q[0] < p[2] - NEAR
                    && p[1] < q[3] - NEAR
                    && q[1] < p[3] - NEAR
                {
                    out.push((a.clone(), b.clone()));
                }
            }
        }
        out
    }

    /// #348: what is shown beside what Save writes is laid out around it, so no two callouts are
    /// drawn over each other, as seen square to their planes at any depth; one no clear spot was
    /// found for is named in the scene's `placement_warnings`, never drawn over another silently.
    #[test]
    fn no_two_callouts_are_drawn_over_each_other() {
        for path in PARTS.into_iter().chain(["general_locations_plate.step"]) {
            for open in OPEN {
                let (scene, _) = shown(path, open);
                let warnings = scene["placement_warnings"].as_array().unwrap();
                let found: Vec<_> = clashes(&scene)
                    .into_iter()
                    .filter(|(a, b)| {
                        !warnings
                            .iter()
                            .filter_map(Value::as_str)
                            .any(|w| w.contains(a.as_str()) || w.contains(b.as_str()))
                    })
                    .collect();
                assert!(
                    found.is_empty(),
                    "{path}, {open:?} open: {found:?}; warned {warnings:?}"
                );
            }
        }
    }
}

#[cfg(test)]
mod adopt_tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct Callout {
        strokes: Vec<Vec<[f64; 3]>>,
        roles: Option<&'static str>,
    }

    impl Laid for Callout {
        fn strokes(&self) -> &[Vec<[f64; 3]>] {
            &self.strokes
        }
        fn bare(&self) -> bool {
            self.roles.is_none()
        }
        fn adopt(&mut self, own: &Self) {
            self.roles = own.roles;
        }
    }

    fn at(x: f64, roles: Option<&'static str>) -> Vec<Callout> {
        vec![Callout {
            strokes: vec![vec![[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0]]],
            roles,
        }]
    }

    /// Callout by callout: one whose strokes are the fresh layout's takes its roles; one that
    /// differs (another tool's, or laid out with other options) is left as read, as is one the
    /// fresh layout does not have.
    #[test]
    fn a_partly_matching_file_adopts_the_layout_only_where_it_matches() {
        let fresh = BTreeMap::from([
            ("a".to_string(), at(0.0, Some("laid out"))),
            ("b".to_string(), at(5.0, Some("laid out"))),
        ]);
        let mut read = BTreeMap::from([
            ("a".to_string(), at(0.0, None)),
            ("b".to_string(), at(5.0 + 1e-3, None)),
            ("c".to_string(), at(9.0, None)),
        ]);
        adopt_from(&fresh, &mut read);
        assert_eq!(read["a"][0].roles, Some("laid out"));
        assert_eq!(read["b"][0].roles, None);
        assert_eq!(read["c"][0].roles, None);
    }
}
