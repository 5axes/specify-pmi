//! Shared test support: the captured cases (`tests/fixtures/oracle/`), the corpus, and a
//! JSON comparison (`compare`, and `assert_near` for computed numbers).
//!
//! Each integration test that uses it says `mod common;`. The captured cases are frozen inputs:
//! each case names its input file (committed, or in the corpus) and its sha256, and some carry
//! an analysis, answers or a file written by specify-core 0.2.x that tests read as inputs. The
//! README in `tests/fixtures/oracle/` lists them.

// Each test crate uses a different part of this module.
#![allow(dead_code)]

pub mod accept_all;
pub(crate) mod corpus;
pub mod depths;
pub mod numbering;
pub mod whole_intent;

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

/// `tests/fixtures`.
pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Turn choices already made by an interview into a list of fills and approvals. The
/// supplied values win over suggestions. An optional BOM or process needs its own opt-in.
pub fn approve_edits(analysis: &Value, given: &Map<String, Value>) -> Value {
    let offered = specify_pmi::rules::with_all_defaults(analysis, given).unwrap();
    let mut fill = given.clone();
    let mut accept = Vec::new();
    for row in analysis["table"]["rows"].as_array().unwrap() {
        let id = row["id"].as_str().unwrap();
        if row["state"] != "gap" || fill.contains_key(id) || id.starts_with("hole.full_thread:") {
            continue;
        }
        if let Some(value) = offered.get(id)
            && id != "part.process"
            && !id.starts_with("bom.")
        {
            if *value == row["suggestion"] {
                accept.push(id);
            } else {
                fill.insert(id.to_string(), value.clone());
            }
        }
    }
    serde_json::json!({"fill": fill, "accept_suggestions": accept})
}

/// `tests/fixtures/oracle`.
pub fn oracle_dir() -> PathBuf {
    fixtures().join("oracle")
}

