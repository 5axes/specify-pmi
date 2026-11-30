//! #75: the shared planner is the selection authority; STEP keeps its complete quantities.

use haecceity::{p21::Document, pmi};
use quiddity::dimensioning::{Input, PatternRole, Required, Tolerance};
use serde_json::{Value, json};
use specify_pmi::{api, characteristics, part, rules, writer};
use std::{collections::BTreeSet, path::Path};

fn plate() -> part::LoadedPart {
    part::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/parts/plate.step"),
        None,
    )
    .unwrap()
}
fn required(i: &rules::Intent) -> Vec<Required> {
    let mut rs: Vec<Required> = i
        .requirements
        .iter()
        .chain(&i.general)
        .filter_map(|r| r.get("planner"))
        .map(|p| serde_json::from_value(p["required"].clone()).unwrap())
        .collect();
    rs.sort_by(|a, b| a.id.cmp(&b.id));
    rs
}
fn model(p: &part::LoadedPart) -> pmi::PmiRead {
    pmi::read(
        &Document::parse(p.bytes.to_vec()).unwrap(),
        std::slice::from_ref(&p.definition),
    )
    .unwrap()
}
#[test]
fn plate_writes_every_required_quantity_and_basics_use_the_pattern_origin() {
    let p = plate();
    let a = api::analyse(&p).unwrap();
    let given = json!({"part.material":"steel"});
    let i = rules::apply_with_defaults(&a, given.as_object().unwrap(), true).unwrap();
    let rs = required(&i);
    // Eleven raw quantities, minus the tapping drill carried by the thread,
    // plus two General offsets that cannot merge with Basic origins.
    assert_eq!(rs.len(), 12);
    let mut input: Input = serde_json::from_value(a["dimensioning"].clone()).unwrap();
    input.datums = i
        .datums
        .iter()
        .map(|d| {
            quiddity::dimensioning::Datum::new(
                d["letter"].as_str().unwrap().into(),
                serde_json::from_value(d["faces"].clone()).unwrap(),
            )
        })
        .collect();
    assert_eq!(quiddity::dimensioning::plan(&input).0.len(), 11);
    input.specified = rs
        .iter()
        .filter(|r| r.id.starts_with("specified:"))
        .cloned()
        .collect();
    // The position answers are location contracts: their holes are located Basic from the
    // frame's datum planes, before consolidation, so the pattern's answered Y origin remains
    // an authority even when it coincides with the M5's origin.
    let planes: Vec<String> = i
        .datums
        .iter()
        .filter(|d| {
            let faces: Vec<usize> = serde_json::from_value(d["faces"].clone()).unwrap();
            input
                .planes
                .iter()
                .any(|p| faces.iter().all(|f| p.support.faces.contains(f)))
        })
        .map(|d| d["letter"].as_str().unwrap().to_owned())
        .collect();
    let mut contracts: Vec<quiddity::dimensioning::Contract> = vec![];
    for h in &input.holes {
        let Some(r) = i.requirements.iter().find(|r| {
            r["kind"] == "position"
                && r["faces"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|f| h.support.faces.contains(&(f.as_u64().unwrap() as usize)))
        }) else {
            continue;
        };
        let mut datums: Vec<String> = r["datums"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d.as_str().unwrap().to_owned())
            .filter(|d| planes.contains(d))
            .collect();
        datums.sort();
        match contracts.iter_mut().find(|c| c.datums == datums) {
            Some(c) => c.members.push(h.support.feature.clone()),
            None => contracts.push(quiddity::dimensioning::Contract::new(
                vec![h.support.feature.clone()],
                Tolerance::Basic,
                datums,
            )),
        }
    }
    assert!(!contracts.is_empty());
    input.contracts = contracts;
    let mut planned = quiddity::dimensioning::plan(&input).0;
    // M5's thread manufacturing attribute already states the 4.2 tapping drill.
    planned.retain(|r| r.id != "dim:hole:12/bore.diameter");
    assert_eq!(planned, rs);
    let centres: Vec<_> = rs
        .iter()
        .filter(|r| r.tolerance == Tolerance::Basic && r.pattern == Some(PatternRole::Centre))
        .collect();
    assert!(centres.iter().any(|r| (r.nominal - 50.).abs() < 1e-6));
    // The shared 30 also covers the pattern centre; every pitch is basic for the FCF.
    assert!(rs.iter().any(|r| (r.nominal - 30.).abs() < 1e-6
        && r.tolerance == Tolerance::Basic
        && r.covers.len() >= 6));
    let pitches: Vec<_> = rs
        .iter()
        .filter(|r| matches!(r.pattern, Some(PatternRole::Pitch { .. })))
        .collect();
    assert_eq!(pitches.len(), 2);
    assert!(pitches.iter().all(|r| r.tolerance == Tolerance::Basic));
    let (bytes, _) = writer::write_bytes(&p, &i, Some(given.as_object().unwrap())).unwrap();
    let written = part::load_bytes("planned.step", bytes).unwrap();
    let read = model(&written);
    assert_eq!(read.parts[0].dimensions.len(), rs.len());
    assert!(read.parts[0].dimensions.iter().any(|d| {
        if d.tolerance != pmi::DimTolerance::Basic { return false; }
        let pmi::DimensionKind::Location {to,..} = &d.kind else { return false; };
        let pmi::Feature::Group {kind:pmi::GroupKind::MultipleElements,members} = &read.parts[0].features[to.0] else { return false; };
        members.iter().any(|m| matches!(&read.parts[0].features[m.0],
            pmi::Feature::Group {kind:pmi::GroupKind::PatternOfFeatures,members} if members.len()==6))
    }), "the shared Basic origin must reach the pattern's semantic aspect");
    let mut stored: Vec<Required> = read.parts[0]
        .attributes
        .iter()
        .filter(|a| a.name == "specify dimension plan")
        .map(|a| match &a.items[0].1 {
            pmi::AttributeValue::Text(s) => serde_json::from_value(
                serde_json::from_str::<Value>(s).unwrap()["required"].clone(),
            )
            .unwrap(),
            _ => panic!("typed requirement"),
        })
        .collect();
    stored.sort_by(|a, b| a.id.cmp(&b.id));
    // Persistent JSON text rounds frame noise to nine places for native/WASM parity.
    // Requirement identities, grouping and tolerance classes remain exact.
    let mut expected = serde_json::to_value(&rs).unwrap();
    fn canonical(v: &mut Value) {
        match v {
            Value::Number(n) if n.is_f64() => {
                *v = json!((n.as_f64().unwrap() * 1e9).round() / 1e9 + 0.0);
            }
            Value::Array(a) => a.iter_mut().for_each(canonical),
            Value::Object(m) => m.values_mut().for_each(canonical),
            _ => {}
        }
    }
    canonical(&mut expected);
    assert_eq!(serde_json::to_value(stored).unwrap(), expected);
    assert!(read.parts[0].features.iter().any(|f| matches!(
        f,
        pmi::Feature::Group {
            kind: pmi::GroupKind::PatternOfFeatures,
            ..
        }
    )));
    assert_eq!(characteristics::read(&written).unwrap().len(), 19);
}

