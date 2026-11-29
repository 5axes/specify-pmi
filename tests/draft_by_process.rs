//! Decision 1 (Paul, 2026-11-29): draft follows the process. Machined, printed and sheet-metal
//! parts have no draft, so every tilted face is dimensioned along its normal; moulded and cast
//! parts have draft, so a face within 5 degrees of a principal direction is a draft face.
//! NIST FTC-07 has 1 and 2 degree faces (42, 201 at 2; 83, 255, 263 at 1).
mod common;

use quiddity::dimensioning::{Input, Kind, Required, plan};
use specify_pmi::{api, part, process, rules};

fn ftc07() -> Option<(part::LoadedPart, Input)> {
    let p = part::load(
        &common::corpus_dir()?.join("nist/nist_ftc_07_asme1_rd.stp"),
        None,
    )
    .unwrap();
    let a = api::analyse(&p).unwrap();
    let mut input: Input = serde_json::from_value(a["dimensioning"].clone()).unwrap();
    let answers = rules::with_all_defaults(&a, &serde_json::Map::new()).unwrap();
    input.datums = rules::preview(&a, &answers)
        .unwrap()
        .datums
        .iter()
        .map(|d| {
            quiddity::dimensioning::Datum::new(
                d["letter"].as_str().unwrap().into(),
                serde_json::from_value(d["faces"].clone()).unwrap(),
            )
        })
        .collect();
    Some((p, input))
}

/// The plan as Specify asks for it for a part made by `process`.
fn planned(input: &Input, process: &str) -> (Vec<Required>, Vec<quiddity::dimensioning::Conveyed>) {
    let mut input = input.clone();
    input.policy.draft_angle_max_deg = process::draft_angle_max_deg(process);
    plan(&input)
}

fn normal_rows(required: &[Required]) -> Vec<(&Required, Vec<usize>, Vec<usize>)> {
    required
        .iter()
        .filter(|r| r.id.ends_with("/normal"))
        .filter_map(|r| match &r.kind {
            Kind::Location { from, to, .. } => Some((r, from.faces.clone(), to.faces.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn the_limit_is_the_processes() {
    for p in [
        process::MACHINED,
        process::FDM,
        process::RESIN,
        process::POWDER,
        process::METAL,
        process::SHEET_METAL,
    ] {
        assert_eq!(process::draft_angle_max_deg(p), 0.0, "{p}");
    }
    for p in [process::MOULDED, process::CAST] {
        assert_eq!(process::draft_angle_max_deg(p), 5.0, "{p}");
    }
}

#[test]
fn ftc07_draft_faces_are_dimensioned_when_machined_and_deferred_when_cast() {
    let Some((p, input)) = ftc07() else {
        return;
    };
    let drafts = [42, 201, 83, 255, 263];
    let on_draft = |from: &[usize], to: &[usize]| from.iter().chain(to).any(|f| drafts.contains(f));

    // Machined: every tilted face is located along its normal (24 such rows on FTC-07), each
    // the exact distance between its parallel planes.
    let (required, _) = planned(&input, process::MACHINED);
    let machined = normal_rows(&required);
    assert_eq!(machined.len(), 24);
    for (pair, nominal) in [(([201], [42]), 297.2528), (([83], [171]), 9.5173)] {
        let (r, from, to) = machined
            .iter()
            .find(|(_, from, to)| {
                (from[..] == pair.0[..] && to[..] == pair.1[..])
                    || (from[..] == pair.1[..] && to[..] == pair.0[..])
            })
            .unwrap_or_else(|| panic!("no row between {pair:?}"));
        assert!((r.nominal - nominal).abs() < 1e-3, "{}", r.id);
        let measured = haecceity::measure::between(&p.part, from, to).unwrap();
        assert!((measured.distance - r.nominal).abs() < 1e-6, "{}", r.id);
    }
    let (r, from, to) = machined
        .iter()
        .find(|(_, from, to)| from[..] == [83] && to[..] == [255, 263])
        .expect("83 to 255, 263");
    assert!((r.nominal - 258.2047).abs() < 1e-3);
    assert!(on_draft(from, to));

    // Cast: the same faces are draft faces, deferred with the reason, and no row locates them.
    let (required, conveyed) = planned(&input, process::CAST);
    assert!(
        !normal_rows(&required)
            .iter()
            .any(|(_, from, to)| on_draft(from, to))
    );
    for (face, angle) in [(201, "2.0"), (83, "1.0")] {
        let deferral = conveyed
            .iter()
            .find(|c| {
                c.id.starts_with("deferred:inclined plane:")
                    && c.id.split([':', '.']).any(|n| n == face.to_string())
            })
            .unwrap_or_else(|| panic!("face {face} is not deferred"));
        assert!(
            deferral
                .why
                .contains(&format!("inclined {angle}° to the axis (a draft face)")),
            "{}",
            deferral.why
        );
    }
}