/// Quiddity's STEP corpus, if this run has it: `QUIDDITY_CORPUS` (the capture tool's name for
/// it), else `SPECIFY_CORPUS`, when it names a directory. No default: without either, every
/// corpus case is skipped. `QUIDDITY_CORPUS_REQUIRED` makes a missing corpus fatal in CI.
pub fn corpus_dir() -> Option<PathBuf> {
    let dir = ["QUIDDITY_CORPUS", "SPECIFY_CORPUS"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .find(|dir| dir.is_dir());
    assert!(
        dir.is_some() || std::env::var_os("QUIDDITY_CORPUS_REQUIRED").is_none(),
        "QUIDDITY_CORPUS_REQUIRED: set QUIDDITY_CORPUS or SPECIFY_CORPUS to the corpus directory"
    );
    dir
}

/// A gzipped JSON file, parsed. Panics if it cannot be read: a fixture is broken.
pub fn read_json_gz(path: &Path) -> Value {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut text = String::new();
    flate2::read::GzDecoder::new(&bytes[..])
        .read_to_string(&mut text)
        .unwrap_or_else(|e| panic!("{}: not gzipped UTF-8: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: not JSON: {e}", path.display()))
}

/// Whether `value` is a recorded failure (`{error, message, ..}`) rather than a result.
pub fn is_error(value: &Value) -> bool {
    value.get("error").is_some_and(Value::is_string)
        && value.get("message").is_some_and(Value::is_string)
}

/// Backfills each captured hole's bore faces (`HoleRecord.bore_faces`, which analyses from
/// before quiddity 0.7.0-rc.4 lack) from live holes (`{id, bore_faces}`): the live hole of
/// the same id, else the one whose bore lies among the captured hole's faces.
pub fn with_bore_faces(features: &mut [Value], holes: &[Value]) {
    for f in features.iter_mut().filter(|f| f["family"] == "holes") {
        let faces = f["faces"].as_array().cloned().unwrap_or_default();
        let found = holes.iter().find(|h| h["id"] == f["id"]).or_else(|| {
            holes.iter().find(|h| {
                let bores = h["bore_faces"].as_array().unwrap();
                !bores.is_empty() && bores.iter().all(|b| faces.contains(b))
            })
        });
        if let Some(h) = found {
            f["record"]["bore_faces"] = h["bore_faces"].clone();
        }
    }
}

/// One captured case: an input file of one part, a file of several parts (its file-level
/// artifacts: `parts`, the refused `analysis`, `write`, `readback`), or one part of such a
/// file (`name` ending `#k`).
#[derive(Debug, Clone)]
pub struct Case {
    /// e.g. `parts/plate`, `parts/assembly#1`, `nist/nist_ctc_01_asme1_ap242`,
    /// `corpus/cadgenbench_inputs/cgb202` (a `.gz` input's name drops `.gz`).
    pub name: String,
    /// Its directory under `tests/fixtures/oracle`.
    pub dir: PathBuf,
    /// Its `meta.json`: `kind` (`parts`, `nist`, `corpus`), `input` (relative to the kind's
    /// root), `input_sha256`, `decompressed_sha256` for a `.gz`, `part`, `parts`, `answers`.
    pub meta: Value,
}

pub fn all_corpus() -> bool {
    std::env::var("SPECIFY_CORPUS_ALL").as_deref() == Ok("1")
}

/// Whether a case runs: every committed case, and the corpus cases of `corpus::SUBSET`
/// (all of them with `SPECIFY_CORPUS_ALL=1`). Also accepts globs and artifact suffixes, e.g.
/// corpus/x/y#0/questions.
pub fn case_selected(name: &str) -> bool {
    if all_corpus() || !name.starts_with("corpus/") {
        return true;
    }
    let stem = name
        .strip_prefix("corpus/")
        .unwrap()
        .split('#')
        .next()
        .unwrap();
    let stem = stem.split('/').take(2).collect::<Vec<_>>().join("/");
    corpus::SUBSET.iter().any(|file| glob_match(&stem, file))
}

/// Selected captures, sorted by name. Synthetic and committed NIST fixtures always run.
pub fn cases() -> Vec<Case> {
    all_cases()
        .into_iter()
        .filter(|c| case_selected(&c.name))
        .collect()
}

/// All captures, for explicit lookups and selection coverage checks.
pub fn all_cases() -> Vec<Case> {
    let root = oracle_dir();
    let mut out = Vec::new();
    collect_cases(&root, &root, &mut out);
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The case named `name`; panics if it was not captured.
pub fn case(name: &str) -> Case {
    assert!(
        case_selected(name),
        "named regression {name} must be in tests/common/corpus.rs"
    );
    all_cases()
        .into_iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no oracle case {name}"))
}

fn collect_cases(root: &Path, dir: &Path, out: &mut Vec<Case>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let meta = path.join("meta.json.gz");
        if meta.is_file() {
            let name = path
                .strip_prefix(root)
                .expect("under the oracle")
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.push(Case {
                name,
                dir: path.clone(),
                meta: read_json_gz(&meta),
            });
        }
        collect_cases(root, &path, out);
    }
}

impl Case {
    /// `parts`, `nist` or `corpus`.
    pub fn kind(&self) -> &str {
        self.meta["kind"].as_str().expect("meta.kind")
    }

    /// Which part of its file this case is, for a part of a file of several; else None.
    pub fn part(&self) -> Option<usize> {
        self.meta["part"].as_u64().map(|k| k as usize)
    }

    /// The input file, or None when it is a corpus file this run does not have (the caller
    /// skips the case; the reason is printed). A `.gz` input is decompressed once to a
    /// temporary file, whose path is returned. Panics when a committed input is missing, or
    /// when the input's bytes are not those the case was captured from.
    pub fn input(&self) -> Option<PathBuf> {
        let rel = self.meta["input"].as_str().expect("meta.input");
        let root = match self.kind() {
            "parts" => fixtures().join("parts"),
            "nist" => fixtures().join("nist"),
            "corpus" => match corpus_dir() {
                Some(dir) => dir,
                None => {
                    println!("skipped {}: no corpus (set QUIDDITY_CORPUS)", self.name);
                    return None;
                }
            },
            other => panic!("{}: unknown kind {other}", self.name),
        };
        let path = root.join(rel);
        if !path.is_file() {
            if self.kind() == "corpus" {
                assert!(
                    std::env::var_os("QUIDDITY_CORPUS_REQUIRED").is_none(),
                    "QUIDDITY_CORPUS_REQUIRED: {}: missing corpus input {}",
                    self.name,
                    path.display()
                );
                println!(
                    "skipped {}: {} is not in the corpus",
                    self.name,
                    path.display()
                );
                return None;
            }
            panic!(
                "{}: committed input {} is missing",
                self.name,
                path.display()
            );
        }
        let stored = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let sha = self.meta["input_sha256"]
            .as_str()
            .expect("meta.input_sha256");
        assert_eq!(
            sha256(&stored),
            sha,
            "{}: {} is not the file the case was captured from",
            self.name,
            path.display()
        );
        if !rel.to_ascii_lowercase().ends_with(".gz") {
            return Some(path);
        }
        let inner = self.meta["decompressed_sha256"]
            .as_str()
            .expect("meta.decompressed_sha256 for a .gz input");
        Some(decompressed(&path, inner))
    }

    /// The artifact `name` exactly as it was captured, with no refresh or backfill: for tests
    /// about the frozen captures themselves.
    pub fn captured(&self, name: &str) -> Option<Value> {
        let path = self.dir.join(format!("{name}.json.gz"));
        path.is_file().then(|| read_json_gz(&path))
    }

    /// The artifact `name` (`analysis`, `apply`, `serve`, ..: `<name>.json.gz`), if the case
    /// has it. A recorded failure is an artifact too (`is_error`).
    pub fn artifact(&self, name: &str) -> Option<Value> {
        let path = self.dir.join(format!("{name}.json.gz"));
        let mut value = path.is_file().then(|| read_json_gz(&path))?;
        // A captured analysis from before the dimensioning planner is stale (applying it with
        // a general tolerance is refused): the case's input is analysed again instead.
        if name == "analysis"
            && value.get("faces").is_some()
            && value.get("dimensioning").is_none()
            && let Some(fresh) = self.fresh_analysis()
        {
            return Some(fresh);
        }
        if name == "analysis"
            && value.get("faces").is_some()
            && value.get("datum_candidates").is_none()
            && let Some(live) = self.live_facts()
        {
            value["datum_candidates"] = live["datum_candidates"].clone();
            // Each face's exact plane or axis, by id.
            for face in value["faces"].as_array_mut().unwrap() {
                let Some(id) = face["id"].as_u64() else {
                    continue;
                };
                let Some(exact) = live["faces"].get(id as usize) else {
                    continue;
                };
                for key in ["plane", "axis"] {
                    if let Some(v) = exact.get(key) {
                        face[key] = v.clone();
                    }
                }
            }
        }
        if name == "analysis"
            && let Some(features) = value.get_mut("features").and_then(Value::as_array_mut)
            && features
                .iter()
                .any(|f| f["family"] == "holes" && f["record"].get("bore_faces").is_none())
            && let Some(live) = self.live_facts()
        {
            with_bore_faces(features, live["holes"].as_array().unwrap());
        }
        Some(value)
    }

    /// The facts of the case's input that the captured 0.2.x analyses predate and the rules
    /// read, made live: quiddity's datum candidates (`datum_candidates`), each face's exact
    /// plane or axis (`faces`, by index) and each hole's bore faces (`holes`). None when the
    /// input is a corpus file this run does not have. Made once per case and process.
    fn live_facts(&self) -> Option<Value> {
        static MADE: OnceLock<Mutex<HashMap<String, Option<Value>>>> = OnceLock::new();
        let made = MADE.get_or_init(Default::default);
        if let Some(found) = made.lock().unwrap().get(&self.name) {
            return found.clone();
        }
        let found = self.input().and_then(|input| {
            // Python's loader listed a part Specify's does not: CTC-02's second part is a
            // one-face SHELL, and haecceity reads the file as its one solid. That case's
            // captured analysis stays as captured.
            if let Some(k) = self.part() {
                let file = specify_pmi::part::File::read(&input)
                    .unwrap_or_else(|e| panic!("{}: {e}", self.name));
                if k >= file.definitions().len() {
                    return None;
                }
            }
            let loaded = specify_pmi::part::load(&input, self.part())
                .unwrap_or_else(|e| panic!("{}: {e}", self.name));
            let candidates = specify_pmi::api::datum_candidates(&loaded, None)
                .unwrap_or_else(|e| panic!("{}: {e}", self.name));
            let faces = specify_pmi::features::describe_faces(&loaded)
                .unwrap_or_else(|e| panic!("{}: {e}", self.name));
            // Each live hole's id and bore faces.
            let holes: Vec<Value> = specify_pmi::features::recognise(&loaded)
                .unwrap_or_else(|e| panic!("{}: {e}", self.name))
                .into_iter()
                .filter(|f| f.family == "holes")
                .map(|f| serde_json::json!({"id": f.id, "bore_faces": f.record["bore_faces"]}))
                .collect();
            Some(
                serde_json::json!({"datum_candidates": candidates, "faces": faces, "holes": holes}),
            )
        });
        made.lock()
            .unwrap()
            .insert(self.name.clone(), found.clone());
        found
    }

    /// A fresh analysis of the case's input, for a captured analysis that predates the
    /// dimensioning planner (Paul's rule: read the file again, never trust a stale analysis).
    /// None when the input is a corpus file this run does not have. Made once per case.
    fn fresh_analysis(&self) -> Option<Value> {
        static MADE: OnceLock<Mutex<HashMap<String, Option<Value>>>> = OnceLock::new();
        let made = MADE.get_or_init(Default::default);
        if let Some(found) = made.lock().unwrap().get(&self.name) {
            return found.clone();
        }
        let found = self.input().and_then(|input| {
            // As for live facts: a part Specify's loader does not list keeps its capture.
            if let Some(k) = self.part() {
                let file = specify_pmi::part::File::read(&input)
                    .unwrap_or_else(|e| panic!("{}: {e}", self.name));
                if k >= file.definitions().len() {
                    return None;
                }
            }
            let loaded = specify_pmi::part::load(&input, self.part())
                .unwrap_or_else(|e| panic!("{}: {e}", self.name));
            Some(
                specify_pmi::api::analyse(&loaded).unwrap_or_else(|e| panic!("{}: {e}", self.name)),
            )
        });
        made.lock()
            .unwrap()
            .insert(self.name.clone(), found.clone());
        found
    }

    /// The STEP specify-core 0.2.x wrote (`written.step.gz`, synthetic and NIST cases),
    /// decompressed to a temporary file; None when the case has none.
    pub fn written_step(&self) -> Option<PathBuf> {
        let path = self.dir.join("written.step.gz");
        if !path.is_file() {
            return None;
        }
        let bytes = gunzip(&std::fs::read(&path).expect("written.step.gz"));
        Some(decompressed(&path, &sha256(&bytes)))
    }
}

/// The sha256 of `bytes`, lower-case hex.
pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn gunzip(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_end(&mut out)
        .expect("gzip");
    out
}

/// `gz` decompressed to `<temp>/specify-pmi-oracle/<sha>/<name without .gz>`, once per
/// process and reused across processes; panics unless its sha256 is `expected`.
pub fn decompressed(gz: &Path, expected: &str) -> PathBuf {
    static DONE: OnceLock<Mutex<HashMap<PathBuf, PathBuf>>> = OnceLock::new();
    let done = DONE.get_or_init(Default::default);
    let mut done = done.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(path) = done.get(gz) {
        return path.clone();
    }
    let name = gz.file_name().expect("file name").to_string_lossy();
    let name = name
        .strip_suffix(".gz")
        .or_else(|| name.strip_suffix(".GZ"))
        .unwrap_or_else(|| panic!("{}: not a .gz", gz.display()));
    let dir = std::env::temp_dir()
        .join("specify-pmi-oracle")
        .join(expected);
    let out = dir.join(name);
    let fresh = std::fs::read(&out).is_ok_and(|bytes| sha256(&bytes) == expected);
    if !fresh {
        let bytes = gunzip(&std::fs::read(gz).unwrap_or_else(|e| panic!("{}: {e}", gz.display())));
        assert_eq!(
            sha256(&bytes),
            expected,
            "{}: decompressed bytes are not those the case was captured from",
            gz.display()
        );
        std::fs::create_dir_all(&dir).expect("temporary directory");
        // Written aside and renamed, so a concurrent process never reads half a file.
        let part = dir.join(format!("{name}.{}.part", std::process::id()));
        std::fs::write(&part, &bytes).expect("temporary file");
        std::fs::rename(&part, &out).expect("rename");
    }
    done.insert(gz.to_path_buf(), out.clone());
    out
}

/// A scenario: an answer set transcribed from one of specify-core's tests, on one case.
#[derive(Debug, Clone)]
pub struct Scenario {
    /// The file stem under `tests/fixtures/oracle/scenarios/`.
    pub name: String,
    /// The case whose analysis it answers.
    pub case: String,
    pub answers: Value,
    pub why: String,
    /// The specify-core test (file::function) it comes from.
    pub from: String,
    /// The whole input (`accept_defaults`, `write` when present).
    pub spec: Value,
}

/// Every scenario, sorted by name.
pub fn scenarios() -> Vec<Scenario> {
    let dir = oracle_dir().join("scenarios");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .collect()
        })
        .unwrap_or_default();
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let name = path
                .file_stem()
                .expect("stem")
                .to_string_lossy()
                .into_owned();
            let text = std::fs::read_to_string(&path).expect("scenario");
            let spec: Value =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let text = |key: &str| spec[key].as_str().unwrap_or_default().to_owned();
            Scenario {
                case: text("case"),
                answers: spec["answers"].clone(),
                why: text("why"),
                from: text("from"),
                spec,
                name,
            }
        })
        .filter(|s| case_selected(&s.case))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Comparison