#[test]
fn an_existing_written_plate_retires_member_numbers_and_never_reuses_them() {
    let old = part::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/planner75/plate-v028.step.gz"),
        None,
    )
    .unwrap();
    let before = characteristics::read(&old).unwrap();
    assert_eq!(before.len(), 28);
    assert_eq!(before.iter().filter(|c| c.kind == "dimension").count(), 21);
    let no_edits = common::apply_edits(&old, json!({}));
    assert!(no_edits.unchanged);
    assert_eq!(
        no_edits.bytes,
        old.bytes.as_slice(),
        "new planner rules cannot change the file"
    );
    let remove: Vec<_> = (6..=11).chain(21..=26).map(|n| format!("#{n}")).collect();
    let applied = common::apply_edits(
        &old,
        json!({
            "items": {"remove": remove},
            "fill": {
                "extra.x": {"kind":"distance","faces":[6],"reference":[3],"value":"±0.1"},
                "extra.y": {"kind":"distance","faces":[6],"reference":[5],"value":"±0.1"},
                "extra.other": {"kind":"distance","faces":[10],"reference":[3],"value":"±0.1"}
            }
        }),
    );
    assert_eq!(applied.retired, (6..=11).chain(21..=26).collect::<Vec<_>>());
    assert!(applied.report.warnings.contains(
        &"retired characteristic numbers: 6, 7, 8, 9, 10, 11, 21, 22, 23, 24, 25, 26".into()
    ));
    let new = part::load_bytes("planned.step", applied.bytes).unwrap();
    let after = characteristics::read(&new).unwrap();
    assert_eq!(after.len(), 19);
    let max = before.iter().map(|c| c.number).max().unwrap();
    for prior in &before {
        if let Some(now) = after.iter().find(|c| {
            c.kind == prior.kind
                && c.r#type == prior.r#type
                && c.faces == prior.faces
                && c.reference == prior.reference
        }) {
            assert_eq!(now.number, prior.number, "unchanged {prior:?}");
        }
    }
    let old_numbers: BTreeSet<_> = before.iter().map(|c| c.number).collect();
    let new_numbers: BTreeSet<_> = after.iter().map(|c| c.number).collect();
    let retired: BTreeSet<_> = old_numbers.difference(&new_numbers).copied().collect();
    assert_eq!(retired, (6..=11).chain(21..=26).collect());
    assert_eq!(
        new_numbers
            .difference(&old_numbers)
            .copied()
            .collect::<BTreeSet<_>>(),
        (29..=31).collect()
    );
    assert_eq!(
        after
            .iter()
            .find(|c| c.faces == [4] && c.reference == [2])
            .unwrap()
            .number,
        5,
        "the reversed 10 mm extent keeps its number"
    );
    assert!(
        after
            .iter()
            .filter(|c| !old_numbers.contains(&c.number))
            .all(|c| c.number > max)
    );
    assert_eq!(new_numbers.len(), after.len());
    let again = common::apply_edits(&new, json!({}));
    assert!(again.unchanged);
    assert_eq!(again.bytes, new.bytes.as_slice(), "unchanged resume bytes");
    let added = part::load_bytes(
        "added.step",
        common::apply_edits(
            &new,
            json!({
                "fill": {"extra.new":{"kind":"flatness","faces":[5],"value":"0.02"}}
            }),
        )
        .bytes,
    )
    .unwrap();
    let numbers = characteristics::read(&added).unwrap();
    assert!(numbers.iter().all(|c| !retired.contains(&c.number)));
    assert!(
        numbers
            .iter()
            .any(|c| c.number > new_numbers.iter().copied().max().unwrap())
    );
    eprintln!("retired plate numbers: {retired:?}");
}

