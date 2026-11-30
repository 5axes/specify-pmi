//! A location to a curved end (#314) is written to the point where the part's bound touches the
//! cylinder (quiddity's `Support::tangent`), on the end's faces: it reads back with its value, its
//! faces, and a measurement of that value, not one to the cylinder's axis.
mod common;

use std::collections::BTreeSet;

use haecceity::{p21::Document, pmi};
use quiddity::dimensioning::{Kind, Required, Support};
use serde_json::{Value, json};
use specify_pmi::{api, part, rules, writer};

/// Analyse with defaults and save. Some general-row defaults refuse themselves on this base
/// ("choose X or none", another lane's); they are answered none: they are not curved-end rows.
fn save(loaded: &part::LoadedPart) -> (part::LoadedPart, Vec<String>) {
    save_with(loaded, json!({"part.material":"steel"}))
}

fn save_with(loaded: &part::LoadedPart, answers: Value) -> (part::LoadedPart, Vec<String>) {
    let analysis = api::analyse(loaded).unwrap();
    let mut answers = answers.as_object().unwrap().clone();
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
    let (bytes, report) = writer::write_bytes(loaded, &intent, None).unwrap();
    (
        part::load_bytes("back.step", bytes).unwrap(),
        report.not_written,
    )
}

/// Every written curved-end location: its nominal, after checking its value, its faces (the end's,
/// with the tangent face) and its measured length.
fn check_saved(back: &part::LoadedPart) -> Vec<f64> {
    let read = pmi::read(
        &Document::parse(back.bytes.to_vec()).unwrap(),
        std::slice::from_ref(&back.definition),
    )
    .unwrap();
    let p = &read.parts[0];
    let measured = haecceity::presentation::linear::measurements_for_part(&back.part, p);
    let mut ends = Vec::new();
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
        ends.push(r.nominal);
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
                Some(tangent) => {
                    assert!(faces.contains(&tangent.face), "{}", r.id);
                    assert_eq!(faces, planned.faces.iter().copied().collect(), "{}", r.id);
                }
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
    let (back, _) = save(&loaded);
    let ends = check_saved(&back);
    assert!(!ends.is_empty(), "GRM-02 must exercise a curved end");
    // Saved again, the file's own curved-end locations are neither lost nor repeated.
    assert_eq!(check_saved(&save(&back).0), ends);
}

fn corpus_ends(path: &str) -> Vec<f64> {
    let Some(corpus) = common::corpus_dir() else {
        return vec![];
    };
    let loaded = part::load(&corpus.join(path), None).unwrap();
    let (back, not_written) = save(&loaded);
    assert!(
        !not_written.iter().any(|n| n.contains("curved end")),
        "{path}: {not_written:?}"
    );
    check_saved(&back)
}

/// NIST CTC-02's x ends are drafted cylinders (axis ~3° off); quiddity's tangent is the face's
/// extreme point along the axis. Every location the plan measures from them (the 680 overall
/// length and the 75 from plane 146 on stage23 dd92ebcd; #314 also named rc.3's 375/185/230,
/// which this plan does not measure from a curved end) writes and reads back at it.
#[test]
fn ctc02_drafted_curved_ends_read_back_at_the_tangent_point() {
    let ends = corpus_ends("nist/nist_ctc_02_asme1_rc.stp");
    if common::corpus_dir().is_none() {
        return;
    }
    for value in [680., 75.] {
        assert!(
            ends.iter().any(|n| (n - value).abs() < 1e-6),
            "{value} not among {ends:?}"
        );
    }
}

/// NIST CTC-03's curved ends, one a 45° cylinder whose tangent point is a face corner.
#[test]
fn ctc03_curved_ends_read_back_at_the_tangent_point() {
    let ends = corpus_ends("nist/nist_ctc_03_asme1_rc.stp");
    assert!(common::corpus_dir().is_none() || !ends.is_empty());
}

/// NIST CTC-04's bound at 130.604 is reached only by inclined faces: quiddity gives its curved
/// end no tangent, so a location to it could only read as one to an axis. It is reported not
/// written, with its reason, and offered as no question (no answer could write it), rather than
/// dropped silently.
#[test]
fn ctc04_a_curved_end_without_a_tangent_is_reported_not_written() {
    let Some(corpus) = common::corpus_dir() else {
        return;
    };
    let loaded = part::load(&corpus.join("nist/nist_ctc_04_asme1_rd.stp"), None).unwrap();
    let analysis = api::analyse(&loaded).unwrap();
    let general = json!({"part.material":"steel","part.general_tolerance":"ISO 2768-m"});
    let (_, not_written) = save_with(&loaded, general.clone());
    let reported: Vec<&String> = not_written
        .iter()
        .filter(|n| n.contains("curved end no cylinder touches"))
        .collect();
    assert!(
        reported.iter().any(|n| n.contains("130.604")),
        "{not_written:?}"
    );
    let questions = api::questions(&analysis, general.as_object().unwrap()).unwrap();
    assert!(
        !questions
            .iter()
            .any(|q| format!("{:?} {:?}", q.prompt, q.options).contains("130.604")),
        "a tangent-less curved end is not asked"
    );
}
