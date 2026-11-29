//! A location to a curved end (#314) is written to the point where the part's bound touches the
//! cylinder (quiddity's `Support::tangent`), on that face: it reads back with its value, its
//! face, and a measurement of that value, not one to the cylinder's axis.
mod common;

use std::collections::BTreeSet;

use haecceity::{p21::Document, pmi};
use quiddity::dimensioning::{Kind, Required, Support};
use serde_json::{Value, json};
use specify_pmi::{api, part, rules, writer};

fn save(loaded: &part::LoadedPart) -> part::LoadedPart {
    let analysis = api::analyse(loaded).unwrap();
    let given = json!({"part.material":"steel"});
    let intent = rules::apply_with_defaults(&analysis, given.as_object().unwrap(), true).unwrap();
    let (bytes, _) = writer::write_bytes(loaded, &intent, None).unwrap();
    part::load_bytes("back.step", bytes).unwrap()
}

fn check_saved(back: &part::LoadedPart) -> usize {
    let read = pmi::read(
        &Document::parse(back.bytes.to_vec()).unwrap(),
        std::slice::from_ref(&back.definition),
    )
    .unwrap();
    let p = &read.parts[0];
    let measured = haecceity::presentation::linear::measurements_for_part(&back.part, p);
    let mut ends = 0;
    for a in p
        .attributes
        .iter()
        .filter(|a| a.name == "specify dimension plan")
    {
        let pmi::AttributeValue::Text(text) = &a.items[0].1 else {
            panic!("plan");
        };
        let value: Value = serde_json::from_str(text).unwrap();
        let r: Required = serde_json::from_value(value["required"].clone()).unwrap();
        let Kind::Location { from, to, .. } = &r.kind else {
            continue;
        };
        if !from.feature.starts_with("end:") && !to.feature.starts_with("end:") {
            continue;
        }
        ends += 1;
        let Some(pmi::NoteOwner::Dimension(id)) = a.on else {
            panic!("dimension owner");
        };
        let d = &p.dimensions[id.0];
        let pmi::Quantity::Length(n) = &d.nominal.as_ref().unwrap().quantity else {
            panic!("length");
        };
        assert!((n.mm() - r.nominal).abs() < 1e-6, "{}: {}", r.id, n.mm());
        let pmi::DimensionKind::Location { from: f, to: t, .. } = d.kind else {
            panic!("{}: location", r.id);
        };
        let supports: Vec<Support> = serde_json::from_value(value["supports"].clone()).unwrap();
        for (written, planned) in [(f, from), (t, to)] {
            let faces: BTreeSet<usize> = specify_pmi::existing::faces_of(p, &[written])
                .into_iter()
                .collect();
            let planned = supports
                .iter()
                .find(|s| s.feature == planned.feature)
                .unwrap_or(planned);
            match &planned.tangent {
                Some(tangent) => assert_eq!(faces, BTreeSet::from([tangent.face]), "{}", r.id),
                None if planned.feature.starts_with("end:") => panic!("{}: no tangent", r.id),
                None => {}
            }
        }
        let m = measured[id.0]
            .as_ref()
            .unwrap_or_else(|| panic!("{}: no measurement", r.id));
        assert!(
            (m.length() - r.nominal).abs() < 1e-6,
            "{}: measured {} for {}",
            r.id,
            m.length(),
            r.nominal
        );
    }
    ends
}

#[test]
fn a_location_to_a_curved_end_reads_back_at_the_tangent_point() {
    let loaded = part::load(&common::fixtures().join("parts/GRM-02_shaft.step"), None).unwrap();
    let back = save(&loaded);
    let ends = check_saved(&back);
    assert!(ends > 0, "GRM-02 must exercise a curved end");
    // Saved again, the file's own curved-end locations are neither lost nor repeated.
    assert_eq!(check_saved(&save(&back)), ends);
}

/// NIST CTC-02's curved ends are drafted cylinders (axis ~3° off), for which quiddity f7e7570a
/// gives no tangent: their locations (#314's 680, 375, 185, 230) are reported not written, never
/// written to the axis nor dropped silently. FLIPS when quiddity rc.4 gives drafted cylinders a
/// tangent: then these rows must be written and read back as GRM-02's are.
#[test]
fn ctc02_curved_ends_without_a_tangent_are_reported_not_written() {
    let Some(corpus) = common::corpus_dir() else {
        return;
    };
    let loaded = part::load(&corpus.join("nist/nist_ctc_02_asme1_rc.stp"), None).unwrap();
    let analysis = api::analyse(&loaded).unwrap();
    let mut answers = json!({"part.material":"steel"})
        .as_object()
        .unwrap()
        .clone();
    // On this base some general-row defaults refuse themselves ("choose X or none", another
    // lane's); answer those none: they are not curved-end rows.
    let intent = loop {
        match rules::apply_with_defaults(&analysis, &answers, true) {
            Ok(intent) => break intent,
            Err(e) => {
                let msg = e.to_string();
                let (id, _) = msg.split_once(": choose ").expect(&msg);
                assert!(!answers.contains_key(id), "{msg}");
                answers.insert(id.to_owned(), json!("none"));
            }
        }
    };
    let ends: BTreeSet<String> = intent
        .requirements
        .iter()
        .chain(&intent.general)
        .filter_map(|r| {
            let id = r.get("planner")?["required"]["id"].as_str()?;
            id.contains("end:").then(|| id.to_owned())
        })
        .collect();
    assert!(!ends.is_empty(), "CTC-02 plans curved-end locations");
    let (_, report) = writer::write_bytes(&loaded, &intent, None).unwrap();
    for id in &ends {
        assert!(
            report
                .not_written
                .iter()
                .any(|n| n.contains(id.as_str())
                    && n.contains("curved end with no cylinder tangent")),
            "{id}: {:?}",
            report.not_written
        );
    }
}