#[test]
fn reference_flag_is_written_as_a_standard_auxiliary_dimension() {
    let p = plate();
    let a = api::analyse(&p).unwrap();
    // Approve the offered rows along with the general tolerance. The auxiliary flag
    // must survive the write on a location whose approval came from the table.
    let given = json!({"part.general_tolerance":"ISO 2768-m"});
    let given = rules::with_all_defaults(&a, given.as_object().unwrap()).unwrap();
    let mut i = api::preview(&a, &given).unwrap();
    let offered = a["table"]["rows"].as_array().unwrap();
    let r = i
        .general
        .iter_mut()
        .find(|r| {
            r["kind"] == "location"
                && offered
                    .iter()
                    .any(|row| row["id"] == r["question"] && row["state"] == "gap")
        })
        .expect("an approved location offered by its own row");
    r["planner"]["required"]["reference"] = json!(["determining-plane-path"]);
    r["planner"]["required"]["tolerance"] = json!("untoleranced");
    let (bytes, _) = writer::write_bytes(&p, &i, Some(&given)).unwrap();
    let p = part::load_bytes("reference.step", bytes).unwrap();
    let read = model(&p);
    assert_eq!(
        read.parts[0]
            .dimensions
            .iter()
            .filter(|d| d.modifiers.contains(&pmi::DimensionModifier::Reference))
            .count(),
        1
    );
}

#[test]
fn stored_dimensions_enter_the_planner_and_are_kept_once_in_add_mode() {
    let p = plate();
    let mut i = rules::Intent::new(json!(p.binding));
    i.requirements.push(json!({"kind":"size","faces":[9],"feature":"holes:9","nominal":8.,"upper":0.02,"lower":-0.02}).as_object().unwrap().clone());
    let (bytes, _) = writer::write_bytes(&p, &i, None).unwrap();
    let imported = part::load_bytes("imported.step", bytes).unwrap();
    let a = api::analyse(&imported).unwrap();
    assert_eq!(a["dimensioning_stated"].as_array().unwrap().len(), 1);
    let given = json!({"part.material":"steel"});
    let i = rules::apply_with_defaults(&a, given.as_object().unwrap(), true).unwrap();
    let rs = required(&i);
    // The stored size is the planner's authority: no fresh proposal on the hole, and it
    // stays the file's own dimension rather than an intent requirement beside it.
    assert!(!rs.iter().any(|r| r.id.starts_with("stored:")));
    assert!(!rs.iter().any(|r| r.id == "dim:hole:9/bore.diameter"));
    let (bytes, _) = writer::write_bytes(&imported, &i, None).unwrap();
    let written = part::load_bytes("added.step", bytes).unwrap();
    let read = model(&written);
    assert_eq!(
        read.parts[0]
            .dimensions
            .iter()
            .filter(|d| d.nominal.as_ref().is_some_and(
                |v| matches!(&v.quantity,pmi::Quantity::Length(l) if common::near(l.value.to_f64(), 8.))
            ))
            .count(),
        1
    );
}

#[test]
fn inch_parts_do_not_acquire_synthetic_location_supports() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/nist/nist_ctc_05_asme1_ap242.stp.gz");
    let p = part::load(&path, Some(0)).unwrap();
    let given = json!({"part.general_tolerance":"ISO 2768-m"});
    let i = api::preview(&api::analyse(&p).unwrap(), given.as_object().unwrap()).unwrap();
    let (bytes, _) = writer::write_bytes(&p, &i, None).unwrap();
    let p = part::File::of_bytes(Path::new("inch.step"), bytes)
        .unwrap()
        .load(Some(0))
        .unwrap();
    let read = model(&p);
    let points: Vec<_> = read.parts[0]
        .geometry
        .iter()
        .filter(|g| {
            g.item.leaves.iter().any(|(name, attrs)| {
                name == "CARTESIAN_POINT"
                    && attrs.first()
                        == Some(&pmi::GeometryValue::Text(writer::PMI_PROVENANCE.into()))
            })
        })
        .collect();
    assert!(points.is_empty(), "location supports must name real faces");
}

#[test]
fn stored_pattern_origin_is_a_specified_authority_not_a_second_origin() {
    let p = plate();
    let mut i = rules::Intent::new(json!(p.binding));
    i.requirements.push(json!({"kind":"location", "faces":[6,7,8,10,11,13], "reference":[0], "distance":50., "upper":0.03, "lower":-0.03}).as_object().unwrap().clone());
    let (bytes, _) = writer::write_bytes(&p, &i, None).unwrap();
    let imported = part::load_bytes("origin.step", bytes).unwrap();
    let a = api::analyse(&imported).unwrap();
    let given = json!({"part.general_tolerance":"ISO 2768-m"});
    let i = api::preview(&a, given.as_object().unwrap()).unwrap();
    let rs = required(&i);
    // The stored origin is the planner's authority, kept in the file and not repeated in
    // the intent: no proposal locates the pattern from the same plane again.
    assert!(!rs.iter().any(|r| r.id.starts_with("stored:")));
    assert!(!rs.iter().any(|r| matches!(&r.kind,
        quiddity::dimensioning::Kind::Location { from, to, .. }
            if to.feature.starts_with("pattern[") && from.faces == [0])));
    let (bytes, _) = writer::write_bytes(&imported, &i, None).unwrap();
    let written = part::load_bytes("origin-added.step", bytes).unwrap();
    let read = model(&written);
    assert_eq!(
        read.parts[0].dimensions.len(),
        rs.len() + 1,
        "stored origin is already present exactly once"
    );
}

/// An old intent: the rows a saved project kept from before planner metadata existed.
fn without_planner(mut i: rules::Intent) -> rules::Intent {
    for row in i.requirements.iter_mut().chain(i.general.iter_mut()) {
        row.shift_remove("planner");
    }
    i
}