// ---------------------------------------------------------------------------------------------

/// One place where two JSON values differ. `None` on one side: the key or element is missing
/// there. Paths read `faces[3].area`, `features[id=holes:3].faces[0]` (an array aligned by a
/// key); the root is `""`.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    pub case: String,
    pub path: String,
    pub expected: Option<Value>,
    pub actual: Option<Value>,
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let show = |v: &Option<Value>| match v {
            None => "(missing)".to_owned(),
            Some(v) => {
                let text = v.to_string();
                if text.chars().count() > 120 {
                    format!("{}...", text.chars().take(120).collect::<String>())
                } else {
                    text
                }
            }
        };
        write!(
            f,
            "{} {}: expected {} actual {}",
            self.case,
            self.path,
            show(&self.expected),
            show(&self.actual)
        )
    }
}

/// How numbers are compared, and which arrays are aligned by a key rather than by index.
/// Two numbers are equal when `|a - b| <= max(relative * max(|a|, |b|), absolute)`.
#[derive(Debug, Clone)]
pub struct Tolerances {
    pub relative: f64,
    pub absolute: f64,
    /// (path glob, relative, absolute): the first whose glob matches a number's path wins.
    pub overrides: Vec<(String, f64, f64)>,
    /// (path glob of an array, key): its elements are paired by `element[key]`.
    pub aligned: Vec<(String, String)>,
}

