//! Positioned members of a shared offset (joint list 3.4): the holes a position tolerance
//! controls, stated to the planner (`Input::positioned`), which keeps a shared General offset
//! for the unpositioned ones.
use quiddity::dimensioning::{FeatureId, Input};
use serde_json::{Map, Value};

use super::{ids, overlaps};

/// The holes an answered position tolerance controls.
pub(super) fn positioned(input: &Input, answered: &[Map<String, Value>]) -> Vec<FeatureId> {
    let faces: Vec<usize> = answered
        .iter()
        .filter(|r| r.get("kind").and_then(Value::as_str) == Some("position"))
        .flat_map(|r| ids(r, "faces"))
        .collect();
    input
        .holes
        .iter()
        .filter(|h| overlaps(&h.support.faces, &faces))
        .map(|h| h.support.feature.clone())
        .collect()
}