/// Paul's rule: an analysis from before the planner is read again, never trusted. Without the
/// STEP at hand, applying it is refused, saying to analyse again, whatever the tolerance.
#[test]
fn an_analysis_from_before_the_planner_is_refused_and_read_again() {
    let p = plate();
    let a = api::analyse(&p).unwrap();
    let mut old = a.clone();
    old.as_object_mut().unwrap().shift_remove("dimensioning");
    let given = json!({"part.general_tolerance":"ISO 2768-m"});
    let refused = api::preview(&old, given.as_object().unwrap()).unwrap_err();
    assert!(
        refused.to_string().contains(rules::STALE_ANALYSIS),
        "{refused}"
    );
    // Without a general tolerance too: its datums and called-out distances need the planes it
    // lacks, so it is refused rather than degraded silently.
    let refused = api::preview(&old, &serde_json::Map::new()).unwrap_err();
    assert!(
        refused.to_string().contains(rules::STALE_ANALYSIS),
        "{refused}"
    );
    // Read again, the part's plan is there.
    let all = rules::with_all_defaults(&a, given.as_object().unwrap()).unwrap();
    assert!(!required(&api::preview(&a, &all).unwrap()).is_empty());
}

/// P9 / D1 at the writer boundary: an old intent (no planner rows) with every suggestion
/// approved is upgraded to the current plan; with only the note, nothing is added.
#[test]
fn an_old_intent_is_upgraded_at_the_writer_boundary() {
    let p = plate();
    let a = api::analyse(&p).unwrap();
    let given = json!({"part.general_tolerance":"ISO 2768-m"});
    let i = without_planner(api::preview(&a, given.as_object().unwrap()).unwrap());
    let (bytes, _) = writer::write_bytes(&p, &i, None).unwrap();
    let written = part::load_bytes("old-general.step", bytes).unwrap();
    assert!(model(&written).parts[0].dimensions.is_empty());
    let all = rules::with_all_defaults(&a, given.as_object().unwrap()).unwrap();
    let current = api::preview(&a, &all).unwrap();
    let expected = required(&current).len();
    assert!(expected > 0);
    let i = without_planner(current);
    let (bytes, _) = writer::write_bytes(&p, &i, None).unwrap();
    let read = model(&part::load_bytes("old-general.step", bytes).unwrap());
    assert_eq!(read.parts[0].dimensions.len(), expected);
    assert_eq!(
        read.parts[0]
            .attributes
            .iter()
            .filter(|a| a.name == "specify dimension plan")
            .count(),
        expected
    );
}

/// P9 / D1 at the writer boundary: an old intent that approves one hole's size is upgraded to
/// that hole's dimensions only, never the planner's whole general set.
#[test]
fn an_old_intent_is_upgraded_only_where_it_approves_general_dimensions() {
    let p = plate();
    let a = api::analyse(&p).unwrap();
    let given = json!({"part.general_tolerance":"ISO 2768-m", "hole.function:holes:9":"general"});
    let mut i = without_planner(api::preview(&a, given.as_object().unwrap()).unwrap());
    i.general.retain(|r| r["faces"] == json!([9]));
    assert!(!i.general.is_empty());
    let (bytes, _) = writer::write_bytes(&p, &i, None).unwrap();
    let written = part::load_bytes("old-hole.step", bytes).unwrap();
    // The file's whole PMI (ADR P11), the general tolerance's dimensions included.
    let existing = api::analyse(&written).unwrap()["existing"].clone();
    let dimensions: Vec<&Value> = existing
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "dimension")
        .collect();
    assert_eq!(dimensions.len(), model(&written).parts[0].dimensions.len());
    assert!(!dimensions.is_empty());
    for d in dimensions {
        assert_eq!(d["faces"], json!([9]), "{d}");
        assert!(d.get("faces2").is_none_or(|f| f == &json!([9])), "{d}");
    }
}