impl Default for Tolerances {
    /// Relative 1e-9, no absolute floor, no overrides, arrays by index.
    fn default() -> Self {
        Self {
            relative: 1e-9,
            absolute: 0.0,
            overrides: Vec::new(),
            aligned: Vec::new(),
        }
    }
}

impl Tolerances {
    /// Numbers at paths matching `glob` (e.g. `faces[*].area`) compare with these tolerances.
    pub fn with(mut self, glob: &str, relative: f64, absolute: f64) -> Self {
        self.overrides.push((glob.to_owned(), relative, absolute));
        self
    }

    /// The array at paths matching `glob` (e.g. `features`) is aligned by `element[key]`
    /// (e.g. `id`): elements pair by key, not position, and paths read `features[id=holes:3]`.
    /// Elements without the key, or with a key seen twice, fall back to their index.
    pub fn align(mut self, glob: &str, key: &str) -> Self {
        self.aligned.push((glob.to_owned(), key.to_owned()));
        self
    }

    fn numbers_at(&self, path: &str) -> (f64, f64) {
        self.overrides
            .iter()
            .find(|(glob, _, _)| glob_match(glob, path))
            .map_or((self.relative, self.absolute), |&(_, r, a)| (r, a))
    }

    fn key_at(&self, path: &str) -> Option<&str> {
        self.aligned
            .iter()
            .find(|(glob, _)| glob_match(glob, path))
            .map(|(_, key)| key.as_str())
    }
}

