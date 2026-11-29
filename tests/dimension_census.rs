//! The dimension census (joint list 2.1-2.4, the gate for moving Specify's dimension selection
//! into quiddity's planner): for each named part, every dimension the intent states, as
//! (kind, faces, reference, nominal, tolerance), compared with the census recorded before the
//! move. A dimension the move loses, or one it adds, must be listed below with its reason.
//!
//! `CENSUS_WRITE=1` records the census again (only at the commit the baseline names).

use serde_json::{Map, Value, json};
use specify_pmi::{api, part, rules};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

const PARTS: [&str; 9] = [
    "fixtures/parts/pin.step",
    "fixtures/spindle.step",
    "fixtures/parts/GRM-02_shaft.step",
    "corpus:gramel/GRM-05_depth_lock_bolt.step",
    "fixtures/parts/plate.step",
    "fixtures/parts/general_locations_plate.step",
    "corpus:nist/nist_ctc_02_asme1_rc.stp",
    "corpus:nist/nist_ctc_04_asme1_rd.stp",
    "corpus:nist/nist_ctc_05_asme1_rd.stp",
];

/// Each listed difference: part, `lost` or `added`, the census entry, and why.
const DIFFERENCES: &[(&str, &str, &str, &str)] = &[];

fn path(name: &str) -> Option<PathBuf> {
    match name.strip_prefix("corpus:") {
        Some(rel) => {
            let root = std::env::var_os("SPECIFY_CORPUS")
                .or_else(|| std::env::var_os("QUIDDITY_CORPUS"))?;
            Some(PathBuf::from(root).join(rel)).filter(|p| p.is_file())
        }
        None => Some(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join(name),
        ),
    }
}

fn faces(row: &Map<String, Value>, key: &str) -> Vec<u64> {
    let mut v: Vec<u64> = row
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect();
    v.sort_unstable();
    v
}

fn tolerance(row: &Map<String, Value>) -> String {
    if row.get("basic") == Some(&json!(true)) {
        return "basic".into();
    }
    let field = |k: &str| row.get(k).map_or(String::new(), |v| v.to_string());
    let prefix = if row.get("general") == Some(&json!(true)) {
        "general "
    } else {
        ""
    };
    format!(
        "{prefix}{} {} {}",
        field("fit"),
        field("upper"),
        field("lower")
    )
    .trim()
    .to_string()
}

fn census(file: &Path) -> BTreeSet<String> {
    let loaded = part::load(file, None).unwrap();
    let analysis = api::analyse(&loaded).unwrap();
    let given = json!({"part.material": "steel"});
    let mut answers = rules::with_all_defaults(&analysis, given.as_object().unwrap()).unwrap();
    // A default approval that `apply` refuses (its suggestion disagrees) is answered none and
    // recorded, so the rest of the part is still counted.
    let mut refused = BTreeSet::new();
    let intent = loop {
        match rules::apply(&analysis, &answers) {
            Ok(intent) => break intent,
            Err(e) => {
                let message = e.to_string();
                let id = message
                    .split_once(": choose ")
                    .map(|(id, _)| id.trim_start_matches("invalid: ").to_string())
                    .filter(|id| answers.contains_key(id))
                    .unwrap_or_else(|| panic!("{}: {message}", file.display()));
                answers.insert(id, json!("none"));
                refused.insert(format!("refused approval: {message}"));
            }
        }
    };
    refused.extend(
        intent
            .requirements
            .iter()
            .chain(&intent.general)
            .filter(|r| !r.contains_key("not_written_reason"))
            .filter_map(|r| {
                let kind = r.get("kind").and_then(Value::as_str)?;
                if !matches!(kind, "size" | "location") {
                    return None;
                }
                let nominal = r
                    .get("nominal")
                    .or_else(|| r.get("distance"))
                    .and_then(Value::as_f64)?;
                Some(format!(
                    "{kind} {:?} from {:?} = {:.4} [{}]",
                    faces(r, "faces"),
                    faces(r, "reference"),
                    nominal,
                    tolerance(r)
                ))
            }),
    );
    refused
}

#[test]
fn the_planner_states_every_dimension_the_census_recorded() {
    let record = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/census/census.json");
    let write = std::env::var_os("CENSUS_WRITE").is_some();
    let recorded: BTreeMap<String, BTreeSet<String>> = if write {
        BTreeMap::new()
    } else {
        serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap()
    };
    let mut now = BTreeMap::new();
    let mut unexplained = Vec::new();
    for name in PARTS {
        let Some(file) = path(name) else {
            eprintln!("skipping {name}: set SPECIFY_CORPUS");
            continue;
        };
        let current = census(&file);
        if let Some(before) = recorded.get(name) {
            let listed = |change: &str, entry: &String| {
                DIFFERENCES
                    .iter()
                    .any(|(p, c, e, _)| *p == name && *c == change && e == entry)
            };
            for lost in before.difference(&current) {
                if !listed("lost", lost) {
                    unexplained.push(format!("{name}: lost {lost}"));
                }
            }
            for added in current.difference(before) {
                if !listed("added", added) {
                    unexplained.push(format!("{name}: added {added}"));
                }
            }
            for (p, c, e, _) in DIFFERENCES.iter().filter(|(p, ..)| *p == name) {
                let holds = match *c {
                    "lost" => before.contains(*e) && !current.contains(*e),
                    _ => current.contains(*e) && !before.contains(*e),
                };
                if !holds {
                    unexplained.push(format!("{p}: listed {c} no longer holds: {e}"));
                }
            }
        }
        now.insert(name.to_string(), current);
    }
    if write {
        std::fs::create_dir_all(record.parent().unwrap()).unwrap();
        std::fs::write(&record, serde_json::to_string_pretty(&now).unwrap() + "\n").unwrap();
        return;
    }
    assert!(
        unexplained.is_empty(),
        "census differences not listed:\n{}",
        unexplained.join("\n")
    );
}