#[test]
fn old_plan_upgrades_cannot_approve_other_lengths_sharing_a_holes_reference() {
    let p = plate();
    let a = api::analyse(&p).unwrap();
    let given = json!({"part.material": "steel"});
    let mut answers = rules::with_all_defaults(&a, given.as_object().unwrap()).unwrap();
    answers.retain(|id, _| !id.starts_with("length:planes:") && !id.starts_with("location:holes:"));
    // Standalone lengths and hole locations need approval before CLI write. A partial save of
    // an old intent (no planner rows) exercises the upgrade with those approvals absent.
    let open: Vec<String> = api::review(&a, &answers).unwrap()["open"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    // The plan's own lengths and both hole locations stay open (recorded on quiddity 8979d52a).
    assert_eq!(
        open,
        [
            "location:holes:0-9",
            "length:planes:0-5",
            "location:holes:1-9",
            "length:planes:1-3",
            "length:planes:2-4",
        ]
    );
    let lengths: Vec<&String> = open
        .iter()
        .filter(|id| id.starts_with("length:planes:"))
        .collect();
    let intent = without_planner(api::preview(&a, &answers).unwrap());
    let (bytes, _) = writer::write_bytes(&p, &intent, Some(&answers)).unwrap();
    let analysed = api::analyse(&part::load_bytes("old-plate.step", bytes).unwrap()).unwrap();
    for id in lengths {
        let row = analysed["table"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == *id)
            .unwrap_or_else(|| panic!("missing {id}"));
        assert_eq!(row["state"], "gap", "{id}");
    }
    assert!(
        analysed["existing"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["type"] == "Position")
    );
}

mod common;

use common::depths::{checked_depth_ends, faces};

#[test]
fn answered_h11_bores_keep_their_fit_and_basic_locations() {
    let Some(corpus) = common::corpus_dir() else {
        return;
    };
    let p = part::load(&corpus.join("mfcadpp/10224.step"), None).unwrap();
    let a = api::analyse(&p).unwrap();
    let mut given = json!({"part.material":"steel"})
        .as_object()
        .unwrap()
        .clone();
    // This test specifies clearance fits explicitly. An exact tap drill now
    // defaults to a thread, so accepting defaults would test a different intent.
    for q in rules::questions(&a, &given).unwrap() {
        if q.id.starts_with("hole.function:")
            && let Some(clearance) = q.options.iter().find(|v| v.starts_with("clearance"))
        {
            given.insert(q.id, json!(clearance));
        }
    }
    let i = rules::apply_with_defaults(&a, &given, true).unwrap();
    let sizes: Vec<_> = i
        .requirements
        .iter()
        .filter(|r| r.get("fit") == Some(&json!("H11")))
        .collect();
    assert_eq!(sizes.len(), 3);
    // The 3.52 blind depth ends at face 24's unrounded 3.5204636 floor.
    // It must not also become a baseline part length from datum A.
    assert!(
        !i.general
            .iter()
            .any(|r| r["kind"] == "location" && r["faces"] == json!([24]))
    );
    assert!(
        sizes
            .iter()
            .all(|r| r["faces"].as_array().is_some_and(|f| !f.is_empty()))
    );
    assert_eq!(
        i.requirements
            .iter()
            .filter(|r| r.get("basic") == Some(&json!(true)))
            .count(),
        6
    );
    assert!(!required(&i).iter().any(|r| r.tolerance == Tolerance::General
        && matches!(&r.kind, quiddity::dimensioning::Kind::Location { to,.. } if to.feature.starts_with("hole:"))));
    assert!(!required(&i).iter().any(|r| r.tolerance == Tolerance::General
        && matches!(&r.kind, quiddity::dimensioning::Kind::Size { role,.. } if role == "bore.diameter")));
}

#[test]
fn an_unknown_bottom_is_reported_without_inventing_a_blind_depth() {
    let Some(corpus) = common::corpus_dir() else {
        return;
    };
    let p = part::load(&corpus.join("gramel/string_post.step"), None).unwrap();
    let a = api::analyse(&p).unwrap();
    let given = json!({"part.material":"steel"});
    let i = rules::apply_with_defaults(&a, given.as_object().unwrap(), true).unwrap();
    assert!(!required(&i).iter().any(|r| r.id == "dim:hole:5/bore.depth"));
    // quiddity 0.7.0-rc.3 plans no bore.depth for an unknown bottom (it conveys the extent),
    // so there is no planned depth for Specify to refuse; nothing 5.4 is written.
    let (bytes, _) = writer::write_bytes(&p, &i, None).unwrap();
    let back = part::load_bytes("unknown.step", bytes).unwrap();
    assert!(!model(&back).parts[0].dimensions.iter().any(|d|
        matches!(d.nominal.as_ref().map(|v| &v.quantity),Some(pmi::Quantity::Length(n)) if common::near(n.value.to_f64(), 5.4))));
}

#[test]
fn add_mode_references_never_depend_on_unwritten_legacy_baselines() {
    let Some(corpus) = common::corpus_dir() else {
        return;
    };
    let p = part::load(&corpus.join("cadgenbench/flanged_spool_132.step"), None).unwrap();
    let mut foreign = rules::Intent::new(json!(p.binding));
    foreign.requirements.push(
        json!({"kind":"flatness","faces":[3],"tolerance":0.01})
            .as_object()
            .unwrap()
            .clone(),
    );
    let (bytes, _) = writer::write_bytes(&p, &foreign, None).unwrap();
    let p = part::load_bytes("foreign.step", bytes).unwrap();
    let given = json!({"part.material":"steel"});
    let i =
        rules::apply_with_defaults(&api::analyse(&p).unwrap(), given.as_object().unwrap(), true)
            .unwrap();
    let (bytes, _) = writer::write_bytes(&p, &i, None).unwrap();
    let back = part::load_bytes("added.step", bytes).unwrap();
    let read = model(&back);
    let depths: Vec<_> = read.parts[0].dimensions.iter().filter(|d|
        matches!(d.kind,pmi::DimensionKind::Location {kind:pmi::LocationKind::LinearDistance,..})
        && matches!(d.nominal.as_ref().map(|v| &v.quantity),Some(pmi::Quantity::Length(n)) if common::near(n.value.to_f64(), 10.))).collect();
    assert_eq!(depths.len(), 1);
    assert!(
        !depths[0]
            .modifiers
            .contains(&pmi::DimensionModifier::Reference)
    );
}

#[test]
fn coincident_basics_on_unpatterned_holes_share_a_real_feature_group() {
    let Some(corpus) = common::corpus_dir() else {
        return;
    };
    let p = part::load(&corpus.join("gramel/string_post.step"), None).unwrap();
    // The frozen answered intent states 1.2 from face 11 to both hole axes.
    // This is a coincident span, not a hole pattern or an invented envelope.
    let captured = common::case("corpus/gramel/string_post")
        .artifact("apply")
        .unwrap();
    let i = rules::Intent::from_dict(&captured).unwrap();
    let (bytes, _) = writer::write_bytes(&p, &i, None).unwrap();
    let back = part::load_bytes("coincident.step", bytes).unwrap();
    let read = model(&back);
    let basics: Vec<_> = read.parts[0].dimensions.iter().filter(|d|
        d.tolerance == pmi::DimTolerance::Basic
        && matches!(d.nominal.as_ref().map(|v| &v.quantity),Some(pmi::Quantity::Length(n)) if common::near(n.value.to_f64(), 1.2))).collect();
    assert_eq!(basics.len(), 1);
    let pmi::DimensionKind::Location { to, .. } = &basics[0].kind else {
        panic!("basic location")
    };
    let pmi::Feature::Group {
        kind: pmi::GroupKind::MultipleElements,
        members,
    } = &read.parts[0].features[to.0]
    else {
        panic!("both hole axes must carry the shared basic")
    };
    let faces: BTreeSet<_> = members
        .iter()
        .flat_map(|m| match &read.parts[0].features[m.0] {
            pmi::Feature::Items(items) => items
                .iter()
                .filter_map(|a| match a {
                    pmi::Anchor::Face(f) => Some(f.0),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            _ => panic!("individual hole support"),
        })
        .collect();
    assert_eq!(faces, BTreeSet::from([5, 17]));
}

#[test]
fn a_position_frames_bolt_circle_is_basic_even_without_cartesian_basics() {
    let Some(corpus) = common::corpus_dir() else {
        return;
    };
    let p = part::load(&corpus.join("cadgenbench/flanged_spool_132.step"), None).unwrap();
    let a = api::analyse(&p).unwrap();
    let given = json!({"part.material":"steel"});
    let i = rules::apply_with_defaults(&a, given.as_object().unwrap(), true).unwrap();
    let rs = required(&i);
    let circles: Vec<_> = rs
        .iter()
        .filter(|r| {
            matches!(&r.kind,
        quiddity::dimensioning::Kind::Size {role,..} if role=="bolt_circle.diameter")
        })
        .collect();
    assert_eq!(circles.len(), 3);
    assert!(
        circles
            .iter()
            .any(|r| common::near(r.nominal, 90.) && r.tolerance == Tolerance::Basic)
    );
    assert_eq!(
        circles
            .iter()
            .filter(|r| r.tolerance == Tolerance::General)
            .count(),
        2
    );
    let (bytes, _) = writer::write_bytes(&p, &i, None).unwrap();
    let p = part::load_bytes("basic-circle.step", bytes).unwrap();
    let read = model(&p);
    assert_eq!(
        read.parts[0]
            .dimensions
            .iter()
            .filter(|d| d.tolerance == pmi::DimTolerance::Basic
                && d.nominal.as_ref().is_some_and(
                    |n| matches!(&n.quantity,pmi::Quantity::Length(l) if common::near(l.value.to_f64(), 90.))
                ))
            .count(),
        1
    );
}

#[test]
fn blind_hole_diameters_and_axis_locations_stay_on_bores_but_depth_uses_planes() {
    // CTC-05 exercises the supported depth/location writer path from the
    // independent oracle intent, including the writer's legacy-input upgrade.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let nist = part::load(&root.join("nist/nist_ctc_05_asme1_ap242.stp.gz"), None).unwrap();
    let file = std::fs::File::open(root.join("oracle/nist/nist_ctc_05_asme1_ap242/apply.json.gz"))
        .unwrap();
    let captured: Value = serde_json::from_reader(flate2::read::GzDecoder::new(file)).unwrap();
    let intent = rules::Intent::from_dict(&captured).unwrap();
    let back = part::load_bytes(
        "nist.step",
        writer::write_bytes(&nist, &intent, None).unwrap().0,
    )
    .unwrap();
    // The existing-PMI interview deliberately omits owned General dimensions;
    // inspect the actual semantic dimension arena instead.
    let read = model(&back);
    let pmi = &read.parts[0];
    fn faces(p: &pmi::PartPmi, id: pmi::FeatureId) -> Vec<usize> {
        match &p.features[id.0] {
            pmi::Feature::Items(items) => items
                .iter()
                .filter_map(|a| match a {
                    pmi::Anchor::Face(f) => Some(f.0),
                    _ => None,
                })
                .collect(),
            pmi::Feature::Group { members, .. } => {
                members.iter().flat_map(|id| faces(p, *id)).collect()
            }
            pmi::Feature::Derived { from, .. } => {
                from.iter().flat_map(|id| faces(p, *id)).collect()
            }
            _ => panic!("unrecognised variant"),
        }
    }
    let mut depth = 0;
    let mut location = 0;
    // quiddity 0.7.0-rc.3 measures the 254 bore's depth from the surface it opens on: 101.6,
    // not 92.08.
    for d in &pmi.dimensions {
        if d.tolerance == pmi::DimTolerance::None
            && matches!(d.nominal.as_ref().map(|n| &n.quantity),
                Some(pmi::Quantity::Length(length)) if (length.mm() - 101.6).abs() < 1e-8)
        {
            let pmi::DimensionKind::Location {
                from,
                to,
                kind: pmi::LocationKind::LinearDistance,
                ..
            } = d.kind
            else {
                panic!("blind depth must be a straight location: {d:?}");
            };
            assert_eq!(faces(pmi, to), [38]);
            for f in faces(pmi, from).into_iter().chain(faces(pmi, to)) {
                assert!(matches!(
                    back.part.faces[f].surface,
                    haecceity::geom::Surface::Plane { .. }
                ));
            }
            depth += 1;
            continue;
        }
        let id = match d.kind {
            pmi::DimensionKind::Size { feature, .. } => feature,
            pmi::DimensionKind::Location { to, .. } => to,
            _ => panic!("unrecognised variant"),
        };
        let support = faces(pmi, id);
        if !support.contains(&37) {
            continue;
        }
        // A location can target a consolidated group of holes. Each member is
        // bore-only; the group may legitimately contain other bore cylinders.
        assert!(!support.contains(&38), "{d:?}");
        assert!(
            support.iter().all(|f| matches!(
                back.part.faces[*f].surface,
                haecceity::geom::Surface::Cylinder { .. }
            )),
            "{d:?}"
        );
        if d.tolerance != pmi::DimTolerance::None {
            continue;
        }
        match d.kind {
            pmi::DimensionKind::Size { .. } => {
                assert_eq!(support, [37]);
                let pmi::Quantity::Length(length) = &d.nominal.as_ref().unwrap().quantity else {
                    panic!("length")
                };
                assert!(
                    (length.mm() - 101.6).abs() >= 1e-8,
                    "depth must not be a dimensional size"
                );
            }
            pmi::DimensionKind::Location { .. } => {
                assert_eq!(support, [37, 51, 53, 54, 56], "{d:?}");
                location += 1
            }
            _ => panic!("unrecognised variant"),
        }
    }
    assert_eq!(depth, 1);
    // D8: the bore (faces 37/38) is datum B, the origin of x and y (datum A is a bore too), so
    // the file states its location there; but the planner's one location from face 9 also
    // locates holes 51/53 and 54/56, which nothing else locates in x, so it is written (once).
    assert_eq!(location, 1);
}

#[test]
fn ctc02_keeps_one_depth_on_the_counterbore_step_span() {
    let Some(corpus) = common::corpus_dir() else {
        return;
    };
    let loaded = part::load(&corpus.join("nist/nist_ctc_02_asme1_rc.stp"), None).unwrap();
    let analysis = api::analyse(&loaded).unwrap();
    let given = json!({"part.material":"steel"});
    let intent = rules::apply_with_defaults(&analysis, given.as_object().unwrap(), true).unwrap();
    let (bytes, _) = writer::write_bytes(&loaded, &intent, None).unwrap();
    let read = model(&part::load_bytes("ctc02.step", bytes).unwrap());
    let pmi = &read.parts[0];
    let pair = [BTreeSet::from([132]), BTreeSet::from([134])];
    let spans: Vec<_> = pmi
        .dimensions
        .iter()
        .enumerate()
        .filter(|(_, dimension)| {
            let pmi::DimensionKind::Location {
                from,
                to,
                kind: pmi::LocationKind::LinearDistance,
                ..
            } = dimension.kind
            else {
                return false;
            };
            let mut ends = [faces(pmi, from), faces(pmi, to)];
            ends.sort();
            ends == pair
        })
        .collect();
    assert_eq!(
        spans.len(),
        1,
        "CTC-02: write one span between faces 132 and 134"
    );
    let (index, dimension) = spans[0];
    assert!(
        matches!(&dimension.nominal.as_ref().unwrap().quantity,pmi::Quantity::Length(n) if common::near(n.mm(), 8.))
    );
    let plan = pmi
        .attributes
        .iter()
        .find(|a| {
            a.name == "specify dimension plan"
                && matches!(&a.on, Some(pmi::NoteOwner::Dimension(id)) if id.0 == index)
        })
        .unwrap();
    let pmi::AttributeValue::Text(text) = &plan.items[0].1 else {
        panic!("missing counterbore depth plan");
    };
    let value: Value = serde_json::from_str(text).unwrap();
    let required: Required = serde_json::from_value(value["required"].clone()).unwrap();
    assert!(
        matches!(required.kind,quiddity::dimensioning::Kind::Size {role,..} if role == "counterbore.depth")
    );
}

#[test]
fn ctc04_depths_have_measurable_endpoints_and_do_not_repeat_a_legacy_span() {
    let Some(corpus) = common::corpus_dir() else {
        return;
    };
    let path = corpus.join("nist/nist_ctc_04_asme1_rd.stp");
    let loaded = part::load(&path, None).unwrap();
    let analysis = api::analyse(&loaded).unwrap();
    let input: Input = serde_json::from_value(analysis["dimensioning"].clone()).unwrap();
    let given = json!({"part.material":"steel"});
    let intent = rules::apply_with_defaults(&analysis, given.as_object().unwrap(), true).unwrap();
    let (bytes, _) = writer::write_bytes(&loaded, &intent, None).unwrap();
    let back = part::load_bytes("ctc04.step", bytes).unwrap();
    let read = model(&back);
    let p = &read.parts[0];
    let mut depths = 0;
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
        if !matches!(&r.kind,quiddity::dimensioning::Kind::Size {role,..} if role.ends_with(".depth"))
        {
            continue;
        }
        let Some(pmi::NoteOwner::Dimension(id)) = a.on else {
            panic!("dimension owner");
        };
        let pmi::DimensionKind::Location {
            from,
            to,
            kind: pmi::LocationKind::LinearDistance,
            ..
        } = p.dimensions[id.0].kind
        else {
            panic!("straight depth");
        };
        checked_depth_ends(
            p,
            &back.part,
            &input,
            from,
            to,
            &r,
            &path.display().to_string(),
        );
        depths += 1;
    }
    assert!(depths > 0);
    let pair = [BTreeSet::from([68, 73, 82, 87]), BTreeSet::from([393, 400])];
    let spans: Vec<_> = p
        .dimensions
        .iter()
        .filter(|d| match d.kind {
            pmi::DimensionKind::Location { from, to, .. } => {
                let mut actual = [faces(p, from), faces(p, to)];
                actual.sort();
                actual == pair
            }
            _ => false,
        })
        .collect();
    assert_eq!(
        spans.len(),
        1,
        "the new depth conveys the old General plane span"
    );
    assert!(
        matches!(&spans[0].nominal.as_ref().unwrap().quantity,pmi::Quantity::Length(n) if common::near(n.mm(), 20.))
    );
}

/// A position's basic dimensions are those that locate its holes. GRM-01's contracted plans
/// (each answered position with its datum planes) also state the shank's envelope from those
/// planes: the width 13.55 from flat A to the curved side, and the thickness 11 between the
/// flats. Those locate no hole, so they stay general dimensions, not basic ones of the positions.
#[test]
fn a_positions_basic_dimensions_locate_its_holes_not_the_envelope() {
    let shank = part::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/parts/GRM-01_shank.step.gz"),
        None,
    )
    .unwrap();
    let analysis = api::analyse(&shank).unwrap();
    let answers = json!({"part.material": "steel"})
        .as_object()
        .unwrap()
        .clone();
    let intent = rules::apply_with_defaults(&analysis, &answers, true).unwrap();
    // quiddity plans each answered position as a location contract (`contract:` claims).
    let answered: Vec<Required> = required(&intent)
        .into_iter()
        .filter(|r| r.id.starts_with("contract:"))
        .collect();
    let ids: Vec<&str> = answered.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "contract:dim:plane:0/to/hole:20.25/0",
            "contract:dim:plane:10/to/hole:7/2",
            "contract:dim:plane:8/to/hole:20.25/1",
        ]
    );
    assert!(answered.iter().all(|r| r.tolerance == Tolerance::Basic));
    for envelope in [
        "dim:plane:0/to/end:6.7.12.13:axis:0:max/0",
        "dim:plane:8/to/plane:15/1",
    ] {
        let r = required(&intent)
            .into_iter()
            .find(|r| r.id == envelope)
            .unwrap_or_else(|| panic!("{envelope} is planned"));
        assert_eq!(r.tolerance, Tolerance::General, "{envelope}");
    }
}