/// Every difference between `expected` and `actual` (objects by key, in any order; arrays by
/// index or by key; numbers within `tolerances`; everything else exactly). Missing and extra
/// keys and elements are differences too.
pub fn compare(
    case: &str,
    expected: &Value,
    actual: &Value,
    tolerances: &Tolerances,
) -> Vec<Difference> {
    let mut out = Vec::new();
    walk(case, "", expected, actual, tolerances, &mut out);
    out
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_owned()
    } else {
        format!("{path}.{key}")
    }
}

fn walk(
    case: &str,
    path: &str,
    expected: &Value,
    actual: &Value,
    tol: &Tolerances,
    out: &mut Vec<Difference>,
) {
    let differ = |out: &mut Vec<Difference>| {
        out.push(missing(case, path.to_owned(), Some(expected), Some(actual)))
    };
    match (expected, actual) {
        (Value::Object(p), Value::Object(r)) => {
            for (key, pv) in p {
                let at = join(path, key);
                match r.get(key) {
                    Some(rv) => walk(case, &at, pv, rv, tol, out),
                    None => out.push(missing(case, at, Some(pv), None)),
                }
            }
            for (key, rv) in r {
                if !p.contains_key(key) {
                    out.push(missing(case, join(path, key), None, Some(rv)));
                }
            }
        }
        (Value::Array(p), Value::Array(r)) => {
            let keyed = tol
                .key_at(path)
                .and_then(|key| Some((key, by_key(p, key)?, by_key(r, key)?)));
            match keyed {
                Some((key, pk, rk)) => {
                    for (k, pv) in &pk {
                        let at = format!("{path}[{key}={k}]");
                        match rk.get(k) {
                            Some(rv) => walk(case, &at, pv, rv, tol, out),
                            None => out.push(missing(case, at, Some(pv), None)),
                        }
                    }
                    for (k, rv) in &rk {
                        if !pk.contains_key(k) {
                            out.push(missing(case, format!("{path}[{key}={k}]"), None, Some(rv)));
                        }
                    }
                }
                None => {
                    for i in 0..p.len().max(r.len()) {
                        let at = format!("{path}[{i}]");
                        match (p.get(i), r.get(i)) {
                            (Some(pv), Some(rv)) => walk(case, &at, pv, rv, tol, out),
                            (pv, rv) => out.push(missing(case, at, pv, rv)),
                        }
                    }
                }
            }
        }
        (Value::Number(p), Value::Number(r)) => {
            let equal = match (p.as_i64(), r.as_i64(), p.as_u64(), r.as_u64()) {
                (Some(a), Some(b), _, _) => a == b,
                (_, _, Some(a), Some(b)) => a == b,
                _ => {
                    let (a, b) = (
                        p.as_f64().unwrap_or(f64::NAN),
                        r.as_f64().unwrap_or(f64::NAN),
                    );
                    let (relative, absolute) = tol.numbers_at(path);
                    (a - b).abs() <= (relative * a.abs().max(b.abs())).max(absolute)
                }
            };
            if !equal {
                differ(out);
            }
        }
        _ if expected == actual => {}
        _ => differ(out),
    }
}

