//! Joint list 1.9: the plan does not depend on which letter a datum plane carries. Swapping
//! A and B on the plate gives the same requirements, each axis still measured from the same
//! plane (the origins follow the planes, not the letters).

use quiddity::dimensioning::{Datum, Input, Kind, plan};
use serde_json::json;
use specify_pmi::{api, part, rules};
use std::{collections::BTreeMap, path::Path};

#[test]
fn swapping_datums_a_and_b_gives_the_same_plan() {
    let p = part::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/parts/plate.step"),
        None,
    )
    .unwrap();
    let a = api::analyse(&p).unwrap();
    let given = json!({"part.material": "steel"});
    let intent = rules::apply_with_defaults(&a, given.as_object().unwrap(), true).unwrap();
    let datums: BTreeMap<String, Vec<usize>> = intent
        .datums
        .iter()
        .map(|d| {
            (
                d["letter"].as_str().unwrap().to_string(),
                serde_json::from_value(d["faces"].clone()).unwrap(),
            )
        })
        .collect();
    assert!(datums.contains_key("A") && datums.contains_key("B"));
    let input: Input = serde_json::from_value(a["dimensioning"].clone()).unwrap();
    let planned = |swap: bool| {
        let mut input = input.clone();
        input.datums = datums
            .iter()
            .map(|(letter, faces)| {
                let letter = match (swap, letter.as_str()) {
                    (true, "A") => "B",
                    (true, "B") => "A",
                    (_, l) => l,
                };
                Datum::new(letter.into(), faces.clone())
            })
            .collect();
        input.datums.sort_by(|x, y| x.label.cmp(&y.label));
        let (mut required, _) = plan(&input);
        required.sort_by(|x, y| x.id.cmp(&y.id));
        required
    };
    let (before, after) = (planned(false), planned(true));
    assert!(!before.is_empty());
    assert_eq!(before, after);
    // Each axis's origin plane is the same plane after the swap.
    let origins = |required: &[quiddity::dimensioning::Required]| {
        required
            .iter()
            .filter_map(|r| match &r.kind {
                Kind::Location { from, .. } if from.plane => {
                    Some((r.kind.axis(), from.faces.clone()))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(!origins(&before).is_empty());
    assert_eq!(origins(&before), origins(&after));
}