/// A location to a curved end measures to the part's bound, whatever holes also open on it
/// there: GRM-01's width from flat A to the shank's curved side (end:6.7.12.13, where the ⌀8 and
/// ⌀2.5 holes break out) is its own question, not one the holes' answers approve unasked.
#[test]
fn a_curved_end_location_is_asked_even_where_holes_open_on_the_end() {
    let shank = part::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/parts/GRM-01_shank.step.gz"),
        None,
    )
    .unwrap();
    let a = api::analyse(&shank).unwrap();
    let id = "length:planes:0-6.7.12.13";
    let none = serde_json::Map::new();
    let q = rules::questions(&a, &none)
        .unwrap()
        .into_iter()
        .find(|q| q.id == id)
        .expect("the curved end's location is asked");
    assert_eq!(q.default, Some(json!("13.55 ±0.2 from B")));
    let end = "dim:plane:0/to/end:6.7.12.13:axis:0:max/0";
    let holes_only = rules::with_all_defaults(&a, &none)
        .unwrap()
        .into_iter()
        .filter(|(k, _)| !k.starts_with("length:") && !k.starts_with("location:"))
        .collect();
    let unasked = api::preview(&a, &holes_only).unwrap();
    assert!(required(&unasked).iter().all(|r| r.id != end));
    let mut approved = holes_only;
    approved.insert(id.into(), q.default.unwrap());
    let asked = api::preview(&a, &approved).unwrap();
    assert!(required(&asked).iter().any(|r| r.id == end));
}