fn missing(
    case: &str,
    path: String,
    expected: Option<&Value>,
    actual: Option<&Value>,
) -> Difference {
    Difference {
        case: case.to_owned(),
        path,
        expected: expected.cloned(),
        actual: actual.cloned(),
    }
}

/// The elements of `items` by `item[key]` (a string as is, anything else as its JSON text);
/// None if any element lacks the key or two share one.
fn by_key<'a>(items: &'a [Value], key: &str) -> Option<BTreeMap<String, &'a Value>> {
    let mut out = BTreeMap::new();
    for item in items {
        let k = match item.get(key)? {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        if out.insert(k, item).is_some() {
            return None;
        }
    }
    Some(out)
}

/// How near a computed number must be to the number a test expects (#320): within
/// `1e-9` absolute (mm, degrees or whatever the number measures) or `1e-9` relative to the
/// larger magnitude, whichever is wider. Computed values differ in their last digits between
/// platforms (CI Linux planned `4.8999999999999995` where macOS planned `4.9`), so a test never
/// compares a computed number exactly or as text; ids, names, kinds and counts still compare
/// exactly.
pub const NEAR: f64 = 1e-9;

/// The `NEAR` tolerances: numbers within `NEAR` absolute or relative, everything else exactly.
pub fn near_tolerances() -> Tolerances {
    Tolerances {
        relative: NEAR,
        absolute: NEAR,
        ..Tolerances::default()
    }
}

