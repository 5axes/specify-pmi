//! Supporting-face plane rows (joint list 1.7).
use serde_json::{Map, Value};

use super::ids;

/// A supporting cap has no standalone location. Quiddity's own level
/// inventory determines step measurements, independently of other plane lengths.
pub(crate) fn general_plane_rows(general: &mut Vec<Map<String, Value>>, metadata: &Value) {
    let Some(metadata) = metadata.as_object() else {
        return;
    };
    let supporting = ids(metadata, "supporting_faces");
    general.retain(|row| {
        if row.get("kind").and_then(Value::as_str) != Some("location") {
            return true;
        }
        let faces = ids(row, "faces");
        faces.is_empty() || !faces.iter().all(|f| supporting.contains(f))
    });
}