#[test]
fn inclined_holes_are_located_along_their_normal() {
    // CTC-03's 45-degree holes 77 and 79 (quiddity stage 3): each is located along the
    // inclined face's normal (an id ending `/normal`, no principal axis), and written.
    let Some(dir) = common::corpus_dir() else {
        return;
    };
    let p = part::load(&dir.join("nist/nist_ctc_03_asme1_rc.stp"), None).unwrap();
    let a = api::analyse(&p).unwrap();
    let given = json!({"part.material": "steel", "part.locating": rules::LOCATING[1]});
    let i = rules::apply_with_defaults(&a, given.as_object().unwrap(), true).unwrap();
    let rs = required(&i);
    for hole in ["hole:77", "hole:79"] {
        let normal: Vec<_> = rs
            .iter()
            .filter(|r| r.covers.iter().any(|c| c == hole) && r.id.ends_with("/normal"))
            .collect();
        assert_eq!(
            normal.len(),
            1,
            "{hole}: {:?}",
            rs.iter()
                .filter(|r| r.covers.iter().any(|c| c == hole))
                .map(|r| &r.id)
                .collect::<Vec<_>>()
        );
        assert_eq!(normal[0].kind.axis(), None);
        let row = i
            .general
            .iter()
            .chain(&i.requirements)
            .find(|r| {
                r.get("planner")
                    .is_some_and(|p| p["required"]["id"] == normal[0].id.as_str())
            })
            .unwrap();
        assert_eq!(row["kind"], "location");
        assert!(!row["reference"].as_array().unwrap().is_empty());
    }
    let (bytes, report) = writer::write_bytes(&p, &i, Some(given.as_object().unwrap())).unwrap();
    let written = model(&part::load_bytes("planned.step", bytes).unwrap());
    let planned: Vec<String> = written.parts[0]
        .attributes
        .iter()
        .filter(|a| a.name == "specify dimension plan")
        .filter_map(|a| match &a.items[0].1 {
            pmi::AttributeValue::Text(s) => Some(
                serde_json::from_str::<Value>(s).unwrap()["required"]["id"]
                    .as_str()?
                    .to_owned(),
            ),
            _ => None,
        })
        .collect();
    for hole in ["hole:77", "hole:79"] {
        assert!(
            planned
                .iter()
                .any(|id| id.ends_with("/normal") && id.contains(hole)),
            "{hole} not written: {:?}",
            report.not_written
        );
    }
}