/// Whether two computed numbers are equal within `NEAR`.
pub fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= (NEAR * a.abs().max(b.abs())).max(NEAR)
}

/// Whether `actual` matches `expected` structurally (as JSON): numbers within `NEAR`,
/// everything else (strings, booleans, keys, array lengths) exactly.
pub fn near_json(actual: impl serde::Serialize, expected: impl serde::Serialize) -> bool {
    let (actual, expected) = (to_json(actual), to_json(expected));
    compare("", &expected, &actual, &near_tolerances()).is_empty()
}

/// Asserts `actual` matches `expected` structurally (as JSON: a number, an `Option`, an array,
/// a tuple or a `Value`): numbers within `NEAR`, everything else exactly. A failure lists each
/// difference by its path (e.g. `[1].distance`).
#[track_caller]
pub fn assert_near(actual: impl serde::Serialize, expected: impl serde::Serialize) {
    assert_near_msg(actual, expected, "")
}

/// `assert_near` with a note in the failure message.
#[track_caller]
pub fn assert_near_msg(
    actual: impl serde::Serialize,
    expected: impl serde::Serialize,
    note: impl fmt::Display,
) {
    let (actual, expected) = (to_json(actual), to_json(expected));
    let differences = compare("", &expected, &actual, &near_tolerances());
    if !differences.is_empty() {
        let listed: Vec<String> = differences
            .iter()
            .map(|d| {
                let show =
                    |v: &Option<Value>| v.as_ref().map_or("(missing)".into(), Value::to_string);
                let at = if d.path.is_empty() {
                    "(the value)"
                } else {
                    &d.path
                };
                format!(
                    "  {at}: expected {} actual {}",
                    show(&d.expected),
                    show(&d.actual)
                )
            })
            .collect();
        panic!(
            "not equal within {NEAR}: {note}\n{}\n  expected: {expected}\n  actual: {actual}",
            listed.join("\n")
        );
    }
}

fn to_json(value: impl serde::Serialize) -> Value {
    serde_json::to_value(value).expect("a test value serialises to JSON")
}

/// Whether `text` matches `glob`, where `*` matches any run of characters (including none,
/// dots and brackets) and every other character only itself.
pub fn glob_match(glob: &str, text: &str) -> bool {
    if !glob.contains('*') {
        return glob == text;
    }
    let (g, t): (Vec<char>, Vec<char>) = (glob.chars().collect(), text.chars().collect());
    let (mut gi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if gi < g.len() && g[gi] == '*' {
            star = Some((gi, ti));
            gi += 1;
        } else if gi < g.len() && g[gi] == t[ti] {
            gi += 1;
            ti += 1;
        } else if let Some((sg, st)) = star {
            gi = sg + 1;
            ti = st + 1;
            star = Some((sg, st + 1));
        } else {
            return false;
        }
    }
    g[gi..].iter().all(|&c| c == '*')
}

pub mod upgrade;

/// Apply the public edit-list representation and report every refusal on failure.
pub fn apply_edits(
    part: &specify_pmi::part::LoadedPart,
    list: Value,
) -> specify_pmi::writer::apply::Applied {
    let list = specify_pmi::edits::parse_value(list).unwrap();
    specify_pmi::writer::apply::apply(part, &list).unwrap_or_else(|errors| panic!("{errors:#?}"))
}

/// quiddity 0.7.0-rc.9 (#418): a save extends the part's written "PMI callouts" view in place
/// (its DRAUGHTING_MODEL record rewritten) instead of adding a numbered copy. `old` and `new` are
/// one record's text before and after: whether they are that view, with its name and context
/// kept, every item it dropped gone from `after`, and every item it gained new to it.
pub fn callouts_rewrite(before: &str, after: &str, old: &str, new: &str) -> bool {
    fn parts(text: &str) -> Option<(&str, Vec<&str>, &str)> {
        let (head, rest) = text.split_once("=DRAUGHTING_MODEL('PMI callouts")?;
        let (name, rest) = rest.split_once("',(")?;
        let (items, context) = rest.split_once("),")?;
        let _ = head;
        Some((name, items.split(',').map(str::trim).collect(), context))
    }
    let defined = |file: &str, id: &str| {
        file.starts_with(&format!("{id}=")) || file.contains(&format!("\n{id}="))
    };
    let (Some((name, was, context)), Some((name2, now, context2))) = (parts(old), parts(new))
    else {
        return false;
    };
    name == name2
        && context == context2
        && was
            .iter()
            .filter(|i| !now.contains(i))
            .all(|i| !defined(after, i))
        && now
            .iter()
            .filter(|i| !was.contains(i))
            .all(|i| !defined(before, i))
}

/// `before` with each "PMI callouts" view record replaced by its rewrite in `after`, where that
/// rewrite is [`callouts_rewrite`]'s: the file as an append-only save of rc.9 leaves it.
pub fn with_callouts_from(before: &str, after: &str) -> String {
    before
        .split_inclusive('\n')
        .map(|line| {
            let Some((id, _)) = line.split_once('=') else {
                return line.to_string();
            };
            if !line.contains("=DRAUGHTING_MODEL('PMI callouts") {
                return line.to_string();
            }
            let now = after
                .split_inclusive('\n')
                .find(|l| l.starts_with(&format!("{id}=")));
            match now {
                Some(now) if callouts_rewrite(before, after, line.trim_end(), now.trim_end()) => {
                    now.to_string()
                }
                _ => line.to_string(),
            }
        })
        .collect()
}
